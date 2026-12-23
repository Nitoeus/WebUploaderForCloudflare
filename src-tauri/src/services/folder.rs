use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::wrangler;
use crate::message::Message;
use crate::models::{DeployKind, FolderInfo, Site};

static OUTPUT_DIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[^/#\n]*?"?\bdirectory"?\s*[:=]\s*"(?:\./)?([^"]+)""#).expect("valid pattern")
});

/// Looks inside a project folder to pre-fill the site form. Unreadable parts are left empty.
pub fn inspect(folder: &Path) -> FolderInfo {
    let mut info = FolderInfo::default();
    if let Ok(text) = fs::read_to_string(folder.join("package.json")) {
        info.has_package_json = true;
        let package: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
        if package["scripts"]["build"].is_string() {
            info.build_command = Some("npm run build".into());
        }
    }
    if let Some((_, text)) = wrangler::read_config(folder) {
        info.worker_name = wrangler::config_name(&text);
        info.output_dir = OUTPUT_DIR.captures(&text).map(|c| c[1].to_owned());
    }
    if info.output_dir.is_none() && info.has_package_json {
        info.output_dir = Some("dist".into());
    }
    info
}

/// Things that would make publishing fail or upload the wrong project.
pub fn warnings(info: &FolderInfo, site: &Site) -> Vec<Message> {
    let mut found = vec![];
    if !info.has_package_json && site.build_command.is_some() {
        found.push(Message::new("folder.noPackageJson"));
    }
    if let (DeployKind::Worker, Some(folder_name), Some(site_name)) =
        (site.deploy_kind, &info.worker_name, &site.cf_name)
    {
        if folder_name != site_name {
            found.push(
                Message::new("folder.otherWorker").with("folderName", folder_name).with("siteName", site_name),
            );
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::publish::tests::site;

    #[test]
    fn reads_the_build_script_and_wrangler_config() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("package.json"), r#"{"scripts":{"build":"vite build"}}"#).unwrap();
        let config = "{\n  // comment\n  \"name\": \"demo\",\n  \"assets\": { \"directory\": \"./public\" }\n}";
        fs::write(dir.path().join("wrangler.jsonc"), config).unwrap();
        let info = inspect(dir.path());
        assert_eq!(info.build_command.as_deref(), Some("npm run build"));
        assert_eq!(info.worker_name.as_deref(), Some("demo"));
        assert_eq!(info.output_dir.as_deref(), Some("public"));
    }

    #[test]
    fn handles_a_missing_folder() {
        assert_eq!(inspect(Path::new("no-such-folder-xyz")), FolderInfo::default());
    }

    #[test]
    fn warns_only_about_real_problems() {
        let info = |json, name: Option<&str>| FolderInfo {
            has_package_json: json,
            worker_name: name.map(Into::into),
            ..Default::default()
        };
        assert!(warnings(&info(true, Some("s")), &site()).is_empty());
        assert_eq!(warnings(&info(false, None), &site())[0].key, "folder.noPackageJson");
        assert_eq!(warnings(&info(true, Some("other")), &site())[0].key, "folder.otherWorker");
        let pages = Site { deploy_kind: DeployKind::Pages, ..site() };
        assert!(warnings(&info(true, Some("other")), &pages).is_empty());
    }
}
