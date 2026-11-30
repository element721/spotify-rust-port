use anyhow::{Context, Result, bail};
use reqwest::blocking::Client;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
};

const REPO: &str = "element721/spotify-rust-port";
#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub digest: String,
    pub size: u64,
}
#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    url: String,
    digest: Option<String>,
    size: u64,
}

fn token_entry() -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("dev.olivia.resonance.updates", REPO)?)
}
pub fn save_token(token: &str) -> Result<()> {
    let entry = token_entry()?;
    if token.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    } else {
        entry.set_password(token)?;
        Ok(())
    }
}
fn authenticated(request: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
    match token_entry().and_then(|e| e.get_password().map_err(Into::into)) {
        Ok(token) if !token.is_empty() => request.bearer_auth(token),
        _ => request,
    }
}

pub fn target_asset() -> Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("spotify-rust-port-windows-x86_64.exe"),
        ("linux", "x86_64") => Ok("spotify-rust-port-linux-x86_64"),
        ("macos", "aarch64") => Ok("spotify-rust-port-macos-aarch64"),
        ("macos", "x86_64") => Ok("spotify-rust-port-macos-x86_64"),
        _ => bail!("Automatic updates are not available for this platform"),
    }
}
pub fn check(client: &Client) -> Result<Option<Release>> {
    let response = authenticated(client.get(format!(
        "https://api.github.com/repos/{REPO}/releases/latest"
    )))
    .send()?;
    if response.status().as_u16() == 404 {
        bail!(
            "No accessible release yet. For a private repository, save a release access token below."
        );
    }
    let release: GithubRelease = response.error_for_status()?.json()?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    if !newer(&release.tag_name, env!("CARGO_PKG_VERSION"))? {
        return Ok(None);
    }
    let name = target_asset()?;
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name == name)
        .context("This release has no download for your platform")?;
    let digest = asset
        .digest
        .context("GitHub provided no SHA-256 digest; update rejected")?;
    validate_digest(&digest)?;
    Ok(Some(Release {
        version: release.tag_name,
        url: asset.url,
        digest,
        size: asset.size,
    }))
}
fn newer(tag: &str, current: &str) -> Result<bool> {
    Ok(Version::parse(tag.trim_start_matches('v'))? > Version::parse(current)?)
}
fn validate_digest(digest: &str) -> Result<&str> {
    let hex = digest
        .strip_prefix("sha256:")
        .context("Update requires a SHA-256 digest")?;
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("Invalid release digest");
    }
    Ok(hex)
}
pub fn install(client: &Client, release: &Release) -> Result<PathBuf> {
    let url = url::Url::parse(&release.url)?;
    let expected_prefix = format!("/repos/{REPO}/releases/assets/");
    if url.scheme() != "https"
        || url.host_str() != Some("api.github.com")
        || !url.path().starts_with(&expected_prefix)
    {
        bail!("Unexpected update download URL");
    }
    let expected = validate_digest(&release.digest)?;
    if release.size == 0 || release.size > 200_000_000 {
        bail!("Unexpected update size");
    }
    let executable = std::env::current_exe()?;
    let dir = executable.parent().context("Missing executable folder")?;
    let mut pending = tempfile::NamedTempFile::new_in(dir)
        .context("App folder is not writable. Install the portable build in a writable folder.")?;
    let mut response = authenticated(client.get(&release.url))
        .header(reqwest::header::ACCEPT, "application/octet-stream")
        .timeout(std::time::Duration::from_secs(180))
        .send()?
        .error_for_status()?
        .take(release.size + 1);
    let mut hasher = Sha256::new();
    let mut total = 0;
    let mut buf = [0_u8; 65_536];
    loop {
        let n = response.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hasher.update(&buf[..n]);
        pending.write_all(&buf[..n])?;
    }
    if total != release.size {
        bail!("Update size mismatch; installed app unchanged");
    }
    if format!("{:x}", hasher.finalize()) != expected.to_ascii_lowercase() {
        bail!("Update checksum mismatch; installed app unchanged");
    }
    pending.as_file().sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(pending.path(), fs::Permissions::from_mode(0o755))?;
    }
    // Windows cannot replace a running executable. Keep the old image for rollback.
    let backup = executable.with_extension("previous");
    if backup.exists() {
        fs::remove_file(&backup)
            .context("Previous version is still running. Restart before updating again.")?;
    }
    fs::rename(&executable, &backup)?;
    if let Err(error) = pending.persist(&executable) {
        fs::rename(&backup, &executable).context("Could not restore previous executable")?;
        return Err(error.error.into());
    }
    Ok(executable)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_and_digests_are_checked() {
        assert!(newer("v0.2.0", "0.1.0").unwrap());
        assert!(!newer("v0.1.0", "0.2.0").unwrap());
        assert!(newer("garbage", "0.1.0").is_err());
        assert!(validate_digest("sha256:1234").is_err());
        assert!(validate_digest(&format!("sha256:{}", "a".repeat(64))).is_ok());
    }
}
