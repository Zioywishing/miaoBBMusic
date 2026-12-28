//! Asynchronous cross-platform binary key-value storage primitive for LIM.
//!
//! Strictly adheres to LIM's minimal-plugin discipline (`#![forbid(unsafe_code)]`, zero SQLite/ORM,
//! zero secret/keychain coupling, zero render-thread blocking):
//! - **100% asynchronous request -> completion model** across macOS, Android, and Web so browser
//!   IndexedDB (`IDBTransaction.oncomplete`), Android private storage, and desktop atomic disk
//!   writes share one honest, non-blocking contract.
//! - **Exact binary semantics**: strictly distinguishes missing keys (`None`) from empty byte
//!   values (`Some(vec![])`), and deterministically hex-encodes namespace/key filenames on disk
//!   so path traversal (`..`), separators, NULs, case-folding, and Unicode normalization collisions
//!   are impossible.
//! - Includes [`MemoryStorageBackend`], [`FileStorageBackend`] (native worker thread with atomic
//!   temp-file + `sync_all` + rename replacement), [`NativeStorageBridge`] (Android/Web shell
//!   bridge), [`PlatformStorageBackend`], and shared [`contract_tests`].

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::thread::{self, JoinHandle};

/// Monotonic identifier for an asynchronous storage operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StorageOpId(pub u64);

/// Explicit errors returned by `lim-storage` validation, transport, or persistence backends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    /// Namespace is empty, too long, or contains forbidden characters (e.g. NUL).
    InvalidNamespace(&'static str),
    /// Key is empty, too long, or contains forbidden characters (e.g. NUL).
    InvalidKey(&'static str),
    /// Value exceeded backend size limit or storage quota.
    QuotaExceeded(String),
    /// Underlying filesystem, database, or transaction failure.
    Io(String),
    /// IndexedDB or native transaction aborted before commit durability was confirmed.
    TransactionAborted(String),
    /// Required platform storage bridge is unavailable or not yet initialized.
    BridgeUnavailable(&'static str),
    /// Operation unsupported on this platform configuration.
    Unsupported(&'static str),
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNamespace(msg) => write!(f, "invalid storage namespace: {msg}"),
            Self::InvalidKey(msg) => write!(f, "invalid storage key: {msg}"),
            Self::QuotaExceeded(msg) => write!(f, "storage quota exceeded: {msg}"),
            Self::Io(msg) => write!(f, "storage I/O error: {msg}"),
            Self::TransactionAborted(msg) => write!(f, "storage transaction aborted: {msg}"),
            Self::BridgeUnavailable(msg) => write!(f, "storage bridge unavailable: {msg}"),
            Self::Unsupported(msg) => write!(f, "storage unsupported: {msg}"),
        }
    }
}

impl std::error::Error for StorageError {}

/// Successful result payload of an asynchronous storage operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageOutput {
    /// Result of `get_kv`: `None` if absent, `Some(bytes)` if present (including empty `Some([])`).
    Bytes(Option<Vec<u8>>),
    /// Result of `set_kv` or `clear_kv`.
    Unit,
    /// Result of `remove_kv`: `true` if the key existed and was removed.
    Bool(bool),
    /// Result of `list_kv_keys`: sorted UTF-8 key names in the namespace.
    Keys(Vec<String>),
}

/// Completed asynchronous storage operation delivered via [`StorageBackend::poll_completions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageCompletion {
    /// Operation ID originally returned when the operation was submitted.
    pub id: StorageOpId,
    /// Outcome or explicit error.
    pub result: Result<StorageOutput, StorageError>,
}

/// Cross-thread host wakeup hook invoked whenever a storage completion becomes ready.
pub type StorageWakeupHook = Arc<dyn Fn() + Send + Sync>;

/// Validates a storage namespace identifier.
pub fn validate_namespace(namespace: &str) -> Result<(), StorageError> {
    if namespace.is_empty() {
        return Err(StorageError::InvalidNamespace("namespace must not be empty"));
    }
    if namespace.len() > 256 {
        return Err(StorageError::InvalidNamespace("namespace exceeds 256 bytes"));
    }
    if namespace.as_bytes().contains(&0) {
        return Err(StorageError::InvalidNamespace(
            "namespace must not contain NUL bytes",
        ));
    }
    Ok(())
}

/// Validates a storage key identifier.
pub fn validate_key(key: &str) -> Result<(), StorageError> {
    if key.is_empty() {
        return Err(StorageError::InvalidKey("key must not be empty"));
    }
    if key.len() > 1024 {
        return Err(StorageError::InvalidKey("key exceeds 1024 bytes"));
    }
    if key.as_bytes().contains(&0) {
        return Err(StorageError::InvalidKey("key must not contain NUL bytes"));
    }
    Ok(())
}

/// Deterministically hex-encodes an arbitrary UTF-8 string into an ASCII lowercase filename token.
///
/// Guarantees zero path traversal (`..`, `/`, `\`), zero OS reserved-name issues, and strict
/// case-sensitive / Unicode-exact distinctness even on case-insensitive APFS filesystems.
#[must_use]
pub fn encode_safe_token(raw: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(raw.len() * 2);
    for &b in raw.as_bytes() {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Decodes a hex token produced by [`encode_safe_token`] back to UTF-8.
#[must_use]
pub fn decode_safe_token(encoded: &str) -> Option<String> {
    let bytes = encoded.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut raw = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = from_hex(pair[0])?;
        let lo = from_hex(pair[1])?;
        raw.push((hi << 4) | lo);
    }
    String::from_utf8(raw).ok()
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Minimal asynchronous binary key-value storage backend trait.
pub trait StorageBackend {
    /// Installs or clears the host wakeup hook invoked whenever a completion becomes ready.
    fn set_wakeup_hook(&self, wakeup: Option<StorageWakeupHook>);

    /// Queues an asynchronous read for `(namespace, key)`.
    fn get_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError>;

    /// Queues an asynchronous write replacing `(namespace, key)` with `value`.
    fn set_kv(
        &self,
        namespace: &str,
        key: &str,
        value: Vec<u8>,
    ) -> Result<StorageOpId, StorageError>;

    /// Queues an asynchronous deletion of `(namespace, key)`.
    fn remove_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError>;

    /// Queues an asynchronous key listing for `namespace`.
    fn list_kv_keys(&self, namespace: &str) -> Result<StorageOpId, StorageError>;

    /// Queues an asynchronous clear of all keys in `namespace`.
    fn clear_kv(&self, namespace: &str) -> Result<StorageOpId, StorageError>;

    /// Drains up to `max` completed operations without blocking.
    fn poll_completions(&self, max: usize) -> Vec<StorageCompletion>;

    /// Returns the number of currently pending or unpolled storage operations.
    fn pending_count(&self) -> usize;
}

// ============================================================================
// Deterministic In-Memory Backend (Tests & Contract Verification)
// ============================================================================

struct MemoryState {
    namespaces: HashMap<String, BTreeMap<String, Vec<u8>>>,
    completed: VecDeque<StorageCompletion>,
    wakeup: Option<StorageWakeupHook>,
}

/// Deterministic in-memory [`StorageBackend`] completing operations immediately into the async
/// completion queue (zero disk I/O, ideal for unit and contract tests).
#[derive(Clone)]
pub struct MemoryStorageBackend {
    next_id: Arc<AtomicU64>,
    state: Arc<Mutex<MemoryState>>,
}

impl Default for MemoryStorageBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryStorageBackend {
    /// Creates an empty [`MemoryStorageBackend`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_id: Arc::new(AtomicU64::new(1)),
            state: Arc::new(Mutex::new(MemoryState {
                namespaces: HashMap::new(),
                completed: VecDeque::new(),
                wakeup: None,
            })),
        }
    }

    fn finish(&self, id: StorageOpId, result: Result<StorageOutput, StorageError>) {
        let hook = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.completed.push_back(StorageCompletion { id, result });
            guard.wakeup.clone()
        };
        if let Some(h) = hook {
            h();
        }
    }
}

impl StorageBackend for MemoryStorageBackend {
    fn set_wakeup_hook(&self, wakeup: Option<StorageWakeupHook>) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).wakeup = wakeup;
    }

    fn get_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let val = {
            let guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard
                .namespaces
                .get(namespace)
                .and_then(|ns| ns.get(key))
                .cloned()
        };
        self.finish(id, Ok(StorageOutput::Bytes(val)));
        Ok(id)
    }

    fn set_kv(
        &self,
        namespace: &str,
        key: &str,
        value: Vec<u8>,
    ) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard
                .namespaces
                .entry(namespace.to_string())
                .or_default()
                .insert(key.to_string(), value);
        }
        self.finish(id, Ok(StorageOutput::Unit));
        Ok(id)
    }

    fn remove_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let existed = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard
                .namespaces
                .get_mut(namespace)
                .and_then(|ns| ns.remove(key))
                .is_some()
        };
        self.finish(id, Ok(StorageOutput::Bool(existed)));
        Ok(id)
    }

    fn list_kv_keys(&self, namespace: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let keys = {
            let guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard
                .namespaces
                .get(namespace)
                .map(|ns| ns.keys().cloned().collect())
                .unwrap_or_default()
        };
        self.finish(id, Ok(StorageOutput::Keys(keys)));
        Ok(id)
    }

    fn clear_kv(&self, namespace: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.namespaces.remove(namespace);
        }
        self.finish(id, Ok(StorageOutput::Unit));
        Ok(id)
    }

    fn poll_completions(&self, max: usize) -> Vec<StorageCompletion> {
        let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let n = guard.completed.len().min(max.max(1));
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
// Native Off-Thread Atomic File Storage Backend (macOS / Desktop)
// ============================================================================

#[cfg(not(target_arch = "wasm32"))]
enum FileWork {
    Get {
        id: StorageOpId,
        namespace: String,
        key: String,
    },
    Set {
        id: StorageOpId,
        namespace: String,
        key: String,
        value: Vec<u8>,
    },
    Remove {
        id: StorageOpId,
        namespace: String,
        key: String,
    },
    List {
        id: StorageOpId,
        namespace: String,
    },
    Clear {
        id: StorageOpId,
        namespace: String,
    },
}

#[cfg(not(target_arch = "wasm32"))]
struct FileStorageShared {
    in_flight: usize,
    completed: VecDeque<StorageCompletion>,
    wakeup: Option<StorageWakeupHook>,
}

/// Off-render-thread atomic file-backed [`StorageBackend`] (macOS / desktop).
///
/// Operations execute in FIFO order on a single dedicated worker thread so callers never block
/// the 120Hz UI thread and same-namespace read-after-write ordering is strictly preserved.
/// Writes use exclusive temp-file creation in the destination directory + `sync_all` + atomic
/// `rename`.
#[cfg(not(target_arch = "wasm32"))]
pub struct FileStorageBackend {
    root: PathBuf,
    next_id: AtomicU64,
    tx: Mutex<Option<mpsc::Sender<FileWork>>>,
    shared: Arc<Mutex<FileStorageShared>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileStorageBackend {
    /// Creates a [`FileStorageBackend`] rooted at `root`.
    pub fn new(root: PathBuf) -> Result<Self, StorageError> {
        fs::create_dir_all(&root).map_err(|e| StorageError::Io(e.to_string()))?;
        let (tx, rx) = mpsc::channel::<FileWork>();
        let shared = Arc::new(Mutex::new(FileStorageShared {
            in_flight: 0,
            completed: VecDeque::new(),
            wakeup: None,
        }));
        let worker_shared = Arc::clone(&shared);
        let worker_root = root.clone();
        let worker = thread::Builder::new()
            .name("lim-storage-io".into())
            .spawn(move || {
                let mut temp_seq: u64 = 1;
                while let Ok(work) = rx.recv() {
                    let (id, result) = execute_file_work(&worker_root, work, &mut temp_seq);
                    let hook = {
                        let mut guard = worker_shared.lock().unwrap_or_else(|p| p.into_inner());
                        guard.in_flight = guard.in_flight.saturating_sub(1);
                        guard.completed.push_back(StorageCompletion { id, result });
                        guard.wakeup.clone()
                    };
                    if let Some(h) = hook {
                        h();
                    }
                }
            })
            .map_err(|e| StorageError::Io(format!("failed to spawn storage worker: {e}")))?;

        Ok(Self {
            root,
            next_id: AtomicU64::new(1),
            tx: Mutex::new(Some(tx)),
            shared,
            worker: Mutex::new(Some(worker)),
        })
    }

    /// Root directory where hex-encoded namespace subdirectories reside.
    #[must_use]
    pub fn root(&self) -> &PathBuf {
        &self.root
    }

    fn enqueue(&self, work: FileWork) -> Result<(), StorageError> {
        {
            let mut guard = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            guard.in_flight = guard.in_flight.saturating_add(1);
        }
        let tx_guard = self.tx.lock().unwrap_or_else(|p| p.into_inner());
        let Some(tx) = tx_guard.as_ref() else {
            let mut guard = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            guard.in_flight = guard.in_flight.saturating_sub(1);
            return Err(StorageError::Io("storage worker has shut down".into()));
        };
        if tx.send(work).is_err() {
            let mut guard = self.shared.lock().unwrap_or_else(|p| p.into_inner());
            guard.in_flight = guard.in_flight.saturating_sub(1);
            return Err(StorageError::Io("storage worker channel closed".into()));
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for FileStorageBackend {
    fn drop(&mut self) {
        self.tx.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(worker) = self.worker.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = worker.join();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn execute_file_work(
    root: &std::path::Path,
    work: FileWork,
    temp_seq: &mut u64,
) -> (StorageOpId, Result<StorageOutput, StorageError>) {
    match work {
        FileWork::Get { id, namespace, key } => {
            let path = root
                .join(encode_safe_token(&namespace))
                .join(format!("{}.kv", encode_safe_token(&key)));
            let res = match fs::read(&path) {
                Ok(bytes) => Ok(StorageOutput::Bytes(Some(bytes))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(StorageOutput::Bytes(None)),
                Err(e) => Err(StorageError::Io(e.to_string())),
            };
            (id, res)
        }
        FileWork::Set {
            id,
            namespace,
            key,
            value,
        } => {
            let ns_dir = root.join(encode_safe_token(&namespace));
            let res = (|| {
                fs::create_dir_all(&ns_dir).map_err(|e| StorageError::Io(e.to_string()))?;
                let key_tok = encode_safe_token(&key);
                let final_path = ns_dir.join(format!("{key_tok}.kv"));
                let seq = *temp_seq;
                *temp_seq = temp_seq.wrapping_add(1);
                let tmp_path = ns_dir.join(format!(".tmp-{key_tok}-{seq}"));
                let write_res = (|| -> std::io::Result<()> {
                    let mut file = fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&tmp_path)?;
                    file.write_all(&value)?;
                    file.sync_all()?;
                    drop(file);
                    fs::rename(&tmp_path, &final_path)?;
                    Ok(())
                })();
                if let Err(e) = write_res {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(StorageError::Io(e.to_string()));
                }
                Ok(StorageOutput::Unit)
            })();
            (id, res)
        }
        FileWork::Remove { id, namespace, key } => {
            let path = root
                .join(encode_safe_token(&namespace))
                .join(format!("{}.kv", encode_safe_token(&key)));
            let res = match fs::remove_file(&path) {
                Ok(()) => Ok(StorageOutput::Bool(true)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(StorageOutput::Bool(false)),
                Err(e) => Err(StorageError::Io(e.to_string())),
            };
            (id, res)
        }
        FileWork::List { id, namespace } => {
            let ns_dir = root.join(encode_safe_token(&namespace));
            let res = match fs::read_dir(&ns_dir) {
                Ok(entries) => {
                    let mut keys = Vec::new();
                    for entry in entries.flatten() {
                        let name = entry.file_name();
                        let Some(name_str) = name.to_str() else {
                            continue;
                        };
                        if let Some(stem) = name_str.strip_suffix(".kv")
                            && let Some(decoded) = decode_safe_token(stem)
                        {
                            keys.push(decoded);
                        }
                    }
                    keys.sort();
                    Ok(StorageOutput::Keys(keys))
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    Ok(StorageOutput::Keys(Vec::new()))
                }
                Err(e) => Err(StorageError::Io(e.to_string())),
            };
            (id, res)
        }
        FileWork::Clear { id, namespace } => {
            let ns_dir = root.join(encode_safe_token(&namespace));
            let res = match fs::remove_dir_all(&ns_dir) {
                Ok(()) => Ok(StorageOutput::Unit),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(StorageOutput::Unit),
                Err(e) => Err(StorageError::Io(e.to_string())),
            };
            (id, res)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl StorageBackend for FileStorageBackend {
    fn set_wakeup_hook(&self, wakeup: Option<StorageWakeupHook>) {
        self.shared
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .wakeup = wakeup;
    }

    fn get_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        self.enqueue(FileWork::Get {
            id,
            namespace: namespace.to_string(),
            key: key.to_string(),
        })?;
        Ok(id)
    }

    fn set_kv(
        &self,
        namespace: &str,
        key: &str,
        value: Vec<u8>,
    ) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        self.enqueue(FileWork::Set {
            id,
            namespace: namespace.to_string(),
            key: key.to_string(),
            value,
        })?;
        Ok(id)
    }

    fn remove_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        self.enqueue(FileWork::Remove {
            id,
            namespace: namespace.to_string(),
            key: key.to_string(),
        })?;
        Ok(id)
    }

    fn list_kv_keys(&self, namespace: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        self.enqueue(FileWork::List {
            id,
            namespace: namespace.to_string(),
        })?;
        Ok(id)
    }

    fn clear_kv(&self, namespace: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        self.enqueue(FileWork::Clear {
            id,
            namespace: namespace.to_string(),
        })?;
        Ok(id)
    }

    fn poll_completions(&self, max: usize) -> Vec<StorageCompletion> {
        let mut guard = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        let n = guard.completed.len().min(max.max(1));
        guard.completed.drain(..n).collect()
    }

    fn pending_count(&self) -> usize {
        let guard = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        guard.in_flight.saturating_add(guard.completed.len())
    }
}

// ============================================================================
// Platform Shell Bridge (Android private storage & Web IndexedDB)
// ============================================================================

/// Kind of bridged native storage operation drained by an Android or Web shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeStorageRequestKind {
    /// Read raw bytes for `(namespace, key)`.
    Get {
        /// Namespace name.
        namespace: String,
        /// Key name.
        key: String,
    },
    /// Write raw bytes for `(namespace, key)`.
    Set {
        /// Namespace name.
        namespace: String,
        /// Key name.
        key: String,
        /// Raw binary value.
        value: Vec<u8>,
    },
    /// Remove `(namespace, key)`.
    Remove {
        /// Namespace name.
        namespace: String,
        /// Key name.
        key: String,
    },
    /// List keys in `namespace`.
    ListKeys {
        /// Namespace name.
        namespace: String,
    },
    /// Clear all keys in `namespace`.
    Clear {
        /// Namespace name.
        namespace: String,
    },
}

/// Queued operation drained by the Android or Web shell via [`NativeStorageBridge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingStorageOp {
    /// Monotonic operation identifier.
    pub id: StorageOpId,
    /// Operation details.
    pub kind: NativeStorageRequestKind,
}

struct BridgeInner {
    ready: bool,
    pending: VecDeque<PendingStorageOp>,
    in_flight: usize,
    completed: VecDeque<StorageCompletion>,
    wakeup: Option<StorageWakeupHook>,
}

/// Asynchronous shell bridge for Android private storage and Web IndexedDB.
#[derive(Clone)]
pub struct NativeStorageBridge {
    next_id: Arc<AtomicU64>,
    inner: Arc<Mutex<BridgeInner>>,
}

impl Default for NativeStorageBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeStorageBridge {
    /// Creates a new [`NativeStorageBridge`] (initially not ready until the platform shell calls
    /// [`Self::set_ready`]).
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_id: Arc::new(AtomicU64::new(1)),
            inner: Arc::new(Mutex::new(BridgeInner {
                ready: false,
                pending: VecDeque::new(),
                in_flight: 0,
                completed: VecDeque::new(),
                wakeup: None,
            })),
        }
    }

    /// Marks the platform shell storage handler installed and ready to accept operations.
    pub fn set_ready(&self, ready: bool) {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).ready = ready;
    }

    /// Returns `true` if the platform shell has registered as ready.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).ready
    }

    /// Drains queued operations for the Android/Web shell to execute asynchronously.
    #[must_use]
    pub fn take_pending_ops(&self) -> Vec<PendingStorageOp> {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .pending
            .drain(..)
            .collect()
    }

    /// Delivers the result of operation `id` from the Android/Web shell (e.g. inside IndexedDB
    /// `IDBTransaction.oncomplete` or Android I/O executor completion) and wakes the host.
    pub fn complete(&self, id: StorageOpId, result: Result<StorageOutput, StorageError>) {
        let hook = {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            guard.in_flight = guard.in_flight.saturating_sub(1);
            guard.completed.push_back(StorageCompletion { id, result });
            guard.wakeup.clone()
        };
        if let Some(h) = hook {
            h();
        }
    }

    fn submit(&self, kind: NativeStorageRequestKind) -> Result<StorageOpId, StorageError> {
        let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if !guard.ready {
            return Err(StorageError::BridgeUnavailable(
                "NativeStorageBridge has not been initialized by the platform shell",
            ));
        }
        let id = StorageOpId(self.next_id.fetch_add(1, Ordering::Relaxed));
        guard.in_flight = guard.in_flight.saturating_add(1);
        guard.pending.push_back(PendingStorageOp { id, kind });
        Ok(id)
    }
}

impl StorageBackend for NativeStorageBridge {
    fn set_wakeup_hook(&self, wakeup: Option<StorageWakeupHook>) {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).wakeup = wakeup;
    }

    fn get_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        self.submit(NativeStorageRequestKind::Get {
            namespace: namespace.to_string(),
            key: key.to_string(),
        })
    }

    fn set_kv(
        &self,
        namespace: &str,
        key: &str,
        value: Vec<u8>,
    ) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        self.submit(NativeStorageRequestKind::Set {
            namespace: namespace.to_string(),
            key: key.to_string(),
            value,
        })
    }

    fn remove_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        validate_key(key)?;
        self.submit(NativeStorageRequestKind::Remove {
            namespace: namespace.to_string(),
            key: key.to_string(),
        })
    }

    fn list_kv_keys(&self, namespace: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        self.submit(NativeStorageRequestKind::ListKeys {
            namespace: namespace.to_string(),
        })
    }

    fn clear_kv(&self, namespace: &str) -> Result<StorageOpId, StorageError> {
        validate_namespace(namespace)?;
        self.submit(NativeStorageRequestKind::Clear {
            namespace: namespace.to_string(),
        })
    }

    fn poll_completions(&self, max: usize) -> Vec<StorageCompletion> {
        let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let n = guard.completed.len().min(max.max(1));
        guard.completed.drain(..n).collect()
    }

    fn pending_count(&self) -> usize {
        let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.in_flight.saturating_add(guard.completed.len())
    }
}

/// Returns the process-wide default [`NativeStorageBridge`] used by Android and Web shells.
#[must_use]
pub fn native_storage_bridge() -> &'static NativeStorageBridge {
    static BRIDGE: OnceLock<NativeStorageBridge> = OnceLock::new();
    BRIDGE.get_or_init(NativeStorageBridge::new)
}

/// Resolves the default application-scoped storage directory on desktop OSes.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn default_desktop_storage_dir(app_id: &str) -> PathBuf {
    let safe_id = encode_safe_token(if app_id.is_empty() { "lim-app" } else { app_id });
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join(safe_id)
            .join("kv");
    }
    std::env::temp_dir().join("lim-storage").join(safe_id)
}

/// Platform-native [`StorageBackend`]:
/// - **macOS / Desktop**: [`FileStorageBackend`] under application support storage directory.
/// - **Android / Web**: [`native_storage_bridge()`].
pub struct PlatformStorageBackend {
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    inner: FileStorageBackend,
}

impl PlatformStorageBackend {
    /// Creates a platform-native storage backend scoped to `app_id`.
    pub fn new(app_id: &str) -> Result<Self, StorageError> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        {
            let dir = default_desktop_storage_dir(app_id);
            Ok(Self {
                inner: FileStorageBackend::new(dir)?,
            })
        }
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        {
            let _ = app_id;
            Ok(Self {})
        }
    }
}

impl StorageBackend for PlatformStorageBackend {
    fn set_wakeup_hook(&self, wakeup: Option<StorageWakeupHook>) {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        self.inner.set_wakeup_hook(wakeup);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        native_storage_bridge().set_wakeup_hook(wakeup);
    }

    fn get_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        return self.inner.get_kv(namespace, key);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        native_storage_bridge().get_kv(namespace, key)
    }

    fn set_kv(
        &self,
        namespace: &str,
        key: &str,
        value: Vec<u8>,
    ) -> Result<StorageOpId, StorageError> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        return self.inner.set_kv(namespace, key, value);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        native_storage_bridge().set_kv(namespace, key, value)
    }

    fn remove_kv(&self, namespace: &str, key: &str) -> Result<StorageOpId, StorageError> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        return self.inner.remove_kv(namespace, key);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        native_storage_bridge().remove_kv(namespace, key)
    }

    fn list_kv_keys(&self, namespace: &str) -> Result<StorageOpId, StorageError> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        return self.inner.list_kv_keys(namespace);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        native_storage_bridge().list_kv_keys(namespace)
    }

    fn clear_kv(&self, namespace: &str) -> Result<StorageOpId, StorageError> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        return self.inner.clear_kv(namespace);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        native_storage_bridge().clear_kv(namespace)
    }

    fn poll_completions(&self, max: usize) -> Vec<StorageCompletion> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        return self.inner.poll_completions(max);
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        native_storage_bridge().poll_completions(max)
    }

    fn pending_count(&self) -> usize {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        return self.inner.pending_count();
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        native_storage_bridge().pending_count()
    }
}

/// Shared behavioral contract tests applicable to any [`StorageBackend`].
pub mod contract_tests {
    use std::time::{Duration, Instant};

    use super::*;

    struct OpCollector {
        received: HashMap<StorageOpId, Result<StorageOutput, StorageError>>,
    }

    impl OpCollector {
        fn new() -> Self {
            Self {
                received: HashMap::new(),
            }
        }

        fn await_op(
            &mut self,
            backend: &dyn StorageBackend,
            id: StorageOpId,
        ) -> Result<StorageOutput, StorageError> {
            if let Some(res) = self.received.remove(&id) {
                return res;
            }
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                for item in backend.poll_completions(64) {
                    self.received.insert(item.id, item.result);
                }
                if let Some(res) = self.received.remove(&id) {
                    return res;
                }
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::sleep(Duration::from_millis(1));
            }
            panic!("timed out waiting for storage op {id:?}");
        }
    }

    /// Verifies validation, empty vs missing distinction, binary NUL safety, case-sensitive key
    /// distinctness, path-traversal safety, namespace isolation, list, remove, and clear.
    pub fn verify_storage_contract(backend: &dyn StorageBackend) {
        let mut collector = OpCollector::new();
        assert!(matches!(
            backend.get_kv("", "k"),
            Err(StorageError::InvalidNamespace(_))
        ));
        assert!(matches!(
            backend.get_kv("ns", ""),
            Err(StorageError::InvalidKey(_))
        ));
        assert!(matches!(
            backend.set_kv("ns\0bad", "k", vec![]),
            Err(StorageError::InvalidNamespace(_))
        ));
        assert!(matches!(
            backend.set_kv("ns", "k\0bad", vec![]),
            Err(StorageError::InvalidKey(_))
        ));

        // Missing vs empty bytes distinction
        let missing = backend.get_kv("prefs", "missing").unwrap();
        assert_eq!(
            collector.await_op(backend, missing),
            Ok(StorageOutput::Bytes(None))
        );

        let set_empty = backend.set_kv("prefs", "empty", vec![]).unwrap();
        assert_eq!(collector.await_op(backend, set_empty), Ok(StorageOutput::Unit));
        let get_empty = backend.get_kv("prefs", "empty").unwrap();
        assert_eq!(
            collector.await_op(backend, get_empty),
            Ok(StorageOutput::Bytes(Some(vec![])))
        );

        // Case-sensitive keys, path-traversal keys, and embedded NUL binary values
        let bin = vec![0u8, 1, 2, 255, 0, 42];
        let id1 = backend.set_kv("prefs", "Key", b"upper".to_vec()).unwrap();
        let id2 = backend.set_kv("prefs", "key", b"lower".to_vec()).unwrap();
        let id3 = backend
            .set_kv("prefs", "../escape/../../etc", bin.clone())
            .unwrap();
        let id4 = backend.set_kv("other", "Key", b"other-ns".to_vec()).unwrap();
        for id in [id1, id2, id3, id4] {
            assert_eq!(collector.await_op(backend, id), Ok(StorageOutput::Unit));
        }

        let g1 = backend.get_kv("prefs", "Key").unwrap();
        let g2 = backend.get_kv("prefs", "key").unwrap();
        let g3 = backend.get_kv("prefs", "../escape/../../etc").unwrap();
        let g4 = backend.get_kv("other", "Key").unwrap();
        assert_eq!(
            collector.await_op(backend, g1),
            Ok(StorageOutput::Bytes(Some(b"upper".to_vec())))
        );
        assert_eq!(
            collector.await_op(backend, g2),
            Ok(StorageOutput::Bytes(Some(b"lower".to_vec())))
        );
        assert_eq!(
            collector.await_op(backend, g3),
            Ok(StorageOutput::Bytes(Some(bin)))
        );
        assert_eq!(
            collector.await_op(backend, g4),
            Ok(StorageOutput::Bytes(Some(b"other-ns".to_vec())))
        );

        // List keys
        let list_id = backend.list_kv_keys("prefs").unwrap();
        let keys = match collector.await_op(backend, list_id).unwrap() {
            StorageOutput::Keys(k) => k,
            other => panic!("expected Keys, got {other:?}"),
        };
        assert_eq!(
            keys,
            vec![
                "../escape/../../etc".to_string(),
                "Key".to_string(),
                "empty".to_string(),
                "key".to_string(),
            ]
        );

        // Remove returns true when present, false when absent
        let r1 = backend.remove_kv("prefs", "Key").unwrap();
        let r2 = backend.remove_kv("prefs", "Key").unwrap();
        assert_eq!(collector.await_op(backend, r1), Ok(StorageOutput::Bool(true)));
        assert_eq!(collector.await_op(backend, r2), Ok(StorageOutput::Bool(false)));

        // Clear removes only target namespace
        let c1 = backend.clear_kv("prefs").unwrap();
        assert_eq!(collector.await_op(backend, c1), Ok(StorageOutput::Unit));
        let l2 = backend.list_kv_keys("prefs").unwrap();
        assert_eq!(collector.await_op(backend, l2), Ok(StorageOutput::Keys(vec![])));
        let other_still = backend.get_kv("other", "Key").unwrap();
        assert_eq!(
            collector.await_op(backend, other_still),
            Ok(StorageOutput::Bytes(Some(b"other-ns".to_vec())))
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_storage_passes_shared_contract() {
        let mem = MemoryStorageBackend::new();
        contract_tests::verify_storage_contract(&mem);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn file_storage_passes_shared_contract_and_survives_restart() {
        let dir = std::env::temp_dir().join(format!(
            "lim-storage-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let backend = FileStorageBackend::new(dir.clone()).expect("create");
            contract_tests::verify_storage_contract(&backend);
            let id = backend
                .set_kv("persist", "cookie", b"SESSDATA=abc".to_vec())
                .unwrap();
            while backend.pending_count() > 0 {
                let items = backend.poll_completions(16);
                if items.iter().any(|c| c.id == id) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        // Reopen fresh backend against the same directory (simulates process restart).
        {
            let reopened = FileStorageBackend::new(dir.clone()).expect("reopen");
            let id = reopened.get_kv("persist", "cookie").unwrap();
            let mut got = None;
            for _ in 0..500 {
                for item in reopened.poll_completions(16) {
                    if item.id == id {
                        got = Some(item.result);
                    }
                }
                if got.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert_eq!(
                got,
                Some(Ok(StorageOutput::Bytes(Some(b"SESSDATA=abc".to_vec()))))
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn native_storage_bridge_rejects_when_unready_and_roundtrips_when_ready() {
        let bridge = NativeStorageBridge::new();
        assert!(matches!(
            bridge.get_kv("ns", "k"),
            Err(StorageError::BridgeUnavailable(_))
        ));
        bridge.set_ready(true);
        let id = bridge.set_kv("ns", "k", b"val".to_vec()).unwrap();
        let ops = bridge.take_pending_ops();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].id, id);
        bridge.complete(id, Ok(StorageOutput::Unit));
        let done = bridge.poll_completions(8);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].result, Ok(StorageOutput::Unit));
    }
}
