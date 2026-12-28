//! Asynchronous capability-handle filesystem primitive for LIM.
//!
//! Strictly follows LIM's cross-platform honesty and minimal-plugin constitution:
//! - **Capability-handle model (`FsHandle`)**: backend-owned monotonic opaque handles prevent
//!   raw-path forgery across macOS sandboxes, Android SAF (`content://` URIs), and Web
//!   `FileSystemHandle` / OPFS. Released or revoked handles are never reused.
//! - **100% asynchronous request -> completion contract**: zero render-thread disk or modal
//!   blocking. `LocalFsBackend` runs I/O on a dedicated background worker thread; `NativeFsBridge`
//!   serves Android SAF and Web OPFS/FileSystemAccess; `MemoryFsBackend` provides deterministic
//!   contract testing including simulated `PermissionDenied`, `PermissionRevoked`, unknown-size
//!   streams, and pickers.
//! - **Honest capability reporting (`FsCapabilities`)**: unsupported operations (such as
//!   `open_path` on Web, `atomic_replace`, `append`, or `recursive_delete`) are rejected upfront
//!   with [`FsError::Unsupported`]. `exists` never masks `PermissionDenied`/`PermissionRevoked` as
//!   `false`.
//! - **High-speed binary handoff**: read outputs return `Arc<[u8]>` so native app entries can
//!   stream file chunks directly into `lim-codecs` without redundant copies or VM round-trips.

#![deny(unsafe_code)]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::{self, File, OpenOptions};
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Read, Seek, SeekFrom, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::thread::{self, JoinHandle};
#[cfg(not(target_arch = "wasm32"))]
use std::time::UNIX_EPOCH;

#[cfg(target_os = "macos")]
mod macos;

/// Default hard upper bound for a single `read_bytes` or `read_range` call (64 MiB).
pub const DEFAULT_MAX_READ_BYTES: u64 = 64 * 1024 * 1024;

/// Backend-owned opaque capability handle referencing a file or directory.
///
/// Handle IDs are strictly monotonic and never recycled, so released or revoked handles
/// always fail explicitly with [`FsError::InvalidHandle`] or [`FsError::PermissionRevoked`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FsHandle(pub u64);

/// Monotonic identifier for an asynchronous filesystem operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FsOpId(pub u64);

/// Standard application-scoped sandbox directories owned by `lim-fs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppDirKind {
    /// Persistent application data directory.
    Data,
    /// Evictable cache directory (e.g. thumbnails, media segments).
    Cache,
    /// Temporary scratch directory.
    Temp,
}

/// Filesystem entry classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FsEntryKind {
    /// Regular file or readable binary stream.
    File,
    /// Directory / tree container.
    Directory,
    /// Other entry kind (e.g. symlink, special node).
    Other,
}

/// Honest runtime capability declaration exposed by an [`FsBackend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FsCapabilities {
    /// Whether `open_path` with raw filesystem paths is supported (`false` on Web).
    pub open_path: bool,
    /// Whether `append_bytes` is supported.
    pub append: bool,
    /// Whether `write_bytes(..., atomic: true)` provides atomic temp-file + rename replacement.
    pub atomic_replace: bool,
    /// Whether `read_range` supports random-access seeking.
    pub seekable_read: bool,
    /// Whether `remove(..., recursive: true)` is supported.
    pub recursive_delete: bool,
    /// Whether `rename` is supported.
    pub rename: bool,
    /// Whether `open_file_picker` is available.
    pub file_picker: bool,
    /// Whether `save_file_picker` is available.
    pub save_picker: bool,
    /// Whether pickers require synchronous transient user activation (e.g. browser click event).
    pub picker_requires_user_activation: bool,
}

/// Descriptor returned alongside newly opened or picked [`FsHandle`] values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsHandleInfo {
    /// Opaque capability handle.
    pub handle: FsHandle,
    /// Basename / display name of the target.
    pub name: String,
    /// Entry kind (`File`, `Directory`, or `Other`).
    pub kind: FsEntryKind,
    /// Optional platform display path (`None` on opaque browser handles).
    pub display_path: Option<String>,
}

/// Entry metadata returned by [`FsBackend::metadata`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsMetadata {
    /// Entry kind.
    pub kind: FsEntryKind,
    /// Byte length if known (`None` for streaming / Android SAF providers with unknown size).
    pub size: Option<u64>,
    /// Whether the entry is read-only.
    pub readonly: bool,
    /// Last modification timestamp in milliseconds since Unix epoch, if available.
    pub modified_ms: Option<u64>,
    /// Basename / display name.
    pub name: String,
    /// Optional platform display path.
    pub display_path: Option<String>,
}

/// Single item inside a paginated [`FsOutput::DirPage`] directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsDirEntry {
    /// Entry basename relative to the listed directory.
    pub name: String,
    /// Entry kind.
    pub kind: FsEntryKind,
    /// Byte size if known.
    pub size: Option<u64>,
}

/// Options for opening a native/browser file or directory picker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilePickerOptions {
    /// Optional dialog title.
    pub title: Option<String>,
    /// Allow selecting multiple entries.
    pub multiple: bool,
    /// Pick directories instead of files.
    pub directories: bool,
    /// Optional list of allowed extensions (without leading dot, e.g. `"mp4"`).
    pub extensions: Vec<String>,
}

/// Options for opening a native/browser save-file picker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavePickerOptions {
    /// Optional dialog title.
    pub title: Option<String>,
    /// Optional suggested file name.
    pub suggested_name: Option<String>,
    /// Optional list of allowed extensions (without leading dot).
    pub extensions: Vec<String>,
}

/// Explicit errors returned by `lim-fs` operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsError {
    /// Handle does not exist or has already been released.
    InvalidHandle(u64),
    /// Path or child segment is empty, contains NUL, traversal (`..`), or forbidden separators.
    InvalidPath(&'static str),
    /// Range offset/length overflowed `u64` or exceeded configured limits.
    InvalidRange(&'static str),
    /// Target file or directory does not exist.
    NotFound(String),
    /// Target already exists where creation was exclusive.
    AlreadyExists(String),
    /// OS, sandbox, or user denied access.
    PermissionDenied(String),
    /// Previously granted capability handle (e.g. Android SAF URI / Web handle) was revoked.
    PermissionRevoked(String),
    /// File or read payload exceeded the caller-specified `max_bytes` bound.
    TooLarge {
        /// Maximum permitted byte count.
        max_bytes: u64,
        /// Actual byte count if known.
        actual: Option<u64>,
    },
    /// Underlying I/O or platform storage failure.
    Io(String),
    /// Operation or capability flag is unsupported on this backend.
    Unsupported(&'static str),
    /// Required native/Web bridge has not been initialized.
    BridgeUnavailable(&'static str),
    /// Browser picker was invoked outside a transient user activation window.
    UserActivationRequired(&'static str),
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHandle(id) => write!(f, "invalid or released fs handle: {id}"),
            Self::InvalidPath(msg) => write!(f, "invalid fs path: {msg}"),
            Self::InvalidRange(msg) => write!(f, "invalid fs range: {msg}"),
            Self::NotFound(msg) => write!(f, "fs entry not found: {msg}"),
            Self::AlreadyExists(msg) => write!(f, "fs entry already exists: {msg}"),
            Self::PermissionDenied(msg) => write!(f, "fs permission denied: {msg}"),
            Self::PermissionRevoked(msg) => write!(f, "fs handle permission revoked: {msg}"),
            Self::TooLarge { max_bytes, actual } => match actual {
                Some(a) => write!(f, "fs payload too large: {a} bytes exceeds limit {max_bytes}"),
                None => write!(f, "fs payload exceeded limit of {max_bytes} bytes"),
            },
            Self::Io(msg) => write!(f, "fs I/O error: {msg}"),
            Self::Unsupported(msg) => write!(f, "fs operation unsupported: {msg}"),
            Self::BridgeUnavailable(msg) => write!(f, "fs bridge unavailable: {msg}"),
            Self::UserActivationRequired(msg) => {
                write!(f, "fs picker requires transient user activation: {msg}")
            }
        }
    }
}

impl std::error::Error for FsError {}

/// Successful outcome payload of an asynchronous filesystem operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsOutput {
    /// Opened, created, or renamed capability handle.
    Handle(FsHandleInfo),
    /// Queried entry metadata.
    Metadata(FsMetadata),
    /// Boolean result (e.g. `exists`).
    Bool(bool),
    /// Whole-file bounded byte buffer (`Arc<[u8]>` for zero-copy media handoff).
    Bytes(Arc<[u8]>),
    /// Random-access byte slice read from `offset`.
    ReadRange {
        /// Bytes read (may be shorter than requested at EOF).
        data: Arc<[u8]>,
        /// `true` if EOF was reached during or at the end of this range read.
        eof: bool,
        /// Known total file length if reported by the backend.
        total_size: Option<u64>,
    },
    /// Completion with no payload (`write_bytes`, `append_bytes`, `remove`).
    Unit,
    /// Paginated directory listing.
    DirPage {
        /// Sorted entries in this page.
        entries: Vec<FsDirEntry>,
        /// Opaque continuation cursor, or `None` when the listing is complete.
        next_cursor: Option<String>,
    },
    /// Outcome of `open_file_picker`.
    Picked {
        /// `true` if the user dismissed/cancelled the picker.
        cancelled: bool,
        /// Granted handles (empty when cancelled).
        handles: Vec<FsHandleInfo>,
    },
    /// Outcome of `save_file_picker`.
    Saved {
        /// `true` if the user dismissed/cancelled the save picker.
        cancelled: bool,
        /// Granted destination handle when confirmed.
        handle: Option<FsHandleInfo>,
    },
}

/// Completed asynchronous filesystem operation delivered via [`FsBackend::poll_completions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsCompletion {
    /// Operation ID originally returned when the operation was queued.
    pub id: FsOpId,
    /// Operation outcome or explicit error.
    pub result: Result<FsOutput, FsError>,
}

/// Cross-thread host wakeup hook invoked whenever a filesystem completion becomes ready.
pub type FsWakeupHook = Arc<dyn Fn() + Send + Sync>;

/// Validates a single relative child segment (rejects empty, `.`, `..`, `/`, `\`, NUL).
pub fn validate_child_name(name: &str) -> Result<(), FsError> {
    if name.is_empty() {
        return Err(FsError::InvalidPath("child name must not be empty"));
    }
    if name == "." || name == ".." {
        return Err(FsError::InvalidPath("child name must not be '.' or '..'"));
    }
    if name.contains('/') || name.contains('\\') || name.as_bytes().contains(&0) {
        return Err(FsError::InvalidPath(
            "child name must be a single segment without separators or NUL",
        ));
    }
    Ok(())
}

/// Validates a relative multi-segment path (used by `create_dir_all`), returning clean segments.
pub fn validate_relative_path(rel_path: &str) -> Result<Vec<String>, FsError> {
    if rel_path.is_empty() {
        return Err(FsError::InvalidPath("relative path must not be empty"));
    }
    if rel_path.as_bytes().contains(&0) {
        return Err(FsError::InvalidPath("relative path must not contain NUL"));
    }
    if rel_path.starts_with('/') || rel_path.starts_with('\\') {
        return Err(FsError::InvalidPath("relative path must not be absolute"));
    }
    let mut parts = Vec::new();
    for seg in rel_path.split(['/', '\\']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(FsError::InvalidPath(
                "relative path must not contain '..' traversal",
            ));
        }
        parts.push(seg.to_string());
    }
    if parts.is_empty() {
        return Err(FsError::InvalidPath(
            "relative path must contain at least one segment",
        ));
    }
    Ok(parts)
}

/// Validates range arguments `(offset, len)` with checked `u64` overflow and upper bound.
pub fn validate_range(offset: u64, len: u64, max_len: u64) -> Result<(), FsError> {
    if offset.checked_add(len).is_none() {
        return Err(FsError::InvalidRange("offset + len overflows u64"));
    }
    if len > max_len {
        return Err(FsError::InvalidRange(
            "requested range length exceeds maximum single read limit",
        ));
    }
    Ok(())
}

/// Minimal asynchronous capability-handle filesystem backend trait.
pub trait FsBackend {
    /// Returns the backend's honest runtime capability matrix.
    fn capabilities(&self) -> FsCapabilities;

    /// Installs or clears the host wakeup hook invoked whenever a completion becomes ready.
    fn set_wakeup_hook(&self, wakeup: Option<FsWakeupHook>);

    /// Opens one of the standard application directories (`Data`, `Cache`, `Temp`).
    fn open_app_dir(&self, kind: AppDirKind) -> Result<FsOpId, FsError>;

    /// Opens an explicit filesystem path (rejected with [`FsError::Unsupported`] on Web).
    fn open_path(&self, path: &str) -> Result<FsOpId, FsError>;

    /// Opens a single direct child entry beneath an existing directory capability handle.
    fn open_child(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError>;

    /// Releases a previously issued capability handle. Releasing an unknown or already-released
    /// handle returns [`FsError::InvalidHandle`].
    fn release_handle(&self, handle: FsHandle) -> Result<(), FsError>;

    /// Queries metadata for `handle`.
    fn metadata(&self, handle: FsHandle) -> Result<FsOpId, FsError>;

    /// Checks whether child `name` exists beneath `dir`.
    ///
    /// **Contract**: MUST NOT convert `PermissionDenied` or `PermissionRevoked` into `Ok(false)`.
    fn exists(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError>;

    /// Reads up to `max_bytes` from `handle`, failing with [`FsError::TooLarge`] if larger.
    fn read_bytes(&self, handle: FsHandle, max_bytes: u64) -> Result<FsOpId, FsError>;

    /// Reads `[offset, offset + len)` from `handle` (requires `capabilities().seekable_read`).
    fn read_range(&self, handle: FsHandle, offset: u64, len: u64) -> Result<FsOpId, FsError>;

    /// Writes `data` to `handle`. When `atomic == true`, requires `capabilities().atomic_replace`.
    fn write_bytes(&self, handle: FsHandle, data: Vec<u8>, atomic: bool) -> Result<FsOpId, FsError>;

    /// Appends `data` to `handle` (requires `capabilities().append`).
    fn append_bytes(&self, handle: FsHandle, data: Vec<u8>) -> Result<FsOpId, FsError>;

    /// Lists entries in `dir` in deterministic sorted order with cursor pagination.
    fn read_dir(
        &self,
        dir: FsHandle,
        cursor: Option<String>,
        limit: usize,
    ) -> Result<FsOpId, FsError>;

    /// Creates nested relative directories beneath `dir` and returns a handle to the leaf dir.
    fn create_dir_all(&self, dir: FsHandle, rel_path: &str) -> Result<FsOpId, FsError>;

    /// Removes child `name` beneath `dir` (`recursive == true` requires `recursive_delete`).
    fn remove(&self, dir: FsHandle, name: &str, recursive: bool) -> Result<FsOpId, FsError>;

    /// Moves/renames `(src_dir, src_name)` to `(dst_dir, dst_name)` and returns a new handle.
    fn rename(
        &self,
        src_dir: FsHandle,
        src_name: &str,
        dst_dir: FsHandle,
        dst_name: &str,
    ) -> Result<FsOpId, FsError>;

    /// Launches an asynchronous file/directory open picker.
    fn open_file_picker(&self, opts: FilePickerOptions) -> Result<FsOpId, FsError>;

    /// Launches an asynchronous save-file picker.
    fn save_file_picker(&self, opts: SavePickerOptions) -> Result<FsOpId, FsError>;

    /// Drains up to `max` completed operations without blocking.
    fn poll_completions(&self, max: usize) -> Vec<FsCompletion>;

    /// Returns the number of pending or unpolled operations.
    fn pending_count(&self) -> usize;
}

// ============================================================================
// Deterministic In-Memory Backend (Unit & Contract Verification)
// ============================================================================

#[derive(Debug, Clone)]
enum MemNode {
    File {
        data: Vec<u8>,
        readonly: bool,
        hide_size: bool,
    },
    Dir {
        children: BTreeMap<String, MemNode>,
        denied_children: std::collections::HashSet<String>,
    },
}

impl MemNode {
    fn empty_dir() -> Self {
        Self::Dir {
            children: BTreeMap::new(),
            denied_children: std::collections::HashSet::new(),
        }
    }

    fn kind(&self) -> FsEntryKind {
        match self {
            Self::File { .. } => FsEntryKind::File,
            Self::Dir { .. } => FsEntryKind::Directory,
        }
    }
}

#[derive(Debug, Clone)]
struct MemHandleEntry {
    path: Vec<String>,
    revoked: bool,
}

struct MemoryFsState {
    root: MemNode,
    handles: HashMap<FsHandle, MemHandleEntry>,
    completed: VecDeque<FsCompletion>,
    wakeup: Option<FsWakeupHook>,
    caps: FsCapabilities,
    simulated_open_pick: Option<Vec<Vec<String>>>,
    simulated_save_pick: Option<Vec<String>>,
}

impl MemoryFsState {
    fn new() -> Self {
        let mut root = MemNode::empty_dir();
        if let MemNode::Dir { children, .. } = &mut root {
            children.insert("data".to_string(), MemNode::empty_dir());
            children.insert("cache".to_string(), MemNode::empty_dir());
            children.insert("temp".to_string(), MemNode::empty_dir());
        }
        Self {
            root,
            handles: HashMap::new(),
            completed: VecDeque::new(),
            wakeup: None,
            caps: FsCapabilities {
                open_path: true,
                append: true,
                atomic_replace: true,
                seekable_read: true,
                recursive_delete: true,
                rename: true,
                file_picker: true,
                save_picker: true,
                picker_requires_user_activation: false,
            },
            simulated_open_pick: None,
            simulated_save_pick: None,
        }
    }

    fn resolve_handle(&self, handle: FsHandle) -> Result<&[String], FsError> {
        let entry = self
            .handles
            .get(&handle)
            .ok_or(FsError::InvalidHandle(handle.0))?;
        if entry.revoked {
            return Err(FsError::PermissionRevoked(format!(
                "handle {} was revoked",
                handle.0
            )));
        }
        Ok(&entry.path)
    }

    fn get_node(&self, segments: &[String]) -> Result<&MemNode, FsError> {
        let mut cur = &self.root;
        for seg in segments {
            match cur {
                MemNode::Dir {
                    children,
                    denied_children,
                } => {
                    if denied_children.contains(seg) {
                        return Err(FsError::PermissionDenied(format!(
                            "access denied for '{seg}'"
                        )));
                    }
                    cur = children
                        .get(seg)
                        .ok_or_else(|| FsError::NotFound(seg.clone()))?;
                }
                MemNode::File { .. } => {
                    return Err(FsError::NotFound(seg.clone()));
                }
            }
        }
        Ok(cur)
    }

    fn get_node_mut(&mut self, segments: &[String]) -> Result<&mut MemNode, FsError> {
        let mut cur = &mut self.root;
        for seg in segments {
            match cur {
                MemNode::Dir {
                    children,
                    denied_children,
                } => {
                    if denied_children.contains(seg) {
                        return Err(FsError::PermissionDenied(format!(
                            "access denied for '{seg}'"
                        )));
                    }
                    cur = children
                        .get_mut(seg)
                        .ok_or_else(|| FsError::NotFound(seg.clone()))?;
                }
                MemNode::File { .. } => {
                    return Err(FsError::NotFound(seg.clone()));
                }
            }
        }
        Ok(cur)
    }
}

/// Deterministic in-memory [`FsBackend`] for unit tests, adversarial security/revocation tests,
/// and shared contract verification.
#[derive(Clone)]
pub struct MemoryFsBackend {
    next_op: Arc<AtomicU64>,
    next_handle: Arc<AtomicU64>,
    state: Arc<Mutex<MemoryFsState>>,
}

impl Default for MemoryFsBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryFsBackend {
    /// Creates a new [`MemoryFsBackend`] with initialized `data/`, `cache/`, and `temp/` dirs.
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_op: Arc::new(AtomicU64::new(1)),
            next_handle: Arc::new(AtomicU64::new(1)),
            state: Arc::new(Mutex::new(MemoryFsState::new())),
        }
    }

    /// Overrides the declared capabilities (useful for testing unsupported-op rejection).
    pub fn set_capabilities(&self, caps: FsCapabilities) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).caps = caps;
    }

    /// Marks `handle` as permission-revoked (simulating Android SAF / Web handle revocation).
    pub fn revoke_handle(&self, handle: FsHandle) {
        if let Some(entry) = self
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .handles
            .get_mut(&handle)
        {
            entry.revoked = true;
        }
    }

    /// Marks child `name` inside `dir` as `PermissionDenied` (for testing honest `exists()`).
    pub fn deny_child(&self, dir: FsHandle, name: &str) -> Result<(), FsError> {
        let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let path = guard.resolve_handle(dir)?.to_vec();
        let node = guard.get_node_mut(&path)?;
        if let MemNode::Dir {
            denied_children, ..
        } = node
        {
            denied_children.insert(name.to_string());
            Ok(())
        } else {
            Err(FsError::InvalidPath("handle is not a directory"))
        }
    }

    /// Marks a file handle as having unknown size (`metadata().size == None`, simulating SAF).
    pub fn set_unknown_size(&self, handle: FsHandle, hide: bool) -> Result<(), FsError> {
        let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let path = guard.resolve_handle(handle)?.to_vec();
        if let MemNode::File { hide_size, .. } = guard.get_node_mut(&path)? {
            *hide_size = hide;
            Ok(())
        } else {
            Err(FsError::InvalidPath("handle is not a file"))
        }
    }

    /// Configures deterministic relative paths returned by the next `open_file_picker` call.
    pub fn set_simulated_open_picker(&self, paths: Option<Vec<Vec<String>>>) {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .simulated_open_pick = paths;
    }

    /// Configures deterministic relative path returned by the next `save_file_picker` call.
    pub fn set_simulated_save_picker(&self, path: Option<Vec<String>>) {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .simulated_save_pick = path;
    }

    fn alloc_op(&self) -> FsOpId {
        FsOpId(self.next_op.fetch_add(1, Ordering::Relaxed))
    }

    fn alloc_handle_locked(
        &self,
        guard: &mut MemoryFsState,
        path: Vec<String>,
        kind: FsEntryKind,
    ) -> FsHandleInfo {
        let handle = FsHandle(self.next_handle.fetch_add(1, Ordering::Relaxed));
        let name = path.last().cloned().unwrap_or_else(|| "/".to_string());
        let display_path = Some(format!("/{}", path.join("/")));
        guard.handles.insert(
            handle,
            MemHandleEntry {
                path,
                revoked: false,
            },
        );
        FsHandleInfo {
            handle,
            name,
            kind,
            display_path,
        }
    }

    fn finish(&self, id: FsOpId, result: Result<FsOutput, FsError>) {
        let hook = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.completed.push_back(FsCompletion { id, result });
            guard.wakeup.clone()
        };
        if let Some(h) = hook {
            h();
        }
    }
}

impl FsBackend for MemoryFsBackend {
    fn capabilities(&self) -> FsCapabilities {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).caps
    }

    fn set_wakeup_hook(&self, wakeup: Option<FsWakeupHook>) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).wakeup = wakeup;
    }

    fn open_app_dir(&self, kind: AppDirKind) -> Result<FsOpId, FsError> {
        let id = self.alloc_op();
        let seg = match kind {
            AppDirKind::Data => "data",
            AppDirKind::Cache => "cache",
            AppDirKind::Temp => "temp",
        };
        let info = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            self.alloc_handle_locked(&mut guard, vec![seg.to_string()], FsEntryKind::Directory)
        };
        self.finish(id, Ok(FsOutput::Handle(info)));
        Ok(id)
    }

    fn open_path(&self, path: &str) -> Result<FsOpId, FsError> {
        let caps = self.capabilities();
        if !caps.open_path {
            return Err(FsError::Unsupported("open_path is unsupported on this backend"));
        }
        let trimmed = path.trim_start_matches('/');
        let segs = validate_relative_path(trimmed)?;
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            let kind = guard
                .get_node(&segs)
                .map(MemNode::kind)
                .unwrap_or(FsEntryKind::File);
            Ok(FsOutput::Handle(self.alloc_handle_locked(&mut guard, segs, kind)))
        };
        self.finish(id, res);
        Ok(id)
    }

    fn open_child(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            match guard.resolve_handle(dir).map(|p| p.to_vec()) {
                Err(e) => Err(e),
                Ok(mut path) => {
                    path.push(name.to_string());
                    let kind = match guard.get_node(&path) {
                        Ok(n) => n.kind(),
                        Err(FsError::NotFound(_)) => FsEntryKind::File,
                        Err(e) => return {
                            drop(guard);
                            self.finish(id, Err(e));
                            Ok(id)
                        },
                    };
                    Ok(FsOutput::Handle(self.alloc_handle_locked(&mut guard, path, kind)))
                }
            }
        };
        self.finish(id, res);
        Ok(id)
    }

    fn release_handle(&self, handle: FsHandle) -> Result<(), FsError> {
        let removed = self
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .handles
            .remove(&handle)
            .is_some();
        if removed {
            Ok(())
        } else {
            Err(FsError::InvalidHandle(handle.0))
        }
    }

    fn metadata(&self, handle: FsHandle) -> Result<FsOpId, FsError> {
        let id = self.alloc_op();
        let res = {
            let guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.resolve_handle(handle).and_then(|path| {
                let node = guard.get_node(path)?;
                let name = path.last().cloned().unwrap_or_else(|| "/".to_string());
                let display_path = Some(format!("/{}", path.join("/")));
                match node {
                    MemNode::File {
                        data,
                        readonly,
                        hide_size,
                    } => Ok(FsOutput::Metadata(FsMetadata {
                        kind: FsEntryKind::File,
                        size: if *hide_size { None } else { Some(data.len() as u64) },
                        readonly: *readonly,
                        modified_ms: Some(0),
                        name,
                        display_path,
                    })),
                    MemNode::Dir { .. } => Ok(FsOutput::Metadata(FsMetadata {
                        kind: FsEntryKind::Directory,
                        size: None,
                        readonly: false,
                        modified_ms: Some(0),
                        name,
                        display_path,
                    })),
                }
            })
        };
        self.finish(id, res);
        Ok(id)
    }

    fn exists(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        let id = self.alloc_op();
        let res = {
            let guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.resolve_handle(dir).and_then(|dir_path| {
                let mut target = dir_path.to_vec();
                target.push(name.to_string());
                match guard.get_node(&target) {
                    Ok(_) => Ok(FsOutput::Bool(true)),
                    Err(FsError::NotFound(_)) => Ok(FsOutput::Bool(false)),
                    Err(e) => Err(e),
                }
            })
        };
        self.finish(id, res);
        Ok(id)
    }

    fn read_bytes(&self, handle: FsHandle, max_bytes: u64) -> Result<FsOpId, FsError> {
        let id = self.alloc_op();
        let res = {
            let guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.resolve_handle(handle).and_then(|path| match guard.get_node(path)? {
                MemNode::File { data, .. } => {
                    let actual = data.len() as u64;
                    if actual > max_bytes {
                        Err(FsError::TooLarge {
                            max_bytes,
                            actual: Some(actual),
                        })
                    } else {
                        Ok(FsOutput::Bytes(Arc::from(data.as_slice())))
                    }
                }
                MemNode::Dir { .. } => Err(FsError::Io("cannot read bytes from a directory".into())),
            })
        };
        self.finish(id, res);
        Ok(id)
    }

    fn read_range(&self, handle: FsHandle, offset: u64, len: u64) -> Result<FsOpId, FsError> {
        if !self.capabilities().seekable_read {
            return Err(FsError::Unsupported("seekable_read is unsupported"));
        }
        validate_range(offset, len, DEFAULT_MAX_READ_BYTES)?;
        let id = self.alloc_op();
        let res = {
            let guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.resolve_handle(handle).and_then(|path| match guard.get_node(path)? {
                MemNode::File { data, hide_size, .. } => {
                    let total = data.len() as u64;
                    let start = (offset as usize).min(data.len());
                    let end = offset.saturating_add(len).min(total) as usize;
                    let slice = &data[start..end];
                    let eof = (end as u64) >= total;
                    Ok(FsOutput::ReadRange {
                        data: Arc::from(slice),
                        eof,
                        total_size: if *hide_size { None } else { Some(total) },
                    })
                }
                MemNode::Dir { .. } => Err(FsError::Io("cannot read_range from a directory".into())),
            })
        };
        self.finish(id, res);
        Ok(id)
    }

    fn write_bytes(&self, handle: FsHandle, data: Vec<u8>, atomic: bool) -> Result<FsOpId, FsError> {
        if atomic && !self.capabilities().atomic_replace {
            return Err(FsError::Unsupported(
                "atomic_replace is unsupported on this backend",
            ));
        }
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            match guard.resolve_handle(handle).map(|p| p.to_vec()) {
                Err(e) => Err(e),
                Ok(path) => {
                    if path.is_empty() {
                        Err(FsError::InvalidPath("cannot write to root"))
                    } else {
                        let parent = &path[..path.len() - 1];
                        let file_name = path[path.len() - 1].clone();
                        match guard.get_node_mut(parent) {
                            Ok(MemNode::Dir {
                                children,
                                denied_children,
                            }) => {
                                if denied_children.contains(&file_name) {
                                    Err(FsError::PermissionDenied(format!(
                                        "access denied for '{file_name}'"
                                    )))
                                } else {
                                    children.insert(
                                        file_name,
                                        MemNode::File {
                                            data,
                                            readonly: false,
                                            hide_size: false,
                                        },
                                    );
                                    Ok(FsOutput::Unit)
                                }
                            }
                            Ok(MemNode::File { .. }) => {
                                Err(FsError::Io("parent path is not a directory".into()))
                            }
                            Err(e) => Err(e),
                        }
                    }
                }
            }
        };
        self.finish(id, res);
        Ok(id)
    }

    fn append_bytes(&self, handle: FsHandle, data: Vec<u8>) -> Result<FsOpId, FsError> {
        if !self.capabilities().append {
            return Err(FsError::Unsupported("append is unsupported on this backend"));
        }
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            match guard.resolve_handle(handle).map(|p| p.to_vec()) {
                Err(e) => Err(e),
                Ok(path) => {
                    if path.is_empty() {
                        Err(FsError::InvalidPath("cannot append to root"))
                    } else {
                        let parent = &path[..path.len() - 1];
                        let file_name = path[path.len() - 1].clone();
                        match guard.get_node_mut(parent) {
                            Ok(MemNode::Dir {
                                children,
                                denied_children,
                            }) => {
                                if denied_children.contains(&file_name) {
                                    Err(FsError::PermissionDenied(format!(
                                        "access denied for '{file_name}'"
                                    )))
                                } else {
                                    match children.entry(file_name) {
                                        std::collections::btree_map::Entry::Occupied(mut o) => {
                                            match o.get_mut() {
                                                MemNode::File { data: existing, .. } => {
                                                    existing.extend_from_slice(&data);
                                                    Ok(FsOutput::Unit)
                                                }
                                                MemNode::Dir { .. } => Err(FsError::Io(
                                                    "cannot append to directory".into(),
                                                )),
                                            }
                                        }
                                        std::collections::btree_map::Entry::Vacant(v) => {
                                            v.insert(MemNode::File {
                                                data,
                                                readonly: false,
                                                hide_size: false,
                                            });
                                            Ok(FsOutput::Unit)
                                        }
                                    }
                                }
                            }
                            Ok(MemNode::File { .. }) => {
                                Err(FsError::Io("parent path is not a directory".into()))
                            }
                            Err(e) => Err(e),
                        }
                    }
                }
            }
        };
        self.finish(id, res);
        Ok(id)
    }

    fn read_dir(
        &self,
        dir: FsHandle,
        cursor: Option<String>,
        limit: usize,
    ) -> Result<FsOpId, FsError> {
        let limit = limit.clamp(1, 1024);
        let id = self.alloc_op();
        let res = {
            let guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.resolve_handle(dir).and_then(|path| match guard.get_node(path)? {
                MemNode::Dir { children, .. } => {
                    let all: Vec<FsDirEntry> = children
                        .iter()
                        .filter(|(k, _)| match &cursor {
                            Some(c) => k.as_str() > c.as_str(),
                            None => true,
                        })
                        .map(|(k, v)| FsDirEntry {
                            name: k.clone(),
                            kind: v.kind(),
                            size: match v {
                                MemNode::File { data, hide_size, .. } if !*hide_size => {
                                    Some(data.len() as u64)
                                }
                                _ => None,
                            },
                        })
                        .collect();
                    let has_more = all.len() > limit;
                    let entries: Vec<FsDirEntry> = all.into_iter().take(limit).collect();
                    let next_cursor = if has_more {
                        entries.last().map(|e| e.name.clone())
                    } else {
                        None
                    };
                    Ok(FsOutput::DirPage {
                        entries,
                        next_cursor,
                    })
                }
                MemNode::File { .. } => Err(FsError::Io("cannot read_dir on a file".into())),
            })
        };
        self.finish(id, res);
        Ok(id)
    }

    fn create_dir_all(&self, dir: FsHandle, rel_path: &str) -> Result<FsOpId, FsError> {
        let parts = validate_relative_path(rel_path)?;
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            match guard.resolve_handle(dir).map(|p| p.to_vec()) {
                Err(e) => Err(e),
                Ok(mut full_path) => {
                    let mut cur = match guard.get_node_mut(&full_path) {
                        Ok(n) => n,
                        Err(e) => {
                            drop(guard);
                            self.finish(id, Err(e));
                            return Ok(id);
                        }
                    };
                    let mut err = None;
                    for seg in &parts {
                        match cur {
                            MemNode::Dir {
                                children,
                                denied_children,
                            } => {
                                if denied_children.contains(seg) {
                                    err = Some(FsError::PermissionDenied(format!(
                                        "access denied for '{seg}'"
                                    )));
                                    break;
                                }
                                cur = children
                                    .entry(seg.clone())
                                    .or_insert_with(MemNode::empty_dir);
                                if !matches!(cur, MemNode::Dir { .. }) {
                                    err = Some(FsError::AlreadyExists(seg.clone()));
                                    break;
                                }
                            }
                            MemNode::File { .. } => {
                                err = Some(FsError::AlreadyExists(seg.clone()));
                                break;
                            }
                        }
                    }
                    if let Some(e) = err {
                        Err(e)
                    } else {
                        full_path.extend(parts);
                        Ok(FsOutput::Handle(self.alloc_handle_locked(
                            &mut guard,
                            full_path,
                            FsEntryKind::Directory,
                        )))
                    }
                }
            }
        };
        self.finish(id, res);
        Ok(id)
    }

    fn remove(&self, dir: FsHandle, name: &str, recursive: bool) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        if recursive && !self.capabilities().recursive_delete {
            return Err(FsError::Unsupported(
                "recursive_delete is unsupported on this backend",
            ));
        }
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            match guard.resolve_handle(dir).map(|p| p.to_vec()) {
                Err(e) => Err(e),
                Ok(path) => match guard.get_node_mut(&path) {
                    Ok(MemNode::Dir {
                        children,
                        denied_children,
                    }) => {
                        if denied_children.contains(name) {
                            Err(FsError::PermissionDenied(format!(
                                "access denied for '{name}'"
                            )))
                        } else {
                            match children.get(name) {
                                None => Err(FsError::NotFound(name.to_string())),
                                Some(MemNode::Dir { children: sub, .. })
                                    if !sub.is_empty() && !recursive =>
                                {
                                    Err(FsError::Io("directory not empty".into()))
                                }
                                Some(_) => {
                                    children.remove(name);
                                    Ok(FsOutput::Unit)
                                }
                            }
                        }
                    }
                    Ok(MemNode::File { .. }) => {
                        Err(FsError::Io("handle is not a directory".into()))
                    }
                    Err(e) => Err(e),
                },
            }
        };
        self.finish(id, res);
        Ok(id)
    }

    fn rename(
        &self,
        src_dir: FsHandle,
        src_name: &str,
        dst_dir: FsHandle,
        dst_name: &str,
    ) -> Result<FsOpId, FsError> {
        if !self.capabilities().rename {
            return Err(FsError::Unsupported("rename is unsupported on this backend"));
        }
        validate_child_name(src_name)?;
        validate_child_name(dst_name)?;
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            let paths = guard
                .resolve_handle(src_dir)
                .map(|p| p.to_vec())
                .and_then(|s| guard.resolve_handle(dst_dir).map(|d| (s, d.to_vec())));
            match paths {
                Err(e) => Err(e),
                Ok((src_path, dst_path)) => {
                    let removed = match guard.get_node_mut(&src_path) {
                        Ok(MemNode::Dir {
                            children,
                            denied_children,
                        }) => {
                            if denied_children.contains(src_name) {
                                Err(FsError::PermissionDenied(src_name.to_string()))
                            } else {
                                children
                                    .remove(src_name)
                                    .ok_or_else(|| FsError::NotFound(src_name.to_string()))
                            }
                        }
                        Ok(MemNode::File { .. }) => {
                            Err(FsError::Io("src_dir is not a directory".into()))
                        }
                        Err(e) => Err(e),
                    };
                    match removed {
                        Err(e) => Err(e),
                        Ok(node) => {
                            let kind = node.kind();
                            match guard.get_node_mut(&dst_path) {
                                Ok(MemNode::Dir {
                                    children,
                                    denied_children,
                                }) => {
                                    if denied_children.contains(dst_name) {
                                        Err(FsError::PermissionDenied(dst_name.to_string()))
                                    } else {
                                        children.insert(dst_name.to_string(), node);
                                        let mut new_path = dst_path;
                                        new_path.push(dst_name.to_string());
                                        Ok(FsOutput::Handle(self.alloc_handle_locked(
                                            &mut guard, new_path, kind,
                                        )))
                                    }
                                }
                                Ok(MemNode::File { .. }) => {
                                    Err(FsError::Io("dst_dir is not a directory".into()))
                                }
                                Err(e) => Err(e),
                            }
                        }
                    }
                }
            }
        };
        self.finish(id, res);
        Ok(id)
    }

    fn open_file_picker(&self, _opts: FilePickerOptions) -> Result<FsOpId, FsError> {
        if !self.capabilities().file_picker {
            return Err(FsError::Unsupported(
                "file_picker is unsupported on this backend",
            ));
        }
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            match guard.simulated_open_pick.clone() {
                None => Ok(FsOutput::Picked {
                    cancelled: true,
                    handles: Vec::new(),
                }),
                Some(paths) => {
                    let mut out = Vec::with_capacity(paths.len());
                    for p in paths {
                        let kind = guard
                            .get_node(&p)
                            .map(MemNode::kind)
                            .unwrap_or(FsEntryKind::File);
                        out.push(self.alloc_handle_locked(&mut guard, p, kind));
                    }
                    Ok(FsOutput::Picked {
                        cancelled: false,
                        handles: out,
                    })
                }
            }
        };
        self.finish(id, res);
        Ok(id)
    }

    fn save_file_picker(&self, _opts: SavePickerOptions) -> Result<FsOpId, FsError> {
        if !self.capabilities().save_picker {
            return Err(FsError::Unsupported(
                "save_picker is unsupported on this backend",
            ));
        }
        let id = self.alloc_op();
        let res = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            match guard.simulated_save_pick.clone() {
                None => Ok(FsOutput::Saved {
                    cancelled: true,
                    handle: None,
                }),
                Some(p) => {
                    let info = self.alloc_handle_locked(&mut guard, p, FsEntryKind::File);
                    Ok(FsOutput::Saved {
                        cancelled: false,
                        handle: Some(info),
                    })
                }
            }
        };
        self.finish(id, res);
        Ok(id)
    }

    fn poll_completions(&self, max: usize) -> Vec<FsCompletion> {
        let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let n = max.min(guard.completed.len());
        guard.completed.drain(..n).collect()
    }

    fn pending_count(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .completed
            .len()
    }
}

// ============================================================================
// Native Off-Render-Thread LocalFsBackend (macOS / Desktop)
// ============================================================================

#[cfg(not(target_arch = "wasm32"))]
enum LocalFsJob {
    OpenAppDir {
        id: FsOpId,
        kind: AppDirKind,
    },
    OpenPath {
        id: FsOpId,
        path: PathBuf,
    },
    OpenChild {
        id: FsOpId,
        dir: PathBuf,
        name: String,
    },
    Metadata {
        id: FsOpId,
        path: PathBuf,
    },
    Exists {
        id: FsOpId,
        dir: PathBuf,
        name: String,
    },
    ReadBytes {
        id: FsOpId,
        path: PathBuf,
        max_bytes: u64,
    },
    ReadRange {
        id: FsOpId,
        path: PathBuf,
        offset: u64,
        len: u64,
    },
    WriteBytes {
        id: FsOpId,
        path: PathBuf,
        data: Vec<u8>,
        atomic: bool,
    },
    AppendBytes {
        id: FsOpId,
        path: PathBuf,
        data: Vec<u8>,
    },
    ReadDir {
        id: FsOpId,
        dir: PathBuf,
        cursor: Option<String>,
        limit: usize,
    },
    CreateDirAll {
        id: FsOpId,
        dir: PathBuf,
        parts: Vec<String>,
    },
    Remove {
        id: FsOpId,
        dir: PathBuf,
        name: String,
        recursive: bool,
    },
    Rename {
        id: FsOpId,
        src: PathBuf,
        dst: PathBuf,
    },
    Shutdown,
}

#[cfg(not(target_arch = "wasm32"))]
struct LocalFsShared {
    handles: HashMap<FsHandle, PathBuf>,
    completed: VecDeque<FsCompletion>,
    in_flight: usize,
    wakeup: Option<FsWakeupHook>,
    next_handle: AtomicU64,
}

#[cfg(not(target_arch = "wasm32"))]
impl LocalFsShared {
    fn register_path(&mut self, path: PathBuf, kind: FsEntryKind) -> FsHandleInfo {
        let handle = FsHandle(self.next_handle.fetch_add(1, Ordering::Relaxed));
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let display_path = Some(path.to_string_lossy().into_owned());
        self.handles.insert(handle, path);
        FsHandleInfo {
            handle,
            name,
            kind,
            display_path,
        }
    }
}

/// Application standard directory paths for [`LocalFsBackend`].
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct LocalAppDirRoots {
    /// Persistent data directory root.
    pub data: PathBuf,
    /// Evictable cache directory root.
    pub cache: PathBuf,
    /// Temporary scratch directory root.
    pub temp: PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl LocalAppDirRoots {
    /// Resolves standard macOS / Unix application directories for `app_name`.
    #[must_use]
    pub fn for_app(app_name: &str) -> Self {
        let safe = if app_name.is_empty() { "lim-app" } else { app_name };
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            Self {
                data: home.join("Library/Application Support").join(safe),
                cache: home.join("Library/Caches").join(safe),
                temp: std::env::temp_dir().join(safe),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let base = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
                .unwrap_or_else(std::env::temp_dir);
            let cache = std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
                .unwrap_or_else(std::env::temp_dir);
            Self {
                data: base.join(safe),
                cache: cache.join(safe),
                temp: std::env::temp_dir().join(safe),
            }
        }
    }

    /// Creates isolated data/cache/temp roots inside a custom directory (ideal for tests).
    #[must_use]
    pub fn under(base: impl Into<PathBuf>) -> Self {
        let root = base.into();
        Self {
            data: root.join("data"),
            cache: root.join("cache"),
            temp: root.join("temp"),
        }
    }

    fn path_for(&self, kind: AppDirKind) -> PathBuf {
        match kind {
            AppDirKind::Data => self.data.clone(),
            AppDirKind::Cache => self.cache.clone(),
            AppDirKind::Temp => self.temp.clone(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn map_io_error(err: std::io::Error, ctx: &Path) -> FsError {
    use std::io::ErrorKind;
    match err.kind() {
        ErrorKind::NotFound => FsError::NotFound(ctx.to_string_lossy().into_owned()),
        ErrorKind::AlreadyExists => FsError::AlreadyExists(ctx.to_string_lossy().into_owned()),
        ErrorKind::PermissionDenied => {
            FsError::PermissionDenied(format!("{}: {err}", ctx.display()))
        }
        _ => FsError::Io(format!("{}: {err}", ctx.display())),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn entry_kind_from_meta(meta: &fs::Metadata) -> FsEntryKind {
    if meta.is_file() {
        FsEntryKind::File
    } else if meta.is_dir() {
        FsEntryKind::Directory
    } else {
        FsEntryKind::Other
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn atomic_write_file(path: &Path, data: &[u8]) -> Result<(), FsError> {
    let parent = path
        .parent()
        .ok_or(FsError::InvalidPath("target path has no parent directory"))?;
    fs::create_dir_all(parent).map_err(|e| map_io_error(e, parent))?;
    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let tmp_path = parent.join(format!(".{file_name}.limtmp-{pid}-{seq}"));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        f.write_all(data)?;
        f.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(map_io_error(e, &tmp_path));
    }

    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(map_io_error(e, path));
    }
    Ok(())
}

/// Off-render-thread native filesystem backend using atomic temp-file + `sync_all` + rename.
#[cfg(not(target_arch = "wasm32"))]
pub struct LocalFsBackend {
    next_op: AtomicU64,
    tx: Mutex<mpsc::Sender<LocalFsJob>>,
    shared: Arc<Mutex<LocalFsShared>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl LocalFsBackend {
    /// Creates a [`LocalFsBackend`] anchored at `roots` with a dedicated background worker thread.
    pub fn new(roots: LocalAppDirRoots) -> Result<Self, FsError> {
        let (tx, rx) = mpsc::channel::<LocalFsJob>();
        let shared = Arc::new(Mutex::new(LocalFsShared {
            handles: HashMap::new(),
            completed: VecDeque::new(),
            in_flight: 0,
            wakeup: None,
            next_handle: AtomicU64::new(1),
        }));
        let shared_worker = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("lim-fs-worker".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    if matches!(job, LocalFsJob::Shutdown) {
                        break;
                    }
                    let (id, result) = execute_local_job(&roots, &shared_worker, job);
                    let hook = {
                        let mut guard = shared_worker.lock().unwrap_or_else(|p| p.into_inner());
                        guard.in_flight = guard.in_flight.saturating_sub(1);
                        guard.completed.push_back(FsCompletion { id, result });
                        guard.wakeup.clone()
                    };
                    if let Some(h) = hook {
                        h();
                    }
                }
            })
            .map_err(|e| FsError::Io(format!("failed to spawn lim-fs-worker: {e}")))?;

        Ok(Self {
            next_op: AtomicU64::new(1),
            tx: Mutex::new(tx),
            shared,
            worker: Mutex::new(Some(worker)),
        })
    }

    fn resolve_handle(&self, handle: FsHandle) -> Result<PathBuf, FsError> {
        self.shared
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .handles
            .get(&handle)
            .cloned()
            .ok_or(FsError::InvalidHandle(handle.0))
    }

    fn submit(&self, job: LocalFsJob, id: FsOpId) -> Result<FsOpId, FsError> {
        {
            let mut guard = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            guard.in_flight += 1;
        }
        let sent = self.tx.lock().unwrap_or_else(|p| p.into_inner()).send(job);
        if sent.is_err() {
            let mut guard = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            guard.in_flight = guard.in_flight.saturating_sub(1);
            return Err(FsError::Io("lim-fs worker thread stopped".into()));
        }
        Ok(id)
    }

    fn alloc_op(&self) -> FsOpId {
        FsOpId(self.next_op.fetch_add(1, Ordering::Relaxed))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for LocalFsBackend {
    fn drop(&mut self) {
        let _ = self
            .tx
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send(LocalFsJob::Shutdown);
        if let Some(handle) = self.worker.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = handle.join();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn execute_local_job(
    roots: &LocalAppDirRoots,
    shared: &Arc<Mutex<LocalFsShared>>,
    job: LocalFsJob,
) -> (FsOpId, Result<FsOutput, FsError>) {
    match job {
        LocalFsJob::OpenAppDir { id, kind } => {
            let path = roots.path_for(kind);
            let res = fs::create_dir_all(&path)
                .map_err(|e| map_io_error(e, &path))
                .map(|()| {
                    let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
                    FsOutput::Handle(g.register_path(path, FsEntryKind::Directory))
                });
            (id, res)
        }
        LocalFsJob::OpenPath { id, path } => {
            let kind = fs::metadata(&path)
                .map(|m| entry_kind_from_meta(&m))
                .unwrap_or(FsEntryKind::File);
            let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
            (id, Ok(FsOutput::Handle(g.register_path(path, kind))))
        }
        LocalFsJob::OpenChild { id, dir, name } => {
            let child = dir.join(&name);
            let kind = fs::metadata(&child)
                .map(|m| entry_kind_from_meta(&m))
                .unwrap_or(FsEntryKind::File);
            let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
            (id, Ok(FsOutput::Handle(g.register_path(child, kind))))
        }
        LocalFsJob::Metadata { id, path } => {
            let res = fs::metadata(&path)
                .map_err(|e| map_io_error(e, &path))
                .map(|meta| {
                    let kind = entry_kind_from_meta(&meta);
                    let modified_ms = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as u64);
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.to_string_lossy().into_owned());
                    FsOutput::Metadata(FsMetadata {
                        kind,
                        size: if kind == FsEntryKind::File {
                            Some(meta.len())
                        } else {
                            None
                        },
                        readonly: meta.permissions().readonly(),
                        modified_ms,
                        name,
                        display_path: Some(path.to_string_lossy().into_owned()),
                    })
                });
            (id, res)
        }
        LocalFsJob::Exists { id, dir, name } => {
            let target = dir.join(&name);
            let res = match fs::symlink_metadata(&target) {
                Ok(_) => Ok(FsOutput::Bool(true)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(FsOutput::Bool(false)),
                Err(e) => Err(map_io_error(e, &target)),
            };
            (id, res)
        }
        LocalFsJob::ReadBytes {
            id,
            path,
            max_bytes,
        } => {
            let res = (|| {
                let f = File::open(&path).map_err(|e| map_io_error(e, &path))?;
                if let Ok(meta) = f.metadata()
                    && meta.is_file()
                    && meta.len() > max_bytes
                {
                    return Err(FsError::TooLarge {
                        max_bytes,
                        actual: Some(meta.len()),
                    });
                }
                let cap = max_bytes.min(1024 * 1024) as usize;
                let mut buf = Vec::with_capacity(cap);
                let mut limited = f.take(max_bytes.saturating_add(1));
                limited
                    .read_to_end(&mut buf)
                    .map_err(|e| map_io_error(e, &path))?;
                if (buf.len() as u64) > max_bytes {
                    return Err(FsError::TooLarge {
                        max_bytes,
                        actual: None,
                    });
                }
                Ok(FsOutput::Bytes(Arc::from(buf)))
            })();
            (id, res)
        }
        LocalFsJob::ReadRange {
            id,
            path,
            offset,
            len,
        } => {
            let res = (|| {
                let mut f = File::open(&path).map_err(|e| map_io_error(e, &path))?;
                let total_size = f.metadata().ok().map(|m| m.len());
                f.seek(SeekFrom::Start(offset))
                    .map_err(|e| map_io_error(e, &path))?;
                let mut buf = Vec::with_capacity(len.min(1024 * 1024) as usize);
                let n = f
                    .take(len)
                    .read_to_end(&mut buf)
                    .map_err(|e| map_io_error(e, &path))?;
                let eof = match total_size {
                    Some(total) => offset.saturating_add(n as u64) >= total,
                    None => (n as u64) < len,
                };
                Ok(FsOutput::ReadRange {
                    data: Arc::from(buf),
                    eof,
                    total_size,
                })
            })();
            (id, res)
        }
        LocalFsJob::WriteBytes {
            id,
            path,
            data,
            atomic,
        } => {
            let res = if atomic {
                atomic_write_file(&path, &data).map(|()| FsOutput::Unit)
            } else {
                if let Some(parent) = path.parent()
                    && let Err(e) = fs::create_dir_all(parent)
                {
                    return (id, Err(map_io_error(e, parent)));
                }
                fs::write(&path, &data)
                    .map_err(|e| map_io_error(e, &path))
                    .map(|()| FsOutput::Unit)
            };
            (id, res)
        }
        LocalFsJob::AppendBytes { id, path, data } => {
            let res = (|| {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(|e| map_io_error(e, parent))?;
                }
                let mut f = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)
                    .map_err(|e| map_io_error(e, &path))?;
                f.write_all(&data).map_err(|e| map_io_error(e, &path))?;
                Ok(FsOutput::Unit)
            })();
            (id, res)
        }
        LocalFsJob::ReadDir {
            id,
            dir,
            cursor,
            limit,
        } => {
            let res = (|| {
                let rd = fs::read_dir(&dir).map_err(|e| map_io_error(e, &dir))?;
                let mut entries = Vec::new();
                for item in rd {
                    let entry = item.map_err(|e| map_io_error(e, &dir))?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if let Some(c) = &cursor
                        && name.as_str() <= c.as_str()
                    {
                        continue;
                    }
                    let meta = entry.metadata().ok();
                    let kind = meta
                        .as_ref()
                        .map(entry_kind_from_meta)
                        .unwrap_or(FsEntryKind::Other);
                    let size = meta.and_then(|m| if m.is_file() { Some(m.len()) } else { None });
                    entries.push(FsDirEntry { name, kind, size });
                }
                entries.sort_by(|a, b| a.name.cmp(&b.name));
                let has_more = entries.len() > limit;
                entries.truncate(limit);
                let next_cursor = if has_more {
                    entries.last().map(|e| e.name.clone())
                } else {
                    None
                };
                Ok(FsOutput::DirPage {
                    entries,
                    next_cursor,
                })
            })();
            (id, res)
        }
        LocalFsJob::CreateDirAll { id, dir, parts } => {
            let mut full = dir;
            for p in parts {
                full.push(p);
            }
            let res = fs::create_dir_all(&full)
                .map_err(|e| map_io_error(e, &full))
                .map(|()| {
                    let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
                    FsOutput::Handle(g.register_path(full, FsEntryKind::Directory))
                });
            (id, res)
        }
        LocalFsJob::Remove {
            id,
            dir,
            name,
            recursive,
        } => {
            let target = dir.join(&name);
            let res = match fs::symlink_metadata(&target) {
                Err(e) => Err(map_io_error(e, &target)),
                Ok(meta) => {
                    let op = if meta.is_dir() {
                        if recursive {
                            fs::remove_dir_all(&target)
                        } else {
                            fs::remove_dir(&target)
                        }
                    } else {
                        fs::remove_file(&target)
                    };
                    op.map_err(|e| map_io_error(e, &target))
                        .map(|()| FsOutput::Unit)
                }
            };
            (id, res)
        }
        LocalFsJob::Rename { id, src, dst } => {
            let res = fs::rename(&src, &dst)
                .map_err(|e| map_io_error(e, &src))
                .map(|()| {
                    let kind = fs::metadata(&dst)
                        .map(|m| entry_kind_from_meta(&m))
                        .unwrap_or(FsEntryKind::File);
                    let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
                    FsOutput::Handle(g.register_path(dst, kind))
                });
            (id, res)
        }
        LocalFsJob::Shutdown => unreachable!(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl FsBackend for LocalFsBackend {
    fn capabilities(&self) -> FsCapabilities {
        FsCapabilities {
            open_path: true,
            append: true,
            atomic_replace: true,
            seekable_read: true,
            recursive_delete: true,
            rename: true,
            file_picker: cfg!(target_os = "macos"),
            save_picker: cfg!(target_os = "macos"),
            picker_requires_user_activation: false,
        }
    }

    fn set_wakeup_hook(&self, wakeup: Option<FsWakeupHook>) {
        self.shared.lock().unwrap_or_else(|p| p.into_inner()).wakeup = wakeup;
    }

    fn open_app_dir(&self, kind: AppDirKind) -> Result<FsOpId, FsError> {
        let id = self.alloc_op();
        self.submit(LocalFsJob::OpenAppDir { id, kind }, id)
    }

    fn open_path(&self, path: &str) -> Result<FsOpId, FsError> {
        if path.is_empty() || path.as_bytes().contains(&0) {
            return Err(FsError::InvalidPath("path must be non-empty without NUL"));
        }
        let pb = PathBuf::from(path);
        if pb.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(FsError::InvalidPath("path must not contain '..'"));
        }
        let id = self.alloc_op();
        self.submit(LocalFsJob::OpenPath { id, path: pb }, id)
    }

    fn open_child(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        let dir_path = self.resolve_handle(dir)?;
        let id = self.alloc_op();
        self.submit(
            LocalFsJob::OpenChild {
                id,
                dir: dir_path,
                name: name.to_string(),
            },
            id,
        )
    }

    fn release_handle(&self, handle: FsHandle) -> Result<(), FsError> {
        let removed = self
            .shared
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .handles
            .remove(&handle)
            .is_some();
        if removed {
            Ok(())
        } else {
            Err(FsError::InvalidHandle(handle.0))
        }
    }

    fn metadata(&self, handle: FsHandle) -> Result<FsOpId, FsError> {
        let path = self.resolve_handle(handle)?;
        let id = self.alloc_op();
        self.submit(LocalFsJob::Metadata { id, path }, id)
    }

    fn exists(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        let dir_path = self.resolve_handle(dir)?;
        let id = self.alloc_op();
        self.submit(
            LocalFsJob::Exists {
                id,
                dir: dir_path,
                name: name.to_string(),
            },
            id,
        )
    }

    fn read_bytes(&self, handle: FsHandle, max_bytes: u64) -> Result<FsOpId, FsError> {
        let path = self.resolve_handle(handle)?;
        let id = self.alloc_op();
        self.submit(
            LocalFsJob::ReadBytes {
                id,
                path,
                max_bytes,
            },
            id,
        )
    }

    fn read_range(&self, handle: FsHandle, offset: u64, len: u64) -> Result<FsOpId, FsError> {
        validate_range(offset, len, DEFAULT_MAX_READ_BYTES)?;
        let path = self.resolve_handle(handle)?;
        let id = self.alloc_op();
        self.submit(
            LocalFsJob::ReadRange {
                id,
                path,
                offset,
                len,
            },
            id,
        )
    }

    fn write_bytes(&self, handle: FsHandle, data: Vec<u8>, atomic: bool) -> Result<FsOpId, FsError> {
        let path = self.resolve_handle(handle)?;
        let id = self.alloc_op();
        self.submit(
            LocalFsJob::WriteBytes {
                id,
                path,
                data,
                atomic,
            },
            id,
        )
    }

    fn append_bytes(&self, handle: FsHandle, data: Vec<u8>) -> Result<FsOpId, FsError> {
        let path = self.resolve_handle(handle)?;
        let id = self.alloc_op();
        self.submit(LocalFsJob::AppendBytes { id, path, data }, id)
    }

    fn read_dir(
        &self,
        dir: FsHandle,
        cursor: Option<String>,
        limit: usize,
    ) -> Result<FsOpId, FsError> {
        let dir_path = self.resolve_handle(dir)?;
        let id = self.alloc_op();
        self.submit(
            LocalFsJob::ReadDir {
                id,
                dir: dir_path,
                cursor,
                limit: limit.clamp(1, 1024),
            },
            id,
        )
    }

    fn create_dir_all(&self, dir: FsHandle, rel_path: &str) -> Result<FsOpId, FsError> {
        let parts = validate_relative_path(rel_path)?;
        let dir_path = self.resolve_handle(dir)?;
        let id = self.alloc_op();
        self.submit(
            LocalFsJob::CreateDirAll {
                id,
                dir: dir_path,
                parts,
            },
            id,
        )
    }

    fn remove(&self, dir: FsHandle, name: &str, recursive: bool) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        let dir_path = self.resolve_handle(dir)?;
        let id = self.alloc_op();
        self.submit(
            LocalFsJob::Remove {
                id,
                dir: dir_path,
                name: name.to_string(),
                recursive,
            },
            id,
        )
    }

    fn rename(
        &self,
        src_dir: FsHandle,
        src_name: &str,
        dst_dir: FsHandle,
        dst_name: &str,
    ) -> Result<FsOpId, FsError> {
        validate_child_name(src_name)?;
        validate_child_name(dst_name)?;
        let src = self.resolve_handle(src_dir)?.join(src_name);
        let dst = self.resolve_handle(dst_dir)?.join(dst_name);
        let id = self.alloc_op();
        self.submit(LocalFsJob::Rename { id, src, dst }, id)
    }

    fn open_file_picker(&self, opts: FilePickerOptions) -> Result<FsOpId, FsError> {
        #[cfg(target_os = "macos")]
        {
            let id = self.alloc_op();
            let shared = Arc::clone(&self.shared);
            {
                let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
                g.in_flight += 1;
            }
            let res = macos::launch_open_panel(opts, move |picked| {
                let hook = {
                    let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
                    g.in_flight = g.in_flight.saturating_sub(1);
                    let output = match picked {
                        None => FsOutput::Picked {
                            cancelled: true,
                            handles: Vec::new(),
                        },
                        Some(paths) => {
                            let handles = paths
                                .into_iter()
                                .map(|p| {
                                    let kind = fs::metadata(&p)
                                        .map(|m| entry_kind_from_meta(&m))
                                        .unwrap_or(FsEntryKind::File);
                                    g.register_path(p, kind)
                                })
                                .collect();
                            FsOutput::Picked {
                                cancelled: false,
                                handles,
                            }
                        }
                    };
                    g.completed.push_back(FsCompletion {
                        id,
                        result: Ok(output),
                    });
                    g.wakeup.clone()
                };
                if let Some(h) = hook {
                    h();
                }
            });
            if let Err(e) = res {
                let mut g = self.shared.lock().unwrap_or_else(|p| p.into_inner());
                g.in_flight = g.in_flight.saturating_sub(1);
                return Err(e);
            }
            Ok(id)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = opts;
            Err(FsError::Unsupported(
                "file picker is unsupported on this local target",
            ))
        }
    }

    fn save_file_picker(&self, opts: SavePickerOptions) -> Result<FsOpId, FsError> {
        #[cfg(target_os = "macos")]
        {
            let id = self.alloc_op();
            let shared = Arc::clone(&self.shared);
            {
                let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
                g.in_flight += 1;
            }
            let res = macos::launch_save_panel(opts, move |picked| {
                let hook = {
                    let mut g = shared.lock().unwrap_or_else(|p| p.into_inner());
                    g.in_flight = g.in_flight.saturating_sub(1);
                    let output = match picked {
                        None => FsOutput::Saved {
                            cancelled: true,
                            handle: None,
                        },
                        Some(path) => {
                            let info = g.register_path(path, FsEntryKind::File);
                            FsOutput::Saved {
                                cancelled: false,
                                handle: Some(info),
                            }
                        }
                    };
                    g.completed.push_back(FsCompletion {
                        id,
                        result: Ok(output),
                    });
                    g.wakeup.clone()
                };
                if let Some(h) = hook {
                    h();
                }
            });
            if let Err(e) = res {
                let mut g = self.shared.lock().unwrap_or_else(|p| p.into_inner());
                g.in_flight = g.in_flight.saturating_sub(1);
                return Err(e);
            }
            Ok(id)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = opts;
            Err(FsError::Unsupported(
                "save picker is unsupported on this local target",
            ))
        }
    }

    fn poll_completions(&self, max: usize) -> Vec<FsCompletion> {
        let mut g = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        let n = max.min(g.completed.len());
        g.completed.drain(..n).collect()
    }

    fn pending_count(&self) -> usize {
        let g = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        g.in_flight + g.completed.len()
    }
}

// ============================================================================
// Strongly-Typed NativeFsBridge (Android SAF & Web OPFS / FileSystemAccess)
// ============================================================================

/// Strongly-typed request emitted by [`NativeFsBridge`] for Android/Web platform shells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeFsRequest {
    /// Session generation at submission time (prevents stale completions across restarts).
    pub session_gen: u64,
    /// Operation identifier.
    pub id: FsOpId,
    /// Structured operation kind and arguments.
    pub op: NativeFsOp,
}

/// Operation variants queued onto [`NativeFsBridge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeFsOp {
    /// Open standard app directory (`Data` / `Cache` / `Temp`).
    OpenAppDir {
        /// Standard directory kind.
        kind: AppDirKind,
    },
    /// Open a direct native path (Android private paths; rejected on Web).
    OpenPath {
        /// Filesystem path string.
        path: String,
    },
    /// Open a single child beneath `dir`.
    OpenChild {
        /// Directory capability handle.
        dir: FsHandle,
        /// Validated child name.
        name: String,
    },
    /// Release a capability handle on the native shell side.
    ReleaseHandle {
        /// Handle being released.
        handle: FsHandle,
    },
    /// Query metadata for `handle`.
    Metadata {
        /// Target handle.
        handle: FsHandle,
    },
    /// Check existence of child `name` inside `dir`.
    Exists {
        /// Directory handle.
        dir: FsHandle,
        /// Validated child name.
        name: String,
    },
    /// Bounded full read.
    ReadBytes {
        /// File handle.
        handle: FsHandle,
        /// Maximum permitted bytes.
        max_bytes: u64,
    },
    /// Random-access range read.
    ReadRange {
        /// File handle.
        handle: FsHandle,
        /// Byte start offset.
        offset: u64,
        /// Maximum byte length.
        len: u64,
    },
    /// Write bytes (`atomic == true` requests temp-file atomic replacement where supported).
    WriteBytes {
        /// Target file handle.
        handle: FsHandle,
        /// Payload bytes.
        data: Vec<u8>,
        /// Whether atomic replacement was requested.
        atomic: bool,
    },
    /// Append bytes to `handle`.
    AppendBytes {
        /// Target file handle.
        handle: FsHandle,
        /// Bytes to append.
        data: Vec<u8>,
    },
    /// Paginated directory listing.
    ReadDir {
        /// Directory handle.
        dir: FsHandle,
        /// Optional pagination cursor.
        cursor: Option<String>,
        /// Page size limit.
        limit: usize,
    },
    /// Create nested relative directories beneath `dir`.
    CreateDirAll {
        /// Base directory handle.
        dir: FsHandle,
        /// Validated path segments.
        parts: Vec<String>,
    },
    /// Remove child entry beneath `dir`.
    Remove {
        /// Parent directory handle.
        dir: FsHandle,
        /// Child segment name.
        name: String,
        /// Whether recursive removal was requested.
        recursive: bool,
    },
    /// Rename/move entry, returning a fresh handle.
    Rename {
        /// Source parent directory handle.
        src_dir: FsHandle,
        /// Source child segment.
        src_name: String,
        /// Destination parent directory handle.
        dst_dir: FsHandle,
        /// Destination child segment.
        dst_name: String,
    },
    /// Open file/directory picker.
    OpenFilePicker {
        /// Picker configuration.
        opts: FilePickerOptions,
    },
    /// Save file picker.
    SaveFilePicker {
        /// Save picker configuration.
        opts: SavePickerOptions,
    },
}

/// Narrow synchronous activation hook used on Web to invoke `window.showOpenFilePicker` /
/// `window.showSaveFilePicker` inside a transient browser user activation window.
pub type ActivationPickerHook = Arc<dyn Fn(&NativeFsRequest) -> Result<(), FsError> + Send + Sync>;

struct NativeFsBridgeState {
    session_gen: u64,
    caps: FsCapabilities,
    active_handles: std::collections::HashSet<FsHandle>,
    pending_requests: VecDeque<NativeFsRequest>,
    in_flight: HashMap<FsOpId, u64>,
    completed: VecDeque<FsCompletion>,
    wakeup: Option<FsWakeupHook>,
    activation_picker_hook: Option<ActivationPickerHook>,
}

/// Thread-safe bridge connecting `lim-fs` to Android SAF / Java shells and Web OPFS /
/// FileSystemAccess shells.
#[derive(Clone)]
pub struct NativeFsBridge {
    next_op: Arc<AtomicU64>,
    next_handle: Arc<AtomicU64>,
    state: Arc<Mutex<NativeFsBridgeState>>,
}

impl Default for NativeFsBridge {
    fn default() -> Self {
        Self::new(FsCapabilities {
            open_path: !cfg!(target_arch = "wasm32"),
            append: !cfg!(target_arch = "wasm32"),
            atomic_replace: !cfg!(target_arch = "wasm32"),
            seekable_read: true,
            recursive_delete: true,
            rename: true,
            file_picker: true,
            save_picker: true,
            picker_requires_user_activation: cfg!(target_arch = "wasm32"),
        })
    }
}

impl NativeFsBridge {
    /// Creates a new [`NativeFsBridge`] with explicit initial capabilities.
    #[must_use]
    pub fn new(caps: FsCapabilities) -> Self {
        Self {
            next_op: Arc::new(AtomicU64::new(1)),
            next_handle: Arc::new(AtomicU64::new(1)),
            state: Arc::new(Mutex::new(NativeFsBridgeState {
                session_gen: 1,
                caps,
                active_handles: std::collections::HashSet::new(),
                pending_requests: VecDeque::new(),
                in_flight: HashMap::new(),
                completed: VecDeque::new(),
                wakeup: None,
                activation_picker_hook: None,
            })),
        }
    }

    /// Updates the bridge's advertised capabilities (e.g. after Web feature detection).
    pub fn set_capabilities(&self, caps: FsCapabilities) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).caps = caps;
    }

    /// Installs or clears the Web synchronous transient-user-activation picker hook.
    pub fn set_activation_picker_hook(&self, hook: Option<ActivationPickerHook>) {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .activation_picker_hook = hook;
    }

    /// Advances the session generation, clearing stale handles and queued operations.
    pub fn reset_session(&self) -> u64 {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        g.session_gen = g.session_gen.saturating_add(1);
        g.active_handles.clear();
        g.pending_requests.clear();
        g.in_flight.clear();
        g.completed.clear();
        g.session_gen
    }

    /// Allocates a fresh monotonic [`FsHandle`] registered as live in this bridge.
    #[must_use]
    pub fn alloc_handle(&self) -> FsHandle {
        let h = FsHandle(self.next_handle.fetch_add(1, Ordering::Relaxed));
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .active_handles
            .insert(h);
        h
    }

    /// Drains up to `max` pending requests for the Android/Web shell to execute.
    pub fn poll_pending_requests(&self, max: usize) -> Vec<NativeFsRequest> {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let n = max.min(g.pending_requests.len());
        g.pending_requests.drain(..n).collect()
    }

    /// Completes an in-flight bridge request from the Android/Web shell and triggers wakeup.
    ///
    /// Completions from stale `session_gen` values are dropped safely.
    pub fn complete_op(
        &self,
        session_gen: u64,
        id: FsOpId,
        result: Result<FsOutput, FsError>,
    ) -> bool {
        let hook = {
            let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if g.session_gen != session_gen {
                return false;
            }
            if g.in_flight.remove(&id) != Some(session_gen) {
                return false;
            }
            // Register any handles returned in output so subsequent calls pass handle checks.
            if let Ok(ref out) = result {
                match out {
                    FsOutput::Handle(info) => {
                        g.active_handles.insert(info.handle);
                    }
                    FsOutput::Picked { handles, .. } => {
                        for h in handles {
                            g.active_handles.insert(h.handle);
                        }
                    }
                    FsOutput::Saved {
                        handle: Some(info), ..
                    } => {
                        g.active_handles.insert(info.handle);
                    }
                    _ => {}
                }
            }
            g.completed.push_back(FsCompletion { id, result });
            g.wakeup.clone()
        };
        if let Some(h) = hook {
            h();
        }
        true
    }

    fn require_live_handle(&self, handle: FsHandle) -> Result<(), FsError> {
        let g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if g.active_handles.contains(&handle) {
            Ok(())
        } else {
            Err(FsError::InvalidHandle(handle.0))
        }
    }

    fn enqueue(&self, op: NativeFsOp) -> Result<FsOpId, FsError> {
        let id = FsOpId(self.next_op.fetch_add(1, Ordering::Relaxed));
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let session_gen = g.session_gen;
        g.in_flight.insert(id, session_gen);
        g.pending_requests.push_back(NativeFsRequest {
            session_gen,
            id,
            op,
        });
        Ok(id)
    }

    fn enqueue_picker(&self, op: NativeFsOp) -> Result<FsOpId, FsError> {
        let id = FsOpId(self.next_op.fetch_add(1, Ordering::Relaxed));
        let (req, hook) = {
            let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
            let session_gen = g.session_gen;
            let req = NativeFsRequest {
                session_gen,
                id,
                op,
            };
            g.in_flight.insert(id, session_gen);
            let hook = g.activation_picker_hook.clone();
            if hook.is_none() {
                g.pending_requests.push_back(req.clone());
            }
            (req, hook)
        };
        if let Some(h) = hook
            && let Err(err) = h(&req)
        {
            let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
            g.in_flight.remove(&id);
            return Err(err);
        }
        Ok(id)
    }
}

impl FsBackend for NativeFsBridge {
    fn capabilities(&self) -> FsCapabilities {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).caps
    }

    fn set_wakeup_hook(&self, wakeup: Option<FsWakeupHook>) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).wakeup = wakeup;
    }

    fn open_app_dir(&self, kind: AppDirKind) -> Result<FsOpId, FsError> {
        self.enqueue(NativeFsOp::OpenAppDir { kind })
    }

    fn open_path(&self, path: &str) -> Result<FsOpId, FsError> {
        if !self.capabilities().open_path {
            return Err(FsError::Unsupported(
                "open_path is unsupported on this platform",
            ));
        }
        if path.is_empty() || path.as_bytes().contains(&0) {
            return Err(FsError::InvalidPath("path must be non-empty without NUL"));
        }
        self.enqueue(NativeFsOp::OpenPath {
            path: path.to_string(),
        })
    }

    fn open_child(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        self.require_live_handle(dir)?;
        self.enqueue(NativeFsOp::OpenChild {
            dir,
            name: name.to_string(),
        })
    }

    fn release_handle(&self, handle: FsHandle) -> Result<(), FsError> {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if !g.active_handles.remove(&handle) {
            return Err(FsError::InvalidHandle(handle.0));
        }
        let session_gen = g.session_gen;
        let id = FsOpId(self.next_op.fetch_add(1, Ordering::Relaxed));
        g.pending_requests.push_back(NativeFsRequest {
            session_gen,
            id,
            op: NativeFsOp::ReleaseHandle { handle },
        });
        Ok(())
    }

    fn metadata(&self, handle: FsHandle) -> Result<FsOpId, FsError> {
        self.require_live_handle(handle)?;
        self.enqueue(NativeFsOp::Metadata { handle })
    }

    fn exists(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        self.require_live_handle(dir)?;
        self.enqueue(NativeFsOp::Exists {
            dir,
            name: name.to_string(),
        })
    }

    fn read_bytes(&self, handle: FsHandle, max_bytes: u64) -> Result<FsOpId, FsError> {
        self.require_live_handle(handle)?;
        self.enqueue(NativeFsOp::ReadBytes { handle, max_bytes })
    }

    fn read_range(&self, handle: FsHandle, offset: u64, len: u64) -> Result<FsOpId, FsError> {
        if !self.capabilities().seekable_read {
            return Err(FsError::Unsupported("seekable_read is unsupported"));
        }
        validate_range(offset, len, DEFAULT_MAX_READ_BYTES)?;
        self.require_live_handle(handle)?;
        self.enqueue(NativeFsOp::ReadRange {
            handle,
            offset,
            len,
        })
    }

    fn write_bytes(&self, handle: FsHandle, data: Vec<u8>, atomic: bool) -> Result<FsOpId, FsError> {
        if atomic && !self.capabilities().atomic_replace {
            return Err(FsError::Unsupported("atomic_replace is unsupported"));
        }
        self.require_live_handle(handle)?;
        self.enqueue(NativeFsOp::WriteBytes {
            handle,
            data,
            atomic,
        })
    }

    fn append_bytes(&self, handle: FsHandle, data: Vec<u8>) -> Result<FsOpId, FsError> {
        if !self.capabilities().append {
            return Err(FsError::Unsupported("append is unsupported"));
        }
        self.require_live_handle(handle)?;
        self.enqueue(NativeFsOp::AppendBytes { handle, data })
    }

    fn read_dir(
        &self,
        dir: FsHandle,
        cursor: Option<String>,
        limit: usize,
    ) -> Result<FsOpId, FsError> {
        self.require_live_handle(dir)?;
        self.enqueue(NativeFsOp::ReadDir {
            dir,
            cursor,
            limit: limit.clamp(1, 1024),
        })
    }

    fn create_dir_all(&self, dir: FsHandle, rel_path: &str) -> Result<FsOpId, FsError> {
        let parts = validate_relative_path(rel_path)?;
        self.require_live_handle(dir)?;
        self.enqueue(NativeFsOp::CreateDirAll { dir, parts })
    }

    fn remove(&self, dir: FsHandle, name: &str, recursive: bool) -> Result<FsOpId, FsError> {
        validate_child_name(name)?;
        if recursive && !self.capabilities().recursive_delete {
            return Err(FsError::Unsupported("recursive_delete is unsupported"));
        }
        self.require_live_handle(dir)?;
        self.enqueue(NativeFsOp::Remove {
            dir,
            name: name.to_string(),
            recursive,
        })
    }

    fn rename(
        &self,
        src_dir: FsHandle,
        src_name: &str,
        dst_dir: FsHandle,
        dst_name: &str,
    ) -> Result<FsOpId, FsError> {
        if !self.capabilities().rename {
            return Err(FsError::Unsupported("rename is unsupported"));
        }
        validate_child_name(src_name)?;
        validate_child_name(dst_name)?;
        self.require_live_handle(src_dir)?;
        self.require_live_handle(dst_dir)?;
        self.enqueue(NativeFsOp::Rename {
            src_dir,
            src_name: src_name.to_string(),
            dst_dir,
            dst_name: dst_name.to_string(),
        })
    }

    fn open_file_picker(&self, opts: FilePickerOptions) -> Result<FsOpId, FsError> {
        if !self.capabilities().file_picker {
            return Err(FsError::Unsupported("file_picker is unsupported"));
        }
        self.enqueue_picker(NativeFsOp::OpenFilePicker { opts })
    }

    fn save_file_picker(&self, opts: SavePickerOptions) -> Result<FsOpId, FsError> {
        if !self.capabilities().save_picker {
            return Err(FsError::Unsupported("save_picker is unsupported"));
        }
        self.enqueue_picker(NativeFsOp::SaveFilePicker { opts })
    }

    fn poll_completions(&self, max: usize) -> Vec<FsCompletion> {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let n = max.min(g.completed.len());
        g.completed.drain(..n).collect()
    }

    fn pending_count(&self) -> usize {
        let g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        g.in_flight.len() + g.completed.len()
    }
}

/// Returns the process-global [`NativeFsBridge`] used by Android JNI and Web Wasm shells.
pub fn global_native_fs_bridge() -> &'static NativeFsBridge {
    static BRIDGE: OnceLock<NativeFsBridge> = OnceLock::new();
    BRIDGE.get_or_init(NativeFsBridge::default)
}

// ============================================================================
// PlatformFsBackend Selector
// ============================================================================

/// Default platform filesystem backend:
/// - macOS / desktop: [`LocalFsBackend`] (off-render-thread worker + atomic writes + AppKit panels)
/// - Android / Web: [`NativeFsBridge`] (Android SAF / Web OPFS + FileSystemAccess)
pub enum PlatformFsBackend {
    /// Off-render-thread native local filesystem backend.
    #[cfg(not(target_arch = "wasm32"))]
    Local(LocalFsBackend),
    /// Shell-mediated bridge backend (Android SAF / Web OPFS).
    Bridge(NativeFsBridge),
}

impl PlatformFsBackend {
    /// Creates the default platform backend for `app_name`.
    pub fn for_app(app_name: &str) -> Result<Self, FsError> {
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        {
            let _ = app_name;
            Ok(Self::Bridge(global_native_fs_bridge().clone()))
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        {
            Ok(Self::Local(LocalFsBackend::new(LocalAppDirRoots::for_app(
                app_name,
            ))?))
        }
    }
}

impl FsBackend for PlatformFsBackend {
    fn capabilities(&self) -> FsCapabilities {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.capabilities(),
            Self::Bridge(b) => b.capabilities(),
        }
    }

    fn set_wakeup_hook(&self, wakeup: Option<FsWakeupHook>) {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.set_wakeup_hook(wakeup),
            Self::Bridge(b) => b.set_wakeup_hook(wakeup),
        }
    }

    fn open_app_dir(&self, kind: AppDirKind) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.open_app_dir(kind),
            Self::Bridge(b) => b.open_app_dir(kind),
        }
    }

    fn open_path(&self, path: &str) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.open_path(path),
            Self::Bridge(b) => b.open_path(path),
        }
    }

    fn open_child(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.open_child(dir, name),
            Self::Bridge(b) => b.open_child(dir, name),
        }
    }

    fn release_handle(&self, handle: FsHandle) -> Result<(), FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.release_handle(handle),
            Self::Bridge(b) => b.release_handle(handle),
        }
    }

    fn metadata(&self, handle: FsHandle) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.metadata(handle),
            Self::Bridge(b) => b.metadata(handle),
        }
    }

    fn exists(&self, dir: FsHandle, name: &str) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.exists(dir, name),
            Self::Bridge(b) => b.exists(dir, name),
        }
    }

    fn read_bytes(&self, handle: FsHandle, max_bytes: u64) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.read_bytes(handle, max_bytes),
            Self::Bridge(b) => b.read_bytes(handle, max_bytes),
        }
    }

    fn read_range(&self, handle: FsHandle, offset: u64, len: u64) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.read_range(handle, offset, len),
            Self::Bridge(b) => b.read_range(handle, offset, len),
        }
    }

    fn write_bytes(&self, handle: FsHandle, data: Vec<u8>, atomic: bool) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.write_bytes(handle, data, atomic),
            Self::Bridge(b) => b.write_bytes(handle, data, atomic),
        }
    }

    fn append_bytes(&self, handle: FsHandle, data: Vec<u8>) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.append_bytes(handle, data),
            Self::Bridge(b) => b.append_bytes(handle, data),
        }
    }

    fn read_dir(
        &self,
        dir: FsHandle,
        cursor: Option<String>,
        limit: usize,
    ) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.read_dir(dir, cursor, limit),
            Self::Bridge(b) => b.read_dir(dir, cursor, limit),
        }
    }

    fn create_dir_all(&self, dir: FsHandle, rel_path: &str) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.create_dir_all(dir, rel_path),
            Self::Bridge(b) => b.create_dir_all(dir, rel_path),
        }
    }

    fn remove(&self, dir: FsHandle, name: &str, recursive: bool) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.remove(dir, name, recursive),
            Self::Bridge(b) => b.remove(dir, name, recursive),
        }
    }

    fn rename(
        &self,
        src_dir: FsHandle,
        src_name: &str,
        dst_dir: FsHandle,
        dst_name: &str,
    ) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.rename(src_dir, src_name, dst_dir, dst_name),
            Self::Bridge(b) => b.rename(src_dir, src_name, dst_dir, dst_name),
        }
    }

    fn open_file_picker(&self, opts: FilePickerOptions) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.open_file_picker(opts),
            Self::Bridge(b) => b.open_file_picker(opts),
        }
    }

    fn save_file_picker(&self, opts: SavePickerOptions) -> Result<FsOpId, FsError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.save_file_picker(opts),
            Self::Bridge(b) => b.save_file_picker(opts),
        }
    }

    fn poll_completions(&self, max: usize) -> Vec<FsCompletion> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.poll_completions(max),
            Self::Bridge(b) => b.poll_completions(max),
        }
    }

    fn pending_count(&self) -> usize {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Local(b) => b.pending_count(),
            Self::Bridge(b) => b.pending_count(),
        }
    }
}

// ============================================================================
// Shared Behavioral Contract Suite
// ============================================================================

/// Shared behavioral contract verification suite that all `lim-fs` backends must satisfy.
pub mod contract_tests {
    use super::*;

    fn await_one(backend: &dyn FsBackend, expected: FsOpId) -> Result<FsOutput, FsError> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            for comp in backend.poll_completions(16) {
                if comp.id == expected {
                    return comp.result;
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for fs op {:?}",
                expected
            );
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
    }

    /// Verifies handle lifecycle, traversal rejection, atomic write, bounded read, checked
    /// `read_range` overflow, paginated `read_dir`, `rename` returning a new handle, and cleanup.
    pub fn run_all_fs_contracts(backend: &dyn FsBackend) {
        let id = backend.open_app_dir(AppDirKind::Cache).expect("open cache");
        let FsOutput::Handle(cache_dir) = await_one(backend, id).expect("cache dir") else {
            panic!("expected Handle");
        };

        // Path traversal must be rejected upfront.
        assert!(matches!(
            backend.open_child(cache_dir.handle, "../escape"),
            Err(FsError::InvalidPath(_))
        ));
        assert!(matches!(
            backend.create_dir_all(cache_dir.handle, "a/../../b"),
            Err(FsError::InvalidPath(_))
        ));
        assert!(matches!(
            backend.read_range(cache_dir.handle, u64::MAX - 2, 10),
            Err(FsError::InvalidRange(_))
        ));

        // Nested directory creation + file atomic write + append + bounded read + read_range.
        let id = backend
            .create_dir_all(cache_dir.handle, "media/segments")
            .expect("create_dir_all");
        let FsOutput::Handle(seg_dir) = await_one(backend, id).expect("seg_dir") else {
            panic!("expected Handle");
        };

        let id = backend
            .open_child(seg_dir.handle, "clip.bin")
            .expect("open_child");
        let FsOutput::Handle(clip) = await_one(backend, id).expect("clip") else {
            panic!("expected Handle");
        };

        let id = backend
            .write_bytes(clip.handle, b"0123456789".to_vec(), true)
            .expect("atomic write");
        assert_eq!(await_one(backend, id).expect("write ok"), FsOutput::Unit);

        let id = backend
            .append_bytes(clip.handle, b"ABCDEF".to_vec())
            .expect("append");
        assert_eq!(await_one(backend, id).expect("append ok"), FsOutput::Unit);

        // Bounded read refuses oversized file.
        let id = backend.read_bytes(clip.handle, 8).expect("read_bytes");
        assert!(matches!(
            await_one(backend, id),
            Err(FsError::TooLarge { max_bytes: 8, .. })
        ));

        let id = backend.read_bytes(clip.handle, 1024).expect("read_bytes");
        let FsOutput::Bytes(full) = await_one(backend, id).expect("full") else {
            panic!("expected Bytes");
        };
        assert_eq!(&*full, b"0123456789ABCDEF");

        let id = backend
            .read_range(clip.handle, 6, 6)
            .expect("read_range mid");
        let FsOutput::ReadRange {
            data,
            eof,
            total_size,
        } = await_one(backend, id).expect("range")
        else {
            panic!("expected ReadRange");
        };
        assert_eq!(&*data, b"6789AB");
        assert!(!eof);
        assert_eq!(total_size, Some(16));

        // Exists returns true/false accurately.
        let id = backend.exists(seg_dir.handle, "clip.bin").expect("exists");
        assert_eq!(await_one(backend, id).expect("exists"), FsOutput::Bool(true));
        let id = backend.exists(seg_dir.handle, "missing.bin").expect("exists");
        assert_eq!(
            await_one(backend, id).expect("exists missing"),
            FsOutput::Bool(false)
        );

        // Paginated read_dir returns deterministic sorted order.
        for name in ["a.txt", "b.txt", "c.txt"] {
            let cid = backend.open_child(seg_dir.handle, name).unwrap();
            let FsOutput::Handle(h) = await_one(backend, cid).unwrap() else {
                panic!();
            };
            let wid = backend.write_bytes(h.handle, vec![1], false).unwrap();
            await_one(backend, wid).unwrap();
            backend.release_handle(h.handle).unwrap();
        }
        let mut names = Vec::new();
        let mut cursor = None;
        loop {
            let rid = backend.read_dir(seg_dir.handle, cursor.clone(), 2).unwrap();
            let FsOutput::DirPage {
                entries,
                next_cursor,
            } = await_one(backend, rid).unwrap()
            else {
                panic!();
            };
            names.extend(entries.into_iter().map(|e| e.name));
            cursor = next_cursor;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(names, vec!["a.txt", "b.txt", "c.txt", "clip.bin"]);

        // Rename returns a new valid handle.
        let id = backend
            .rename(seg_dir.handle, "clip.bin", seg_dir.handle, "renamed.bin")
            .expect("rename");
        let FsOutput::Handle(renamed) = await_one(backend, id).expect("renamed") else {
            panic!("expected Handle");
        };
        assert_ne!(renamed.handle, clip.handle);
        let id = backend.read_bytes(renamed.handle, 64).expect("read renamed");
        let FsOutput::Bytes(bytes) = await_one(backend, id).unwrap() else {
            panic!();
        };
        assert_eq!(&*bytes, b"0123456789ABCDEF");

        // Double release must fail explicitly.
        backend.release_handle(clip.handle).expect("release clip");
        assert!(matches!(
            backend.release_handle(clip.handle),
            Err(FsError::InvalidHandle(_))
        ));

        // Cleanup recursive remove.
        backend.release_handle(renamed.handle).unwrap();
        backend.release_handle(seg_dir.handle).unwrap();
        let id = backend
            .remove(cache_dir.handle, "media", true)
            .expect("recursive remove");
        assert_eq!(await_one(backend, id).unwrap(), FsOutput::Unit);
        backend.release_handle(cache_dir.handle).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    #[test]
    fn memory_fs_passes_shared_contracts_and_adversarial_security_checks() {
        let backend = MemoryFsBackend::new();
        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_c = Arc::clone(&wakes);
        backend.set_wakeup_hook(Some(Arc::new(move || {
            wakes_c.fetch_add(1, Ordering::Relaxed);
        })));

        contract_tests::run_all_fs_contracts(&backend);
        assert!(wakes.load(Ordering::Relaxed) > 0);

        // Exists MUST NOT turn PermissionDenied into false.
        let _id = backend.open_app_dir(AppDirKind::Data).unwrap();
        let FsOutput::Handle(dir) = backend.poll_completions(4).pop().unwrap().result.unwrap()
        else {
            panic!();
        };
        backend.deny_child(dir.handle, "secret").unwrap();
        let _ = backend.exists(dir.handle, "secret").unwrap();
        let comp = backend.poll_completions(4).pop().unwrap();
        assert!(matches!(comp.result, Err(FsError::PermissionDenied(_))));

        // Revoked handle fails explicitly with PermissionRevoked.
        backend.revoke_handle(dir.handle);
        let _ = backend.metadata(dir.handle).unwrap();
        let comp = backend.poll_completions(4).pop().unwrap();
        assert!(matches!(comp.result, Err(FsError::PermissionRevoked(_))));

        // Unknown-size SAF file reports size: None honestly.
        let _ = backend.open_app_dir(AppDirKind::Temp).unwrap();
        let FsOutput::Handle(tmp) = backend.poll_completions(4).pop().unwrap().result.unwrap()
        else {
            panic!();
        };
        let _ = backend.open_child(tmp.handle, "stream.mp4").unwrap();
        let FsOutput::Handle(f) = backend.poll_completions(4).pop().unwrap().result.unwrap()
        else {
            panic!();
        };
        let _ = backend.write_bytes(f.handle, b"hello".to_vec(), false).unwrap();
        let _ = backend.poll_completions(4);
        backend.set_unknown_size(f.handle, true).unwrap();
        let _ = backend.metadata(f.handle).unwrap();
        let FsOutput::Metadata(meta) = backend.poll_completions(4).pop().unwrap().result.unwrap()
        else {
            panic!();
        };
        assert_eq!(meta.size, None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn local_fs_passes_shared_contracts_off_render_thread() {
        let base = std::env::temp_dir().join(format!(
            "lim-fs-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let backend = LocalFsBackend::new(LocalAppDirRoots::under(&base)).expect("local fs");
        contract_tests::run_all_fs_contracts(&backend);
        drop(backend);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn native_fs_bridge_supports_transient_activation_and_session_fencing() {
        let bridge = NativeFsBridge::new(FsCapabilities {
            open_path: false,
            append: false,
            atomic_replace: false,
            seekable_read: true,
            recursive_delete: true,
            rename: true,
            file_picker: true,
            save_picker: true,
            picker_requires_user_activation: true,
        });
        // Web rejects open_path upfront.
        assert!(matches!(
            bridge.open_path("/etc/passwd"),
            Err(FsError::Unsupported(_))
        ));

        // Activation picker hook runs synchronously inside open_file_picker.
        let invoked = Arc::new(AtomicUsize::new(0));
        let invoked_c = Arc::clone(&invoked);
        bridge.set_activation_picker_hook(Some(Arc::new(move |req| {
            invoked_c.fetch_add(1, Ordering::Relaxed);
            assert!(matches!(req.op, NativeFsOp::OpenFilePicker { .. }));
            Ok(())
        })));
        let op_id = bridge.open_file_picker(FilePickerOptions::default()).unwrap();
        assert_eq!(invoked.load(Ordering::Relaxed), 1);

        // Resetting session invalidates stale completions.
        let new_gen = bridge.reset_session();
        assert_eq!(new_gen, 2);
        assert!(!bridge.complete_op(
            1,
            op_id,
            Ok(FsOutput::Picked {
                cancelled: true,
                handles: Vec::new(),
            })
        ));
        assert!(bridge.poll_completions(8).is_empty());
    }
}
