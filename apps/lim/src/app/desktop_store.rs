//! Platform adapter for LIM Desktop. The controller and panel runtimes, service
//! bus and actions are shared with Android. Import alone never runs code.
use super::*;
use anyhow::{Context as _, ensure};
use mbx_runtime::archive::Package;
use std::{collections::BTreeMap, fs, path::Path, process::Command};

#[derive(Default)]
pub(super) struct Store {
    base: PathBuf,
    entries: BTreeMap<String, Item>,
    preview: Option<Preview>,
    error: String,
}
struct Preview {
    temp: tempfile::TempDir,
    meta: Value,
}
#[derive(Clone)]
struct Item {
    root: PathBuf,
    meta: Value,
}
const FEATURES: &[&str] = &[
    "audio.effect",
    "controller",
    "parameters.batch",
    "runtime.stats",
    "storage.json",
    "overlay.text",
    "network.text",
    "file.text",
    "services",
    "mbx.service",
];
fn read_item(file: &Path, store: &Path) -> Result<Item> {
    let p = Package::install(file, store)?;
    let m = &p.manifest;
    for required in m["requires"].as_array().into_iter().flatten() {
        ensure!(
            FEATURES.contains(&s(required)),
            "当前桌面端缺少能力 {required}"
        );
    }
    let has_native = m["native"].is_object();
    let base = p.root;
    let service = m["native"]["interfaces"]
        .as_array()
        .is_some_and(|i| i.iter().any(|n| n == "mbx.service"));
    let main = base.join("main.js").exists();
    let effect = m["effect"].is_object();
    ensure!(
        !effect || base.join("assets/filter.js").is_file(),
        "此音效未提供桌面入口"
    );
    ensure!(main || service || effect, "插件缺少此平台可用的入口");
    let mut meta = json!({"id":m["id"],"version":m["version"],"revision":p.revision,"name":m["name"],
        "api":2,"description":m["description"],"author":m["author"],"panel":base.join("panel.js").is_file(),
        "signed":p.signer.is_some(),"signer":p.signer,"controller":main||service,"native":has_native,"pcm":effect,"effect":m["effect"],"presets":m["presets"],
        "kind":if service {"service"}else if effect {"effect"}else{"controller"},"sizeBytes":file.metadata()?.len(),"tasks":[],
        "enabled":false,"connected":false,"stats":{},"values":[],"parameters":[]});
    if let Some(parameters) = m["parameters"].as_array() {
        meta["parameters"] = Value::Array(parameters.clone());
        meta["values"] = Value::Array(parameters.iter().map(|p| p["default"].clone()).collect());
    }
    if service {
        meta["nativeService"] = json!({"assets":base.join("assets"),"libraries":mbx_runtime::paths(&base,&m["native"])?});
    }
    Ok(Item { root: base, meta })
}
/// Only an activated revision may supply a libavfilter graph. Scene JSON
/// carries numeric settings and cannot contribute executable filter text.
fn compile_effect(item: &mut Item) -> Result<()> {
    let meta = &mut item.meta;
    if !meta["effect"].is_object() {
        return Ok(());
    }
    if meta["enabled"] != true {
        meta["filter"] = Value::Null;
        return Ok(());
    }
    let mut params = json!({});
    for (idx, f) in meta["parameters"]
        .as_array()
        .context("缺少音效参数")?
        .iter()
        .enumerate()
    {
        let value = meta["values"][idx].as_f64().context("无效的音效参数")?;
        params[s(&f["id"])] = crate::plugin_support::physical(f, value).into();
    }
    let script = fs::read_to_string(item.root.join("assets/filter.js"))?;
    let js = lim_rquickjs::rquickjs::Runtime::new()?;
    js.set_memory_limit(8 * 1024 * 1024);
    let until = Instant::now() + Duration::from_millis(100);
    js.set_interrupt_handler(Some(Box::new(move || Instant::now() > until)));
    let ctx = lim_rquickjs::rquickjs::Context::full(&js)?;
    let raw: String =
        ctx.with(|ctx| ctx.eval(format!("JSON.stringify(({script}\n)({params}))")))?;
    let filters: Vec<String> = serde_json::from_str(&raw)?;
    ensure!(
        filters.iter().all(|s| !s.contains('\0')),
        "音效返回了无效的滤镜"
    );
    meta["filter"] = filters.join(",").into();
    Ok(())
}
fn ordered(entries: &BTreeMap<String, Item>) -> Vec<String> {
    let mut ids: Vec<_> = entries
        .iter()
        .filter(|(_, i)| i.meta["effect"].is_object())
        .map(|(id, _)| id.clone())
        .collect();
    ids.sort_by_key(|id| entries[id].meta["order"].as_u64().unwrap_or(u64::MAX));
    ids
}
fn reorder(entries: &mut BTreeMap<String, Item>, ids: Vec<String>) {
    for (index, id) in ids.into_iter().enumerate() {
        entries.get_mut(&id).unwrap().meta["order"] = index.into();
    }
}

fn choose(save: Option<&str>) -> Result<Option<PathBuf>> {
    #[cfg(target_os = "linux")]
    let output = {
        let mut picker = Command::new("zenity");
        picker.arg("--file-selection");
        if let Some(name) = save {
            picker
                .arg("--save")
                .arg("--confirm-overwrite")
                .arg(format!("--filename={name}"));
        }
        picker.output().or_else(|_| {
            Command::new("kdialog")
                .arg(if save.is_some() {
                    "--getsavefilename"
                } else {
                    "--getopenfilename"
                })
                .output()
        })?
    };
    #[cfg(target_os = "windows")]
    let output = {
        let dialog = if save.is_some() {
            "SaveFileDialog"
        } else {
            "OpenFileDialog"
        };
        Command::new("powershell.exe").arg("-NoProfile").arg("-Command").arg(format!(
            "Add-Type -AssemblyName System.Windows.Forms\n$d = New-Object System.Windows.Forms.{dialog}\nif ($d.ShowDialog() -eq 'OK') {{ $d.FileName }}")).output()?
    };
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let output = Command::new("zenity").arg("--file-selection").output()?;
    if !output.status.success() || output.stdout.is_empty() {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(
        String::from_utf8(output.stdout)?.trim_end_matches(['\r', '\n']),
    )))
}
impl App {
    pub(super) fn controller_open_document(&mut self, ticket: u64) {
        let result = (|| -> Result<_> {
            let Some(src) = choose(None)? else {
                return Ok(None);
            };
            let path = self.path.join(format!("mbx-picked-{ticket}.txt"));
            fs::copy(src, &path)?;
            Ok(Some(path))
        })();
        self.controller_document_result(ticket, result.map_err(|e| e.to_string()));
    }
    pub(super) fn controller_save_document(&mut self, ticket: u64, path: PathBuf, name: String) {
        let result = (|| -> Result<_> {
            let Some(dest) = choose(Some(&name))? else {
                return Ok(None);
            };
            fs::copy(path, &dest)?;
            Ok(Some(dest))
        })();
        self.controller_document_result(ticket, result.map_err(|e| e.to_string()));
    }
    pub fn import_mbx(&mut self, file: &Path) -> Result<()> {
        self.desktop_plugins.preview = Some(self.desktop_plugins.stage(file)?);
        self.navigate(Route::root("plugins"), false);
        self.extensions_changed();
        Ok(())
    }
}

impl Store {
    pub(super) fn open(dir: &Path) -> Self {
        let mut store = Self {
            base: dir.join("mbx"),
            ..Self::default()
        };
        if let Err(error) = store.restore() {
            store.error = error.to_string();
        }
        store.collect();
        store
    }
    fn restore(&mut self) -> Result<()> {
        fs::create_dir_all(&self.base)?;
        let file = self.base.join("enabled.json");
        if !file.exists() {
            return Ok(());
        }
        let state: BTreeMap<String, Value> = serde_json::from_slice(&fs::read(file)?)?;
        for (id, saved) in state {
            match self.restore_item(&saved) {
                Ok(item) if item.meta["id"] == id => {
                    self.entries.insert(id, item);
                }
                _ => self.error = format!("无法读取插件 {id}，请重新导入"),
            }
        }
        Ok(())
    }
    fn restore_item(&self, saved: &Value) -> Result<Item> {
        let rev = s(&saved["revision"]);
        ensure!(
            rev.len() == 64 && rev.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid revision"
        );
        let mut item = read_item(
            &self.base.join(format!("{rev}.mbx")),
            &self.base.join("packages"),
        )?;
        ensure!(item.meta["revision"] == rev, "installed package changed");
        item.meta["enabled"] = saved["enabled"].clone();
        item.meta["connected"] = saved["enabled"].clone();
        item.meta["stats"]["ready"] = saved["enabled"].clone();
        item.meta["values"] = saved["values"].clone();
        item.meta["order"] = saved["order"].clone();
        compile_effect(&mut item)?;
        item.meta["previous"] = saved["previous"].clone();
        item.meta["rollback"] = saved["previous"].is_object().into();
        Ok(item)
    }
    fn stage(&self, path: &Path) -> Result<Preview> {
        let temp = tempfile::tempdir_in(&self.base)?;
        let copy = temp.path().join("source.mbx");
        ensure!(path.metadata()?.len() <= 256 << 20, "插件文件过大");
        fs::copy(path, &copy)?;
        let mut item = read_item(&copy, &temp.path().join("preview"))?;
        if let Some(old) = self.entries.get(s(&item.meta["id"])) {
            item.meta["signerChanged"] = (item.meta["signer"] != old.meta["signer"]).into();
        }
        Ok(Preview {
            temp,
            meta: item.meta,
        })
    }
    // Discard obsolete revisions only after the new receipt has been committed.
    // An in-use Windows library can be removed on a subsequent launch.
    fn collect(&self) {
        if !self.error.is_empty() {
            return;
        }
        let Ok(archives) = fs::read_dir(&self.base) else {
            return;
        };
        for file in archives.flatten() {
            let path = file.path();
            let Some(rev) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if path.extension().is_none_or(|x| x != "mbx")
                || rev.len() != 64
                || !rev.bytes().all(|c| c.is_ascii_hexdigit())
                || self
                    .entries
                    .values()
                    .any(|v| v.meta["revision"] == rev || v.meta["previous"]["revision"] == rev)
            {
                continue;
            }
            let mut removed = true;
            if let Ok(plugins) = fs::read_dir(self.base.join("packages")) {
                for dir in plugins
                    .flatten()
                    .filter(|d| d.file_type().is_ok_and(|t| t.is_dir()))
                {
                    let target = dir.path().join(rev);
                    if target.is_dir() && fs::remove_dir_all(target).is_err() {
                        removed = false;
                    }
                }
            }
            if removed {
                let _ = fs::remove_file(path);
            }
        }
    }
    fn saved(item: &Item) -> Value {
        json!({"order":item.meta["order"],"revision":item.meta["revision"],"enabled":item.meta["enabled"],"values":item.meta["values"]})
    }
    fn save(&self) -> Result<()> {
        let state: BTreeMap<_, _> = self
            .entries
            .iter()
            .map(|(id, item)| {
                let mut data = Self::saved(item);
                data["previous"] = item.meta["previous"].clone();
                (id, data)
            })
            .collect();
        let mut tmp = tempfile::NamedTempFile::new_in(&self.base)?;
        serde_json::to_writer(&mut tmp, &state)?;
        tmp.persist(self.base.join("enabled.json"))?;
        self.collect();
        Ok(())
    }
    pub(super) fn command(&mut self, method: &str, arg: &Value) -> Result<Value, String> {
        let backup = matches!(
            method,
            "install"
                | "move"
                | "effects"
                | "enable"
                | "disable"
                | "remove"
                | "rollback"
                | "set"
                | "setMany"
                | "resetParameters"
        )
        .then(|| self.entries.clone());
        self.apply(method, arg).map_err(|e| {
            if let Some(entries) = backup {
                self.entries = entries;
            }
            e.to_string()
        })
    }
    fn apply(&mut self, method: &str, arg: &Value) -> Result<Value> {
        let id = s(&arg["id"]);
        match method {
            "refresh" | "state" => (),
            "import" => {
                if let Some(file) = choose(None)? {
                    self.preview = Some(self.stage(&file)?);
                }
            }
            "discard" => self.preview = None,
            "effects" => {
                let mut ids = Vec::new();
                for target in arg["items"].as_array().context("无效的场景")? {
                    let id = s(&target["id"]);
                    ensure!(!ids.iter().any(|i| i == id), "场景音效重复");
                    let item = self.entries.get_mut(id).context("音效未安装")?;
                    let m = &mut item.meta;
                    ensure!(
                        m["effect"].is_object() && m["revision"] == target["revision"],
                        "音效版本已变更"
                    );
                    let params = target["values"].as_object().context("场景缺少参数")?;
                    ensure!(
                        params.len() == m["parameters"].as_array().context("缺少音效参数")?.len()
                            && params
                                .values()
                                .all(|v| v.as_f64().is_some_and(|v| (0.0..=1.0).contains(&v))),
                        "音效参数不匹配"
                    );
                    m["values"] = Value::Array(
                        m["parameters"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|p| target["values"][s(&p["id"])].clone())
                            .collect(),
                    );
                    ids.push(id.to_owned());
                }
                for id in ordered(&self.entries) {
                    let enabled = ids.contains(&id);
                    if !enabled {
                        ids.push(id.clone())
                    }
                    let item = self.entries.get_mut(&id).unwrap();
                    for key in ["enabled", "connected"] {
                        item.meta[key] = enabled.into();
                    }
                    item.meta["stats"]["ready"] = enabled.into();
                    compile_effect(item)?;
                }
                reorder(&mut self.entries, ids);
                self.save()?;
            }
            "move" => {
                let mut ids = ordered(&self.entries);
                let pos = ids
                    .iter()
                    .position(|name| name == id)
                    .context("找不到音效")?;
                ensure!(
                    self.entries[id].meta["revision"] == arg["revision"],
                    "插件版本已变更"
                );
                let dest = pos
                    .checked_add_signed(arg["delta"].as_i64().unwrap_or(0) as isize)
                    .filter(|i| *i < ids.len())
                    .context("顺序未变")?;
                ids.swap(pos, dest);
                reorder(&mut self.entries, ids);
                self.save()?;
            }
            "install" => {
                let preview = self.preview.as_ref().context("需要先导入插件")?;
                ensure!(
                    preview.meta["id"] == id && preview.meta["revision"] == arg["revision"],
                    "插件已变化"
                );
                if self
                    .entries
                    .get(id)
                    .is_none_or(|old| old.meta["revision"] != arg["revision"])
                {
                    let path = preview.temp.path().join("source.mbx");
                    let mut next = read_item(&path, &self.base.join("packages"))?;
                    ensure!(
                        next.meta["revision"] == arg["revision"],
                        "插件已变化，请重新导入"
                    );
                    let dest = self.base.join(format!("{}.mbx", s(&next.meta["revision"])));
                    // Preserve values by parameter ID even when an upgrade reorders its fields.
                    let mut initial = json!({});
                    if let Some(old) = self.entries.get(id) {
                        for (idx, field) in old.meta["parameters"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .enumerate()
                        {
                            initial[s(&field["id"])] = old.meta["values"][idx].clone();
                        }
                        next.meta["order"] = old.meta["order"].clone();
                        next.meta["previous"] = Self::saved(old);
                        next.meta["rollback"] = true.into();
                    } else if let Some(values) = self
                        .base
                        .parent()
                        .and_then(|root| crate::plugin_support::previous_settings(root, &next.meta))
                    {
                        initial = values;
                    }
                    for (idx, field) in next.meta["parameters"]
                        .clone()
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                    {
                        let value = &initial[s(&field["id"])];
                        if value.is_number() {
                            next.meta["values"][idx] = value.clone();
                        }
                    }
                    let mut tmp = tempfile::NamedTempFile::new_in(&self.base)?;
                    std::io::copy(&mut fs::File::open(path)?, &mut tmp)?;
                    tmp.persist(dest)?;
                    self.entries.insert(id.to_owned(), next);
                    let ids = ordered(&self.entries);
                    reorder(&mut self.entries, ids);
                    self.save()?;
                }
                self.preview = None;
            }
            _ => {
                let item = self.entries.get_mut(id).context("未找到插件")?;
                ensure!(arg["revision"] == item.meta["revision"], "插件已更新");
                let m = &mut item.meta;
                match method {
                    "controller" | "panel" => {
                        ensure!(m["enabled"] == true, "插件未启用");
                        let file = item.root.join(if method == "controller" {
                            "main.js"
                        } else {
                            "panel.js"
                        });
                        let script = if method == "controller"
                            && !file.exists()
                            && m["nativeService"].is_object()
                        {
                            "globalThis.__mbxActivate=()=>{}".into()
                        } else {
                            fs::read_to_string(file)?
                        };
                        return Ok(json!({"script":script}));
                    }
                    "enable" | "disable" => {
                        m["enabled"] = (method == "enable").into();
                        m["connected"] = m["enabled"].clone();
                        m["stats"]["ready"] = m["enabled"].clone();
                    }
                    "remove" => {
                        self.entries.remove(id);
                    }
                    "rollback" => {
                        let prev = m["previous"].clone();
                        let old = self.restore_item(&prev)?;
                        self.entries.insert(id.into(), old);
                    }
                    "set" | "setMany" | "resetParameters" => {
                        let fields = m["parameters"].clone();
                        let mut values = m["values"].clone();
                        let mut hits = 0;
                        for (index, field) in fields.as_array().unwrap().iter().enumerate() {
                            let value = match method {
                                "resetParameters" => &field["default"],
                                "set" if arg["index"] == index => &arg["value"],
                                "setMany" => &arg["values"][s(&field["id"])],
                                _ => continue,
                            };
                            if value.is_null() {
                                continue;
                            }
                            ensure!(
                                value.as_f64().is_some_and(|v| (0.0..=1.).contains(&v)),
                                "参数值无效"
                            );
                            values[index] = value.as_f64().unwrap().into();
                            hits += 1;
                        }
                        ensure!(
                            hits > 0
                                && (method != "setMany"
                                    || arg["values"].as_object().is_some_and(|p| p.len() == hits)),
                            "参数不存在"
                        );
                        m["values"] = values;
                    }
                    _ => anyhow::bail!("此设备不支持 {method}"),
                }
                if let Some(item) = self.entries.get_mut(id) {
                    compile_effect(item)?;
                }
                let ids = ordered(&self.entries);
                reorder(&mut self.entries, ids);
                self.save()?;
            }
        }
        Ok(
            json!({"items":self.entries.values().map(|e|&e.meta).collect::<Vec<_>>(),
            "device":{"hostApi":2,"abis":[std::env::consts::ARCH],"features":FEATURES,"providers":["controller","mbx.service","audio.effect"]},
            "preview":self.preview.as_ref().map(|i|&i.meta),"mbx":true,"complete":true,"scanned":true,"error":self.error}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension_controller::Controllers;
    use std::time::{Duration, Instant};

    #[test]
    #[ignore = "set MBX_TEST_PACKAGES to the built audio MBX directory"]
    fn installed_effects_restore_order_values_and_bypass() {
        use crate::plugin_support::{active, select};
        let packages = PathBuf::from(std::env::var_os("MBX_TEST_PACKAGES").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let mut db = Store::open(temp.path());
        fs::write(
            temp.path().join("lim-audio.json"),
            r#"{"org.miaobb.gain":{"gain":3.0}}"#,
        )
        .unwrap();
        for name in ["gain", "equalizer", "dynamics", "pitch", "reverb"] {
            let item = db.stage(&packages.join(format!("{name}.mbx"))).unwrap();
            let target = item.meta.clone();
            db.preview = Some(item);
            db.command("install", &target).unwrap();
            db.command("enable", &target).unwrap();
        }
        let mut gain = db.entries["org.miaobb.gain"].meta.clone();
        assert_eq!(gain["values"][0], 0.75);
        gain["values"] = json!({"gain":0.5,"limiter":1});
        db.command("setMany", &gain).unwrap();
        let items = |store: &mut Store| {
            store.command("state", &Value::Null).unwrap()["items"]
                .as_array()
                .unwrap()
                .clone()
        };
        let installed = items(&mut db);
        let mut nodes = active(&installed);
        assert_eq!(nodes.len(), 5);
        nodes.reverse();
        let targets = select(&nodes, &installed).unwrap();
        db.command("effects", &json!({"items":targets})).unwrap();
        drop(db);
        let mut db = Store::open(temp.path());
        assert_eq!(db.error, "");
        assert_eq!(active(&items(&mut db)), nodes);
        let filter = s(&db.entries["org.miaobb.gain"].meta["filter"]);
        assert!(filter.starts_with("volume=2,alimiter="), "{filter}");
        let mut stale = targets.clone();
        stale[1]["revision"] = "outdated".into();
        assert!(db.command("effects", &json!({"items":stale})).is_err());
        assert!(
            db.command("effects", &json!({"items":[targets[0],targets[0]]}))
                .is_err()
        );
        assert_eq!(active(&items(&mut db)), nodes);
        db.command("effects", &json!({"items":[]})).unwrap();
        assert!(active(&items(&mut db)).is_empty());
        assert!(
            db.entries
                .values()
                .all(|item| item.meta["filter"].is_null())
        );
        db.command("effects", &json!({"items":targets})).unwrap();
        gain["values"] = json!({"limiter":0});
        db.command("setMany", &gain).unwrap();
        assert_eq!(db.entries["org.miaobb.gain"].meta["filter"], "volume=2");
    }

    /// Build the real portable example using extensions/examples/services/build-mbx.sh.
    #[test]
    #[ignore = "set MBX_TEST_PACKAGES to a directory with metrics.mbx and meter.mbx"]
    fn portable_service_through_installed_controllers() {
        let packages = PathBuf::from(std::env::var_os("MBX_TEST_PACKAGES").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let mut db = Store::open(temp.path());
        for name in ["meter", "metrics"] {
            let package = packages.join(format!("{name}.mbx"));
            let item = db.stage(&package).unwrap();
            assert!(
                !db.base
                    .join(format!("{}.mbx", s(&item.meta["revision"])))
                    .exists()
            );
            let target = item.meta.clone();
            db.preview = Some(item);
            db.command("install", &target).unwrap();
            assert!(db.command("controller", &target).is_err());
            db.command("enable", &target).unwrap();
        }
        let mut db = Store::open(temp.path());
        assert_eq!(db.error, "");
        let items = db.command("state", &Value::Null).unwrap()["items"].clone();
        let items = items.as_array().unwrap();
        assert_eq!(items.len(), 2);
        let client = items
            .iter()
            .find(|i| i["id"] == "dev.miaobili.meter")
            .unwrap();
        let mut c = Controllers::default();
        c.sync(
            temp.path(),
            items,
            || {},
            |arg| {
                db.command("controller", arg)
                    .map(|v| s(&v["script"]).into())
            },
        );
        let player = json!({"positionMs":23250,"epoch":1});
        let id = s(&client["id"]);
        let start = Instant::now();
        let mut fired = false;
        while start.elapsed() < Duration::from_secs(3) && c.state(id)["peak"].is_null() {
            c.update(Instant::now(), &player);
            c.drain();
            if !fired && !c.actions(id).is_empty() && start.elapsed() > Duration::from_millis(100) {
                c.invoke(
                    &json!({"id":id,"revision":client["revision"],"action":"measure"}),
                    &player,
                )
                .unwrap();
                fired = true;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        assert_eq!(
            c.state(id)["peak"],
            0.75,
            "{:?} {:?}",
            c.actions(id),
            c.state(id)
        );
        assert_eq!(c.state(id)["time"], "0:23");
        assert!((c.state(id)["rms"].as_f64().unwrap() - 0.467707).abs() < 0.00001);
        let mut stale = client.clone();
        stale["revision"] = "stale".into();
        assert!(db.command("disable", &stale).is_err());
        db.command("remove", client).unwrap();
        assert_eq!(Store::open(temp.path()).entries.len(), 1);
        assert!(
            !db.base
                .join(format!("{}.mbx", s(&client["revision"])))
                .exists()
        );
    }
}

#[cfg(test)]
pub(crate) fn effect_fixture(name: &str, configuration: Value, slots: Value, order: u64) -> Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("extensions/examples/effects")
        .join(name);
    let mut meta: Value =
        serde_json::from_slice(&fs::read(root.join("plugin.json")).unwrap()).unwrap();
    let values = crate::plugin_support::values(&meta, &configuration, &slots);
    meta["values"] = Value::Array(
        meta["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| values[s(&p["id"])].clone())
            .collect(),
    );
    meta["order"] = order.into();
    meta["enabled"] = true.into();
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(temp.path().join("assets")).unwrap();
    fs::copy(root.join("filter.js"), temp.path().join("assets/filter.js")).unwrap();
    let mut item = Item {
        root: temp.path().to_owned(),
        meta,
    };
    compile_effect(&mut item).unwrap();
    item.meta
}
