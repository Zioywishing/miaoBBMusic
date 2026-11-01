use crate::host::HostError;
use miaobb_plugin_packages::registry::Subscription;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::AsyncWriteExt;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Candidate {
    pub version: String,
    pub name: String,
    pub url: String,
    pub size: u64,
}
fn error(e: impl std::fmt::Display) -> HostError {
    HostError::Storage(format!("PLUGIN_RELEASE: {e}"))
}

pub(crate) async fn find(
    client: &reqwest::Client,
    source: &Subscription,
    platform: &str,
) -> Result<Option<Candidate>, HostError> {
    for part in [&source.owner, &source.repository] {
        if part.is_empty()
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        {
            return Err(HostError::InvalidPayload);
        }
    }
    let releases: Vec<Release> = client
        .get(format!(
            "https://api.github.com/repos/{}/{}/releases?per_page=100",
            source.owner, source.repository
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(error)?
        .error_for_status()
        .map_err(error)?
        .json()
        .await
        .map_err(error)?;
    let mut choices = Vec::new();
    for release in releases {
        if release.draft || release.prerelease && !source.include_prerelease {
            continue;
        }
        let version = release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name);
        if source.pinned_version.as_ref().is_some_and(|v| v != version) {
            continue;
        }
        let Ok(parsed) = semver::Version::parse(version) else {
            continue;
        };
        let suffix = format!("-{platform}.mbplugin");
        // A platform-specific asset takes precedence over the universal UI
        // package from the same release. Ambiguity within a target is an error.
        let mut assets=release.assets.iter().filter(|asset|asset.name.ends_with(&suffix)).collect::<Vec<_>>();
        if assets.is_empty() {assets=release.assets.iter().filter(|asset|asset.name.ends_with("-universal.mbplugin")).collect();}
        if assets.len()>1 {return Err(error("multiple plugin assets for one target"));}
        if let Some(asset)=assets.first() {
            choices.push((
                parsed,
                Candidate {
                    version: version.to_owned(),
                    name: asset.name.clone(),
                    url: asset.browser_download_url.clone(),
                    size: asset.size,
                },
            ));
        }
    }
    choices.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(choices.into_iter().next().map(|(_, candidate)| candidate))
}

pub(crate) async fn download(
    client: &reqwest::Client,
    candidate: &Candidate,
    destination: &Path,
) -> Result<(), HostError> {
    let mut response = client
        .get(&candidate.url)
        .send()
        .await
        .map_err(error)?
        .error_for_status()
        .map_err(error)?;
    let mut output = tokio::fs::File::create(destination).await.map_err(error)?;
    while let Some(bytes) = response.chunk().await.map_err(error)? {
        output.write_all(&bytes).await.map_err(error)?;
    }
    output.flush().await.map_err(error)?;
    Ok(())
}
