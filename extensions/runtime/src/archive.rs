//! Desktop package staging. Read all members once and publish an immutable
//! directory only after the complete inventory and optional signature verify.
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::signature;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

mod manifest;

pub struct Package {
    pub manifest: Value,
    pub revision: String,
    pub root: PathBuf,
    pub signer: Option<String>,
}
const PROOF: &str = "META-INF/MBX.SIG";
const MAX: u64 = 256 << 20;
fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

// Parse the two SPKI envelopes. ring verifies the PKCS#1 key and signature.
fn der<'a>(s: &mut &'a [u8], tag: u8) -> Option<&'a [u8]> {
    let (&kind, body) = s.split_first()?;
    if kind != tag {
        return None;
    }
    let (&len, body) = body.split_first()?;
    let (length, payload) = match len {
        0..=127 => (len as usize, body),
        129 => (*body.first()? as usize, &body[1..]),
        130 => (
            u16::from_be_bytes(body.get(..2)?.try_into().ok()?) as usize,
            &body[2..],
        ),
        _ => return None,
    };
    let (value, rest) = payload.split_at_checked(length)?;
    *s = rest;
    Some(value)
}
fn rsa(mut input: &[u8]) -> Option<&[u8]> {
    let mut seq = der(&mut input, 0x30)?;
    let _algorithm = der(&mut seq, 0x30)?;
    let key = der(&mut seq, 3)?.strip_prefix(&[0])?;
    (seq.is_empty() && input.is_empty()).then_some(key)
}
fn verify(
    manifest: &Value,
    root: &Path,
    inventory: BTreeMap<String, String>,
) -> Result<Option<String>> {
    if !root.join(PROOF).exists() {
        ensure!(manifest.get("signing").is_none(), "missing MBX signature");
        return Ok(None);
    }
    let proof = fs::read_to_string(root.join(PROOF))?;
    let lines: Vec<_> = proof.split('\n').collect();
    ensure!(
        lines.len() == 4 && lines[0] == "MBX-RSA-SHA256-V2" && lines[3].is_empty(),
        "invalid signature envelope"
    );
    let key = STANDARD.decode(lines[1])?;
    let fingerprint = sha(&key);
    ensure!(
        manifest["signing"]["algorithm"] == "SHA256withRSA"
            && manifest["signing"]["keySha256"] == fingerprint,
        "signer mismatch"
    );
    let mut payload = String::from("MBX-PAYLOAD-V2\n");
    for line in inventory.values() {
        payload.push_str(line);
    }
    signature::UnparsedPublicKey::new(
        &signature::RSA_PKCS1_2048_8192_SHA256,
        rsa(&key).context("invalid key")?,
    )
    .verify(payload.as_bytes(), &STANDARD.decode(lines[2])?)
    .map_err(|_| anyhow::anyhow!("invalid MBX signature"))?;
    Ok(Some(fingerprint))
}

impl Package {
    pub fn install(file: &Path, store: &Path) -> Result<Self> {
        let mut bytes = Vec::new();
        fs::File::open(file)?
            .take(MAX + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= MAX, "package too large");
        let revision = sha(&bytes);
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        fs::create_dir_all(store)?;
        let stage = tempfile::tempdir_in(store)?;
        let mut inventory = BTreeMap::new();
        let mut total = 0;
        for i in 0..zip.len() {
            let member = zip.by_index(i)?;
            let name = member.name().to_string();
            ensure!(
                !member.is_symlink()
                    && !name.starts_with('/')
                    && name
                        .trim_end_matches('/')
                        .split('/')
                        .all(|p| !matches!(p, "" | "." | "..")
                            && p.bytes()
                                .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))),
                "invalid archive path"
            );
            if member.is_dir() {
                continue;
            }
            let path = stage.path().join(&name);
            let mut buf = Vec::new();
            let mut limit = MAX - total;
            if name == "plugin.json" {
                limit = limit.min(manifest::MAX_BYTES);
            }
            member.take(limit + 1).read_to_end(&mut buf)?;
            total += buf.len() as u64;
            ensure!(
                buf.len() as u64 <= limit && !path.exists(),
                "duplicate or oversized member"
            );
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, &buf)?;
            if name != PROOF {
                inventory.insert(
                    name.clone(),
                    format!("{} {} {name}\n", sha(&buf), buf.len()),
                );
            }
        }
        let manifest = manifest::parse(&fs::read(stage.path().join("plugin.json"))?)?;
        let id = manifest["id"]
            .as_str()
            .filter(|id| super::valid_id(id))
            .context("invalid plugin id")?;
        ensure!(
            manifest["name"].is_string() && manifest["version"].is_string(),
            "missing name/version"
        );
        let signer = verify(&manifest, stage.path(), inventory)?;
        if let Some(native) = manifest.get("native") {
            super::paths(stage.path(), native)?;
        } else {
            ensure!(
                stage.path().join("main.js").is_file()
                    || manifest["effect"].is_object()
                        && stage.path().join("assets/filter.js").is_file(),
                "no executable entry"
            );
        }
        let root = store.join(id).join(&revision);
        fs::create_dir_all(root.parent().unwrap())?;
        if root.is_dir() {
            for f in zip.file_names().filter(|n| !n.ends_with('/')) {
                ensure!(
                    fs::read(root.join(f))? == fs::read(stage.path().join(f))?,
                    "modified installed file"
                );
            }
        } else {
            fs::rename(stage.path(), &root)?;
        }
        Ok(Self {
            manifest,
            revision,
            root,
            signer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn write_package(path: &Path, manifest: &Value) -> Result<()> {
        let mut zip = ZipWriter::new(fs::File::create(path)?);
        zip.start_file("plugin.json", SimpleFileOptions::default())?;
        serde_json::to_writer(&mut zip, manifest)?;
        zip.start_file("main.js", SimpleFileOptions::default())?;
        zip.write_all(b"globalThis.__mbxActivate = ctx => ctx.publish({ready:true});")?;
        zip.finish()?;
        Ok(())
    }

    #[test]
    fn only_mbx_3_can_publish_a_revision() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("input.mbx");
        let store = tmp.path().join("store");
        let mut manifest = json!({
            "id": "lab.version", "name": "Version", "version": "2.0.0", "main": "main.js"
        });
        for api in [
            None,
            Some(json!(1)),
            Some(json!(2)),
            Some(json!(4)),
            Some(json!("3")),
            Some(json!(3.0)),
            Some(json!(true)),
            Some(Value::Null),
        ] {
            if let Some(api) = api {
                manifest["api"] = api;
            }
            write_package(&file, &manifest)?;
            let error = Package::install(&file, &store)
                .err()
                .context("accepted incompatible package")?;
            assert!(error.to_string().contains("MBX 3"), "{error}");
            assert!(fs::read_dir(&store)?.next().is_none());
        }
        manifest["api"] = json!(3);
        write_package(&file, &manifest)?;
        let installed = Package::install(&file, &store)?;
        assert_eq!(installed.manifest, manifest);
        assert!(installed.root.join("main.js").is_file());
        Ok(())
    }

    #[test]
    fn native_paths_require_abi_2_independently_of_package_api() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("native").join(crate::target());
        fs::create_dir_all(&dir)?;
        let library = dir.join(crate::entry());
        fs::File::create(&library)?;
        assert_eq!(crate::paths(tmp.path(), &json!({"abi": 2}))?, [library]);
        for abi in [1, 3] {
            let error = crate::paths(tmp.path(), &json!({"abi": abi})).unwrap_err();
            assert!(error.to_string().contains("native ABI 2"), "{error}");
        }
        Ok(())
    }
}
