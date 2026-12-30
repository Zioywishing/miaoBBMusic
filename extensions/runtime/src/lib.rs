//! Shared MBX 3 native module loader. Media adapters can negotiate private
//! tables with the same entry as the portable byte service.
use anyhow::{Context, Result, ensure};
use libloading::Library;
use serde_json::Value;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
#[cfg(feature = "archive")]
pub mod archive;

/// Package manifest and controller host API.
pub const API: u32 = 3;
/// The native query and table ABI evolves independently of the manifest.
pub const NATIVE_ABI: u32 = 2;
pub fn target() -> String {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        a => a,
    };
    format!("{}-{arch}", std::env::consts::OS)
}
pub fn valid_id(id: &str) -> bool {
    (1..=96).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

/// Maps only the local platform. Optional device dependencies stay inside the module.
pub fn paths(root: &Path, native: &Value) -> Result<Vec<PathBuf>> {
    ensure!(
        native["abi"] == NATIVE_ABI,
        "MBX native ABI {NATIVE_ABI} required"
    );
    let platform = target();
    let dir = root.join("native").join(&platform);
    let mut files = Vec::new();
    let preloads = native["preloads"].get(&platform).or_else(|| {
        cfg!(target_os = "android")
            .then(|| native.get("preload"))
            .flatten()
    });
    if let Some(preloads) = preloads {
        for f in preloads.as_array().context("invalid preload list")? {
            let f = f.as_str().context("invalid dependency")?;
            ensure!(valid_id(f) && f != entry(), "invalid dependency name");
            files.push(dir.join(f));
        }
    }
    files.push(dir.join(entry()));
    for f in &files {
        ensure!(f.is_file(), "missing {platform} binary");
    }
    Ok(files)
}
fn entry() -> &'static str {
    if cfg!(windows) {
        "plugin.dll"
    } else {
        "libplugin.so"
    }
}

type Query = unsafe extern "C" fn(*const c_char, u32, *mut c_void) -> *const c_void;
pub struct Module {
    libraries: Vec<Library>,
    query: Query,
}
impl Module {
    /// # Safety
    /// Only call for explicitly enabled, trusted native modules. Constructors
    /// execute when opening a library. The module must obey the MBX C ABI.
    pub unsafe fn load(paths: &[PathBuf]) -> Result<Self> {
        let mut libraries = Vec::new();
        for path in paths {
            let absolute = path.canonicalize()?;
            libraries.push(
                unsafe { Library::new(&absolute) }.context("failed to load native MBX library")?,
            );
        }
        let query = unsafe {
            *libraries
                .last()
                .context("empty module")?
                .get::<Query>(b"mbx_query\0")?
        };
        Ok(Self { libraries, query })
    }
    /// # Safety
    /// T must match the requested table. The returned reference borrows the
    /// module and must never be used from an unsupported thread.
    pub unsafe fn query<T>(&self, name: &CStr, version: u32) -> Option<&T> {
        let table = unsafe { (self.query)(name.as_ptr(), version, std::ptr::null_mut()) };
        unsafe { table.cast::<T>().as_ref() }
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        while self.libraries.pop().is_some() {}
    }
}

type Emit = unsafe extern "C" fn(*mut c_void, *const u8, usize) -> i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct ServiceTable {
    abi: u32,
    size: u32,
    create: Option<unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void>,
    destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    call: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *const u8,
            usize,
            Emit,
            *mut c_void,
        ) -> i32,
    >,
}
pub struct Service {
    _module: Module,
    table: ServiceTable,
    instance: NonNull<c_void>,
}
unsafe extern "C" fn emit(sink: *mut c_void, bytes: *const u8, len: usize) -> i32 {
    if len == 0 {
        return 0;
    }
    if sink.is_null() || bytes.is_null() {
        return -1;
    }
    let data = unsafe { &mut *sink.cast::<Vec<u8>>() };
    if data.try_reserve(len).is_err() {
        return -1;
    }
    data.extend_from_slice(unsafe { std::slice::from_raw_parts(bytes, len) });
    0
}
impl Service {
    /// # Safety
    /// The module must be trusted and implement mbx.service from mbx.h.
    pub unsafe fn open(paths: &[PathBuf], assets: &Path, cache: &Path) -> Result<Self> {
        let module = unsafe { Module::load(paths)? };
        let ptr =
            unsafe { (module.query)(c"mbx.service".as_ptr(), NATIVE_ABI, std::ptr::null_mut()) };
        ensure!(
            !ptr.is_null() && ptr.cast::<ServiceTable>().is_aligned(),
            "missing or misaligned service table"
        );
        let header = unsafe { ptr.cast::<[u32; 2]>().read() };
        ensure!(
            header[0] == NATIVE_ABI && header[1] as usize >= size_of::<ServiceTable>(),
            "bad service table"
        );
        let table = unsafe { ptr.cast::<ServiceTable>().read() };
        ensure!(
            table.destroy.is_some() && table.call.is_some(),
            "incomplete service"
        );
        std::fs::create_dir_all(cache)?;
        let assets = CString::new(assets.to_str().context("non-UTF8 asset path")?)?;
        let cache = CString::new(cache.to_str().context("non-UTF8 cache path")?)?;
        let create = table.create.context("missing create")?;
        let instance = NonNull::new(unsafe { create(assets.as_ptr(), cache.as_ptr()) })
            .context("service initialization failed")?;
        Ok(Self {
            _module: module,
            table,
            instance,
        })
    }
    pub fn call(&mut self, method: &str, data: &[u8]) -> Result<Vec<u8>> {
        let mut result = Vec::new();
        let method = CString::new(method)?;
        let code = unsafe {
            (self.table.call.unwrap())(
                self.instance.as_ptr(),
                method.as_ptr(),
                data.as_ptr(),
                data.len(),
                emit,
                std::ptr::from_mut(&mut result).cast(),
            )
        };
        ensure!(code == 0, "service returned {code}");
        Ok(result)
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        unsafe { (self.table.destroy.unwrap())(self.instance.as_ptr()) };
    }
}
