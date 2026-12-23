//! Looks for a newer release on GitHub and, only when asked, downloads and verifies its installer.
//!
//! The redirect of `releases/latest` is read instead of the GitHub API, whose limit is shared per IP address.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use reqwest::{header, redirect, Client};
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

use crate::message::{Message, Result};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/Nitoeus/WebUploaderForCloudflare/releases";
const MAX_SUMS: usize = 64 * 1024;
const MAX_SETUP: usize = 100 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Without any new data for this long, a download has failed.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// Only `1.2.3`; tags of test releases do not count as updates.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| part.parse::<u32>().ok());
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

fn failed(detail: impl ToString) -> Message {
    Message::new("update.failed").with("detail", detail)
}

fn client(redirects: redirect::Policy) -> Result<Client> {
    let builder = Client::builder().https_only(cfg!(not(test))).redirect(redirects);
    builder.connect_timeout(CONNECT_TIMEOUT).read_timeout(READ_TIMEOUT).build().map_err(failed)
}

/// The newest release, when it is newer than this program.
pub async fn check() -> Result<Option<Version>> {
    let request = client(redirect::Policy::none())?.get(format!("{RELEASES}/latest"));
    let response = request.send().await.map_err(failed)?;
    if !response.status().is_redirection() && response.status().as_u16() != 404 {
        return Err(failed(response.status()));
    }
    let target = response.headers().get(header::LOCATION).and_then(|value| value.to_str().ok());
    Ok(target.and_then(tag_version).filter(|version| Some(*version) > Version::parse(CURRENT)))
}

fn tag_version(location: &str) -> Option<Version> {
    let (_, tag) = location.split_once("/releases/tag/")?;
    Version::parse(tag.strip_prefix('v').unwrap_or(tag))
}

pub fn page(version: Version) -> String {
    format!("{RELEASES}/tag/v{version}")
}

fn folder() -> PathBuf {
    std::env::temp_dir().join("Web-Uploader-Update")
}

/// Removes the installer of an earlier update.
pub fn clean_up() {
    let _ = fs::remove_dir_all(folder());
}

/// Only an installed copy can update itself; for a portable one the download page is opened.
pub fn can_install() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").exists())
}

/// Downloads the installer and returns its path once its checksum is right.
pub async fn download(version: Version, progress: impl FnMut(u64, u64)) -> Result<PathBuf> {
    let client = client(redirect::Policy::default())?;
    let base = format!("{RELEASES}/download/v{version}");
    let name = format!("Web-Uploader-for-Cloudflare-Setup-{version}.exe");
    let sums = fetch(&client, &format!("{base}/SHA256SUMS.txt"), MAX_SUMS, |_, _| {}).await?;
    let setup = fetch(&client, &format!("{base}/{name}"), MAX_SETUP, progress).await?;
    verify(&String::from_utf8_lossy(&sums), &name, &setup)?;
    fs::create_dir_all(folder()).map_err(failed)?;
    let path = folder().join(name);
    fs::write(&path, setup).map_err(failed)?;
    Ok(path)
}

/// `progress` gets the bytes so far and the announced size (0 if unknown).
async fn fetch(client: &Client, url: &str, most: usize, mut progress: impl FnMut(u64, u64)) -> Result<Vec<u8>> {
    let response = client.get(url).send().await.and_then(|response| response.error_for_status());
    let mut response = response.map_err(|error| failed(error.without_url()))?;
    let total = response.content_length().unwrap_or(0);
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await.map_err(|error| failed(error.without_url()))? {
        body.extend_from_slice(&part);
        if body.len() > most {
            return Err(Message::new("update.tooBig"));
        }
        progress(body.len() as u64, total);
    }
    Ok(body)
}

/// Does the line of `name` in `SHA256SUMS.txt` fit `data`?
fn verify(sums: &str, name: &str, data: &[u8]) -> Result<()> {
    let wanted = sums
        .lines()
        .filter_map(|line| line.trim().split_once("  "))
        .find(|(_, file)| *file == name)
        .map(|(hash, _)| hash)
        .ok_or_else(|| Message::new("update.noChecksum"))?;
    if sha256(data)?.eq_ignore_ascii_case(wanted) {
        Ok(())
    } else {
        Err(Message::new("update.badChecksum"))
    }
}

fn sha256(data: &[u8]) -> Result<String> {
    let mut hash = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.ok().map_err(failed)?;
    Ok(hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Starts the installer, which opens the program again when it is done. The program must close now.
pub fn install(setup: &Path) -> Result<()> {
    let args = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"];
    Command::new(setup).args(args).spawn().map(drop).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::test_server::serve;

    #[test]
    fn versions_compare_as_numbers() {
        let version = |text| Version::parse(text).unwrap();
        assert!(version("1.10.0") > version("1.9.9"));
        assert_eq!(version("1.1.0").to_string(), "1.1.0");
        for odd in ["", "1.2", "1.2.3.4", "1.2.3-beta", "../1.2.3"] {
            assert_eq!(Version::parse(odd), None, "{odd}");
        }
        assert!(Version::parse(CURRENT).is_some());
    }

    #[test]
    fn reads_the_tag_from_the_redirect() {
        assert_eq!(tag_version("https://github.com/a/b/releases/tag/v1.2.0"), Version::parse("1.2.0"));
        // Without a release GitHub redirects to the list.
        assert_eq!(tag_version("https://github.com/a/b/releases"), None);
    }

    #[test]
    fn only_the_right_file_passes() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let sums = format!("{hash}  a.exe\r\n{hash}  b.exe\r\n");
        assert!(verify(&sums, "a.exe", b"abc").is_ok());
        assert_eq!(verify(&sums, "a.exe", b"abd").unwrap_err().key, "update.badChecksum");
        assert_eq!(verify(&sums, "c.exe", b"abc").unwrap_err().key, "update.noChecksum");
    }

    #[tokio::test]
    async fn downloads_with_progress_and_a_limit() {
        let base = serve(vec![("/file", 200, "abcdef".into())]).await;
        let client = client(redirect::Policy::default()).unwrap();
        let mut last = (0, 0);
        let body = fetch(&client, &format!("{base}/file"), 6, |done, total| last = (done, total)).await.unwrap();
        assert_eq!((body.as_slice(), last), (b"abcdef".as_slice(), (6, 6)));
        let limited = fetch(&client, &format!("{base}/file"), 5, |_, _| {}).await;
        assert_eq!(limited.unwrap_err().key, "update.tooBig");
        assert_eq!(fetch(&client, &format!("{base}/none"), 5, |_, _| {}).await.unwrap_err().key, "update.failed");
    }
}
