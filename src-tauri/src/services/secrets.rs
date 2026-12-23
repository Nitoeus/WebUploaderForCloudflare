//! The API token on disk, encrypted with Windows DPAPI for the current user.

use std::fs;
use std::io;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

const FILE: &str = "api-token.bin";

pub fn load(dir: &Path) -> Option<String> {
    let encrypted = fs::read(dir.join(FILE)).ok()?;
    String::from_utf8(unprotect(&encrypted).ok()?).ok()
}

pub fn save(dir: &Path, token: &str) -> io::Result<()> {
    let encrypted = protect(token.as_bytes()).map_err(io::Error::other)?;
    fs::write(dir.join(FILE), encrypted)
}

pub fn clear(dir: &Path) -> io::Result<()> {
    match fs::remove_file(dir.join(FILE)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn protect(plain: &[u8]) -> windows::core::Result<Vec<u8>> {
    let input = blob(plain);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `input` points at `plain` for the whole call; Windows only reads it.
    unsafe {
        CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        Ok(take(output))
    }
}

fn unprotect(encrypted: &[u8]) -> windows::core::Result<Vec<u8>> {
    let input = blob(encrypted);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `protect`.
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        Ok(take(output))
    }
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
}

/// Copies a buffer allocated by DPAPI and frees it.
///
/// # Safety
/// `blob` must come from a successful DPAPI call and must not be used afterwards.
unsafe fn take(blob: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let bytes = std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(blob.pbData.cast())));
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_the_token_encrypted_and_clears_it() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), "secret-token").unwrap();
        let raw = fs::read(dir.path().join(FILE)).unwrap();
        assert!(!raw.windows(12).any(|w| w == b"secret-token"));
        assert_eq!(load(dir.path()).as_deref(), Some("secret-token"));
        clear(dir.path()).unwrap();
        clear(dir.path()).unwrap();
        assert_eq!(load(dir.path()), None);
    }
}
