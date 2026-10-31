//! Installation/activation metadata is independent from loaded native instances.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{Read, Write,Seek,SeekFrom},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SDK_VERSION: &str = "1.0.0";
const MAX_EXPANDED_BYTES: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub manifest_version: u32,
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub sdk: String,
    pub targets: Vec<Target>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]pub tasks:Vec<TaskKind>,
    #[serde(default)]
    pub ui: Option<String>,
    pub files: BTreeMap<String, String>,
    #[serde(default)]pub author:Option<String>,
    #[serde(default)]pub capabilities:Vec<String>,
    #[serde(default)]pub data:Option<DataCompatibility>,
    #[serde(default)]pub background_tasks:Vec<BackgroundTask>,
}

#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct DataCompatibility {pub version:u32,pub min_readable:u32,pub max_readable:u32}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct BackgroundTask {pub kind:String,pub triggers:Vec<String>}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub platform: String,
    pub native_entry: Option<String>,
    #[serde(default)]pub min_system:Option<u32>,
    #[serde(default)]pub runtime_conflicts:Vec<String>,
    #[serde(default)]
    pub libraries:Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskKind {pub id:String,pub name:String,pub abi:u32}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Node {
    pub id: String,
    pub name: String,
    pub interface: String,
    pub abi: u32,
    #[serde(default)]pub ports:Option<crate::declared_graph::Ports>,
    #[serde(default)]pub latency_us:u64,
    #[serde(default)]pub history_us:u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub manifest: Manifest,
    pub enabled: bool,
    pub installed_versions: Vec<String>,
    pub pending_version: Option<String>,
    pub source: Option<Subscription>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub owner: String,
    pub repository: String,
    pub include_prerelease: bool,
    pub pinned_version: Option<String>,
}

#[derive(Debug)]
pub enum InstallError {
    Io(std::io::Error),
    Invalid(String),
    Archive(String),
}
impl From<std::io::Error> for InstallError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

pub struct Registry {
    root: PathBuf,
    platform: String,
}
impl Registry {
    fn target<'a>(&self,manifest:&'a Manifest)->Option<&'a Target> {manifest.targets.iter().find(|target|target.platform==self.platform).or_else(||manifest.targets.iter().find(|target|target.platform=="universal"))}
    pub fn platform(&self) -> &str {
        &self.platform
    }
    pub fn inspect_manifest(path: &Path) -> Result<Manifest, InstallError> {
        let mut zip = zip::ZipArchive::new(File::open(path)?)
            .map_err(|e| InstallError::Archive(e.to_string()))?;
        let entry = zip
            .by_name("manifest.json")
            .map_err(|e| InstallError::Archive(e.to_string()))?;
        if entry.size() > 1024 * 1024 {
            return Err(invalid("manifest too large"));
        }
        serde_json::from_reader(entry).map_err(|e| invalid(e.to_string()))
    }
    pub fn new(root: PathBuf, platform: &str) -> Result<Self, InstallError> {
        fs::create_dir_all(root.join(".staging"))?;
        Ok(Self {
            root,
            platform: platform.to_owned(),
        })
    }
    pub fn list(&self) -> Result<Vec<Installed>, InstallError> {
        let mut result:Vec<Installed> = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() || entry.file_name() == ".staging" {
                continue;
            }
            let state = entry.path().join("installed.json");
            if state.is_file() {
                result.push(read_json(&state)?);
            }
        }
        result.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
        Ok(result)
    }
    pub fn get(&self, id: &str) -> Result<Installed, InstallError> {
        validate_id(id)?;
        read_json(&self.root.join(id).join("installed.json"))
    }
    pub fn import(&self, archive: &Path) -> Result<Installed, InstallError> {
        self.import_expected(archive, None)
    }
    pub fn import_expected(
        &self,
        archive: &Path,
        expected: Option<&str>,
    ) -> Result<Installed, InstallError> {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let staging = self
            .root
            .join(".staging")
            .join(format!("{}-{unique}", std::process::id()));
        fs::create_dir(&staging)?;
        let result = self.extract(archive, &staging, expected);
        // Successful extraction moves the directory; failed installs never touch old versions.
        if staging.exists() {
            let _ = fs::remove_dir_all(&staging);
        }
        result
    }
    fn extract(
        &self,
        archive: &Path,
        staging: &Path,
        expected: Option<&str>,
    ) -> Result<Installed, InstallError> {
        let mut zip = zip::ZipArchive::new(File::open(archive)?)
            .map_err(|e| InstallError::Archive(e.to_string()))?;
        let manifest: Manifest = {
            let mut entry = zip
                .by_name("manifest.json")
                .map_err(|_| invalid("missing manifest.json"))?;
            if entry.size() > 1024 * 1024 {
                return Err(invalid("manifest too large"));
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            serde_json::from_slice(&bytes).map_err(|e| invalid(e.to_string()))?
        };
        self.validate_manifest(&manifest)?;
        if expected.is_some_and(|id| id != manifest.id) {
            return Err(invalid("repository package has different plugin ID"));
        }
        let mut paths = HashSet::new();
        let mut total = 0u64;
        let mut scratch = vec![0u8; 64 * 1024];
        for i in 0..zip.len() {
            let mut entry = zip
                .by_index(i)
                .map_err(|e| InstallError::Archive(e.to_string()))?;
            let name = entry.name().to_owned();
            safe_relative(&name)?;
            if !paths.insert(name.clone()) {
                return Err(invalid("duplicate archive path"));
            }
            if entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 == 0o120000)
            {
                return Err(invalid("archive symlink"));
            }
            total = total
                .checked_add(entry.size())
                .ok_or_else(|| invalid("archive size overflow"))?;
            if total > MAX_EXPANDED_BYTES {
                return Err(invalid("archive expanded size limit"));
            }
            let destination = staging.join(&name);
            if entry.is_dir() {
                fs::create_dir_all(&destination)?;
                continue;
            }
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut file = File::create(&destination)?;
            let mut hash = Sha256::new();
            loop {
                let n = entry.read(&mut scratch)?;
                if n == 0 {
                    break;
                }
                file.write_all(&scratch[..n])?;
                hash.update(&scratch[..n]);
            }
            drop(file);
            #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;fs::set_permissions(&destination,fs::Permissions::from_mode(0o444))?;}
            if name != "manifest.json" {
                let expected = manifest
                    .files
                    .get(&name)
                    .ok_or_else(|| invalid(format!("unlisted file: {name}")))?;
                if format!("{:x}", hash.finalize()) != *expected {
                    return Err(invalid(format!("digest mismatch: {name}")));
                }
            }
        }
        for path in manifest.files.keys() {
            if !paths.contains(path) {
                return Err(invalid(format!("missing file: {path}")));
            }
        }
        if let Some(target)=manifest.targets.iter().find(|target|target.platform==self.platform) {
            if self.platform.starts_with("linux-") || self.platform.starts_with("android-") {for entry in target.native_entry.iter().chain(&target.libraries) {validate_elf(&staging.join(entry),&self.platform)?;}}
        }
        let plugin_root = self.root.join(&manifest.id);
        fs::create_dir_all(plugin_root.join("versions"))?;
        let version_dir = plugin_root.join("versions").join(&manifest.version);
        if version_dir.exists() {
            return Err(invalid("version is immutable and already installed"));
        }
        fs::rename(staging, &version_dir)?;
        let state_path = plugin_root.join("installed.json");
        let state = if state_path.exists() {
            let mut old: Installed = read_json(&state_path)?;
            old.installed_versions.push(manifest.version.clone());
            old.pending_version = Some(manifest.version.clone());
            old
        } else {
            for directory in ["data", "cache", "models", "temp"] {
                fs::create_dir_all(plugin_root.join(directory))?;
            }
            Installed {
                manifest,
                enabled: false,
                installed_versions: vec![
                    version_dir
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                ],
                pending_version: None,
                source: None,
            }
        };
        atomic_json(&state_path, &state)?;
        Ok(state)
    }
    fn validate_manifest(&self, manifest: &Manifest) -> Result<(), InstallError> {
        validate_id(&manifest.id)?;
        if manifest.manifest_version != 1 {
            return Err(invalid("unsupported manifest version"));
        }
        semver::Version::parse(&manifest.version).map_err(|_| invalid("invalid plugin version"))?;
        let requirement =
            semver::VersionReq::parse(&manifest.sdk).map_err(|_| invalid("invalid SDK range"))?;
        if !requirement.matches(&semver::Version::parse(SDK_VERSION).unwrap()) {
            return Err(invalid("incompatible SDK"));
        }
        let target = manifest
            .targets
            .iter()
            .find(|t| t.platform == self.platform).or_else(||manifest.targets.iter().find(|t|t.platform=="universal"))
            .ok_or_else(|| invalid("unsupported platform"))?;
        for file in manifest.files.keys() {
            safe_relative(file)?;
        }
        for path in target.native_entry.iter().chain(manifest.ui.iter()).chain(target.libraries.iter()) {
            safe_relative(path)?;
            if !manifest.files.contains_key(path) {
                return Err(invalid("entry must be in file manifest"));
            }
        }
        if let Some(data)=&manifest.data {if data.min_readable>data.version || data.version>data.max_readable {return Err(invalid("invalid data compatibility range"));}}
        for capability in &manifest.capabilities {if !["app-info","credentials","storage","download","media-source","native-player","background-tasks","events","gpu"].contains(&capability.as_str()) {return Err(invalid(format!("unsupported host capability: {capability}")));}}
        for task in &manifest.background_tasks {if !manifest.tasks.iter().any(|kind|kind.id==task.kind) || task.triggers.iter().any(|trigger|!["startup","system.conditions","accounts","favorites","settings"].contains(&trigger.as_str())) {return Err(invalid("invalid background activation"));}}
        if !manifest.nodes.is_empty() || !manifest.tasks.is_empty() {if target.native_entry.is_none() {return Err(invalid("processing/task target requires an executable entry"));}}
        if self.platform=="android-arm64" {if let Some(minimum)=target.min_system {#[cfg(target_os="android")]let current={unsafe extern "C" {fn android_get_device_api_level()->i32;}unsafe {android_get_device_api_level().max(0) as u32}};#[cfg(not(target_os="android"))]let current=u32::MAX;if minimum>current {return Err(invalid("Android version below plugin minimum"));}}}
        let mut ids = HashSet::new();
        for node in &manifest.nodes {
            validate_id(&node.id)?;
            if !ids.insert(&node.id) || node.abi != 1 || !["streaming-audio","audio-node","media-node"].contains(&node.interface.as_str()) {
                return Err(invalid("duplicate node or incompatible ABI"));
            }
        }
        let mut tasks=HashSet::new();for task in &manifest.tasks {validate_id(&task.id)?;if task.abi!=1 || !tasks.insert(&task.id) {return Err(invalid("invalid task declaration"));}}
        for node in &manifest.nodes {if let Some(ports)=&node.ports {if ports.outputs.iter().any(|output|output.dependencies.as_ref().is_some_and(|dependencies|dependencies.iter().any(|index|*index>=ports.inputs.len()))) {return Err(invalid("invalid output dependency"));}}}
        for node in &manifest.nodes {if node.interface!="streaming-audio" && node.ports.is_none() {return Err(invalid("node port declaration required"));}if let Some(ports)=&node.ports {for ports in [&ports.inputs,&ports.outputs] {let mut ids=HashSet::new();if ports.is_empty() || ports.len()>32 {return Err(invalid("invalid port count"));}for port in ports {validate_id(&port.id)?;if !ids.insert(&port.id) || crate::declared_graph::media_kind(&port.kind).is_err() {return Err(invalid("invalid port declaration"));}}}}}
        Ok(())
    }
    /// Caller must first stop affected execution groups; this function never hot-unloads code.
    pub fn activate_pending(&self, id: &str) -> Result<Installed, InstallError> {
        let mut state = self.get(id)?;
        if let Some(version) = state.pending_version.take() {
            let manifest: Manifest = read_json(
                &self
                    .root
                    .join(id)
                    .join("versions")
                    .join(version)
                    .join("manifest.json"),
            )?;
            self.validate_manifest(&manifest)?;
            let version_path=self.root.join(id).join("data/.schema-version.json");
            if version_path.is_file() {let version:u32=read_json(&version_path)?;if manifest.data.as_ref().is_some_and(|range|version<range.min_readable || version>range.max_readable) {return Err(invalid("plugin version cannot read existing data schema"));}}
            state.manifest = manifest;
            atomic_json(&self.root.join(id).join("installed.json"), &state)?;
        }
        Ok(state)
    }
    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<Installed, InstallError> {
        let mut state = self.get(id)?;
        if enabled {let path=self.root.join(id).join("data/.schema-version.json");if let Some(data)=&state.manifest.data {if path.exists() {let version:u32=read_json(&path)?;if version<data.min_readable || version>data.max_readable {return Err(invalid("plugin version cannot read existing data schema"));}}else{atomic_json(&path,&data.version)?;}}}
        state.enabled = enabled;
        atomic_json(&self.root.join(id).join("installed.json"), &state)?;
        Ok(state)
    }
    pub fn set_subscription(
        &self,
        id: &str,
        source: Subscription,
    ) -> Result<Installed, InstallError> {
        validate_id(&source.owner)?;
        validate_id(&source.repository)?;
        let mut state = self.get(id)?;
        state.source = Some(source);
        atomic_json(&self.root.join(id).join("installed.json"), &state)?;
        Ok(state)
    }
    pub fn native_entry(&self, id: &str) -> Result<PathBuf, InstallError> {
        let state = self.get(id)?;
        if !state.enabled {
            return Err(invalid("plugin disabled"));
        }
        let target = self.target(&state.manifest)
            .ok_or_else(|| invalid("no native target"))?;
        let entry = target
            .native_entry
            .as_ref()
            .ok_or_else(|| invalid("no native entry"))?;
        Ok(self
            .root
            .join(id)
            .join("versions")
            .join(&state.manifest.version)
            .join(entry))
    }
    pub fn private_path(&self,id:&str,area:&str,path:&str)->Result<PathBuf,InstallError> {
        self.get(id)?;
        if !["data","cache","models","temp"].contains(&area) {return Err(invalid("invalid storage area"));}
        let root=self.root.join(id).join(area);
        if path.is_empty() {return Ok(root);}
        safe_relative(path)?;Ok(root.join(path))
    }
    pub fn runtime_config(&self,id:&str)->Result<serde_json::Value,InstallError> {
        let state=self.get(id)?;let root=self.root.join(id);
        let settings=root.join("data/config.json");
        Ok(serde_json::json!({"assetsDirectory":root.join("versions").join(&state.manifest.version),
            "dataDirectory":root.join("data"),"cacheDirectory":root.join("cache"),"modelsDirectory":root.join("models"),"tempDirectory":root.join("temp"),
            "settings":if settings.exists() {read_json::<serde_json::Value>(&settings)?}else{serde_json::json!({})}}))
    }
    pub fn libraries(&self,id:&str)->Result<Vec<PathBuf>,InstallError> {
        let state=self.get(id)?;
        let target=self.target(&state.manifest).ok_or_else(||invalid("unsupported platform"))?;
        let root=self.root.join(id).join("versions").join(&state.manifest.version);
        Ok(target.libraries.iter().map(|p|root.join(p)).collect())
    }
    pub fn panel(&self, id: &str) -> Result<Option<String>, InstallError> {
        let state = self.get(id)?;
        state
            .manifest
            .ui
            .map(|path| {
                fs::read_to_string(
                    self.root
                        .join(id)
                        .join("versions")
                        .join(&state.manifest.version)
                        .join(path),
                )
                .map_err(InstallError::Io)
            })
            .transpose()
    }
    pub fn uninstall(&self, id: &str, delete_data: bool) -> Result<(), InstallError> {
        let _state = self.get(id)?;
        let directory = self.root.join(id);
        if delete_data {
            fs::remove_dir_all(directory)?;
        } else {
            fs::remove_dir_all(directory.join("versions"))?;
            fs::remove_file(directory.join("installed.json"))?;
        }
        Ok(())
    }
}

fn invalid(message: impl Into<String>) -> InstallError {
    InstallError::Invalid(message.into())
}
fn validate_id(id: &str) -> Result<(), InstallError> {
    if id.is_empty()
        || id.len() > 128
        || id.starts_with('.')
        || id.ends_with('.')
        || id.contains("..")
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(invalid("invalid ID"));
    }
    Ok(())
}
fn safe_relative(path: &str) -> Result<(), InstallError> {
    let normalized = path.strip_suffix('/').unwrap_or(path);
    if normalized.is_empty()
        || normalized
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
        || path.contains('\\')
        || path.contains(':')
        || Path::new(path)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(invalid("unsafe path"));
    }
    Ok(())
}
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, InstallError> {
    serde_json::from_reader(File::open(path)?).map_err(|e| invalid(e.to_string()))
}
fn atomic_json(path: &Path, value: &impl Serialize) -> Result<(), InstallError> {
    let temporary = path.with_extension("json.pending");
    let mut file = File::create(&temporary)?;
    serde_json::to_writer(&mut file, value).map_err(|e| invalid(e.to_string()))?;
    file.write_all(b"\n")?;
    drop(file);
    fs::rename(temporary, path)?;
    Ok(())
}

/// Validate machine type and Android 16 KiB load alignment once at installation.
fn validate_elf(path:&Path,platform:&str)->Result<(),InstallError> {
    let mut file=File::open(path)?;let mut header=[0u8;64];file.read_exact(&mut header)?;
    let machine=u16::from_le_bytes(header[18..20].try_into().unwrap());let expected=if platform=="android-arm64" {183}else{62};
    if &header[..4]!=b"\x7fELF" || header[4]!=2 || header[5]!=1 || machine!=expected {return Err(invalid("native library architecture does not match platform"));}
    if platform=="android-arm64" {
        let offset=u64::from_le_bytes(header[32..40].try_into().unwrap());let size=u16::from_le_bytes(header[54..56].try_into().unwrap()) as u64;let count=u16::from_le_bytes(header[56..58].try_into().unwrap()) as u64;
        if size<56 {return Err(invalid("invalid ELF program table"));}
        for index in 0..count {file.seek(SeekFrom::Start(offset.checked_add(index.checked_mul(size).ok_or_else(||invalid("ELF table overflow"))?).ok_or_else(||invalid("ELF table overflow"))?))?;let mut program=[0u8;56];file.read_exact(&mut program)?;
            if u32::from_le_bytes(program[..4].try_into().unwrap())==1 && u64::from_le_bytes(program[48..56].try_into().unwrap())<16384 {return Err(invalid("Android native library requires 16 KiB page alignment"));}
        }
    }Ok(())
}
