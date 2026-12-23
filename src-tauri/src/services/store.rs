use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use crate::models::AppData;

const FILE: &str = "sites.json";

/// Reads the site list and settings. A missing file gives the defaults, a broken one is kept as
/// `.bak`. A file that exists but cannot be read is an error, so it is never overwritten.
pub fn load(dir: &Path) -> io::Result<AppData> {
    let file = dir.join(FILE);
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(AppData::default()),
        Err(e) => return Err(e),
    };
    // Some editors put a byte order mark at the start.
    let json = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    if let Ok(data) = serde_json::from_slice(json) {
        return Ok(data);
    }
    fs::rename(&file, dir.join(format!("{FILE}.bak")))?;
    Ok(AppData::default())
}

/// Writes atomically: a temporary file first, then a rename over the old one.
pub fn save(dir: &Path, data: &AppData) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    let mut file = File::create(&tmp)?;
    file.write_all(serde_json::to_string_pretty(data)?.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, dir.join(FILE))
}

/// First run only: copies the site list of the older SiteDeck app. The original is not touched.
pub fn import_legacy(legacy: &Path, dir: &Path) {
    let source = legacy.join(FILE);
    if dir.join(FILE).exists() || !source.is_file() {
        return;
    }
    if fs::create_dir_all(dir).is_ok() {
        let _ = fs::copy(source, dir.join(FILE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Settings;
    use tempfile::tempdir;

    const LEGACY: &str = r#"{"sites":[{"id":"s","name":"example.com","domains":["example.com"],
        "deployKind":"worker","cfName":"demo","checkPaths":["/"],
        "lastPublishAt":"2026-12-03T10:00:00.000Z"}],
        "settings":{"checkIntervalMin":15,"theme":"dark","accountId":"acc"}}"#;

    #[test]
    fn starts_empty_with_default_settings() {
        let dir = tempdir().unwrap();
        assert_eq!(load(dir.path()).unwrap(), AppData { sites: vec![], settings: Settings::default() });
    }

    #[test]
    fn imports_and_round_trips_the_legacy_format() {
        let (old, new) = (tempdir().unwrap(), tempdir().unwrap());
        fs::write(old.path().join(FILE), LEGACY).unwrap();
        import_legacy(old.path(), new.path());
        let data = load(new.path()).unwrap();
        assert_eq!(data.sites[0].cf_name.as_deref(), Some("demo"));
        assert!(data.sites[0].last_publish_at.is_some());
        assert_eq!(data.settings.check_interval_min, 15);
        save(new.path(), &data).unwrap();
        assert_eq!(load(new.path()).unwrap(), data);
    }

    #[test]
    fn import_never_replaces_existing_data() {
        let (old, new) = (tempdir().unwrap(), tempdir().unwrap());
        fs::write(old.path().join(FILE), LEGACY).unwrap();
        save(new.path(), &AppData::default()).unwrap();
        import_legacy(old.path(), new.path());
        assert!(load(new.path()).unwrap().sites.is_empty());
    }

    #[test]
    fn keeps_a_broken_file_as_backup() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(FILE), "{broken").unwrap();
        assert!(load(dir.path()).unwrap().sites.is_empty());
        assert!(dir.path().join("sites.json.bak").exists());
    }

    #[test]
    fn accepts_a_byte_order_mark() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(FILE), format!("\u{feff}{LEGACY}")).unwrap();
        assert_eq!(load(dir.path()).unwrap().sites.len(), 1);
    }

    #[test]
    fn a_locked_file_is_an_error_and_not_an_empty_list() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(FILE), LEGACY).unwrap();
        let lock = File::options().read(true).share_mode(0).open(dir.path().join(FILE)).unwrap();
        assert!(load(dir.path()).is_err());
        drop(lock);
        assert_eq!(load(dir.path()).unwrap().sites.len(), 1);
    }
}
