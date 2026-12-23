use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;
use serde_json::json;

use crate::message::Message;
use crate::models::{DeployKind, Site};

const CONFIG_FILES: [&str; 3] = ["wrangler.jsonc", "wrangler.json", "wrangler.toml"];
const NETWORK_ERRORS: [&str; 4] = ["enotfound", "fetch failed", "econnreset", "etimedout"];

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*\{?\s*"?name"?\s*[:=]\s*"([^"]+)""#).expect("valid pattern"));
static ACCOUNT_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[0-9a-f]{32}\b").expect("valid pattern"));

/// Lowercase letters, digits and dashes. Also keeps the shell command safe.
pub fn is_valid_name(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && !name.starts_with('-')
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether a folder or branch name can be placed inside a quoted shell argument.
pub fn is_safe_argument(text: &str) -> bool {
    !text.ends_with('\\') && !text.chars().any(|c| c.is_control() || "\"%<>|&^!".contains(c))
}

/// The first wrangler config in the folder: its file name and text.
pub fn read_config(folder: &Path) -> Option<(&'static str, String)> {
    CONFIG_FILES
        .into_iter()
        .find(|file| folder.join(file).is_file())
        .map(|file| (file, fs::read_to_string(folder.join(file)).unwrap_or_default()))
}

pub fn config_name(text: &str) -> Option<String> {
    NAME.captures(text).map(|c| c[1].to_owned())
}

/// Makes sure the folder has a config, so wrangler never starts its interactive setup.
/// Returns a note for the log when there is something to tell.
pub fn ensure_config(folder: &Path, site: &Site, account: Option<&str>, today: NaiveDate) -> io::Result<Option<Message>> {
    let name = site.cf_name.as_deref().unwrap_or_default();
    if let Some((file, text)) = read_config(folder) {
        return Ok(config_name(&text).filter(|existing| existing != name).map(|existing| {
            Message::new("log.configOtherName").with("file", file).with("existing", existing).with("name", name)
        }));
    }
    let file = CONFIG_FILES[0];
    fs::write(folder.join(file), new_config(site, account, today))?;
    Ok(Some(
        Message::new("log.configCreated").with("file", file).with("name", name).with("dir", site.output_dir()),
    ))
}

fn new_config(site: &Site, account: Option<&str>, today: NaiveDate) -> String {
    let dir = site.output_dir().replace('\\', "/");
    let dir = dir.trim_start_matches("./").trim_start_matches('/');
    let mut config = json!({
        "name": site.cf_name,
        "compatibility_date": today.to_string(),
        "assets": { "directory": format!("./{dir}") },
    });
    if let Some(account) = account {
        config["account_id"] = json!(account);
    }
    format!("// Created by Web Uploader for Cloudflare: serves the built site as static files.\n{config:#}\n")
}

/// Reads `wrangler whoami` output. `None` means the token works and can reach the account.
pub fn whoami_problem(code: i32, output: &str, account: Option<&str>) -> Option<Message> {
    let text = output.to_lowercase();
    // After success such words are only warnings, e.g. from npm or the update check.
    if code != 0 && NETWORK_ERRORS.iter().any(|e| text.contains(e)) {
        return Some(Message::new("publish.offline"));
    }
    if code != 0 || ["not authenticated", "code: 9109", "code: 10000"].iter().any(|e| text.contains(e)) {
        return Some(Message::new("publish.badToken"));
    }
    let listed: HashSet<&str> = ACCOUNT_ID.find_iter(output).map(|m| m.as_str()).collect();
    let account = account.filter(|id| !listed.is_empty() && !listed.contains(id))?;
    Some(Message::new("publish.accountUnreachable").with("account", account))
}

pub fn missing_permission(kind: DeployKind, account: &str) -> Message {
    let key = match kind {
        DeployKind::Pages => "publish.noPagesPermission",
        _ => "publish.noWorkerPermission",
    };
    Message::new(key).with("account", account)
}

/// Turns raw build output into a short explanation.
pub fn explain_build(output: &str) -> Message {
    let text = output.to_lowercase();
    Message::new(if text.contains("error ts") {
        "publish.typescript"
    } else if text.contains("missing script") {
        "publish.missingScript"
    } else if text.contains("could not resolve")
        || text.contains("cannot find module")
        || text.contains("is not recognized")
    {
        "publish.missingPackage"
    } else {
        "publish.seeLog"
    })
}

/// Turns raw deploy output into a short explanation.
pub fn explain_deploy(output: &str, kind: DeployKind, account: &str) -> Message {
    let text = output.to_lowercase();
    if ["no access to the specified resource", "forbidden", "code: 10000"].iter().any(|e| text.contains(e)) {
        return missing_permission(kind, account);
    }
    Message::new(if text.contains("authentication error") || text.contains("unauthorized") {
        "publish.badToken"
    } else if NETWORK_ERRORS.iter().any(|e| text.contains(e)) {
        "publish.offline"
    } else {
        "publish.seeLog"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::publish::tests::site;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
    }

    #[test]
    fn validates_names_and_paths() {
        assert!(is_valid_name("my-site-1"));
        for bad in ["", "-a", "A", "a b", "a\" & del x", &"a".repeat(64)] {
            assert!(!is_valid_name(bad), "{bad}");
        }
        assert!(is_safe_argument("build/client files"));
        assert!(!is_safe_argument("dist\" & del x"));
        assert!(!is_safe_argument("%PATH%"));
    }

    #[test]
    fn writes_a_config_that_can_be_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let site = Site { output_dir: Some(r".\build\web".into()), ..site() };
        let note = ensure_config(dir.path(), &site, Some("A"), today()).unwrap().unwrap();
        assert_eq!(note.key, "log.configCreated");
        let (_, text) = read_config(dir.path()).unwrap();
        assert_eq!(config_name(&text).as_deref(), Some("s"));
        assert!(text.contains(r#""directory": "./build/web""#), "{text}");
        assert!(text.contains(r#""account_id": "A""#));
        assert!(text.contains(r#""compatibility_date": "2026-12-01""#));
        assert_eq!(ensure_config(dir.path(), &site, None, today()).unwrap(), None);
    }

    #[test]
    fn keeps_an_existing_config_and_notes_a_different_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wrangler.toml");
        fs::write(&path, "name = \"other\"\n").unwrap();
        let note = ensure_config(dir.path(), &site(), None, today()).unwrap().unwrap();
        assert_eq!(note.params["existing"], "other");
        assert_eq!(fs::read_to_string(path).unwrap(), "name = \"other\"\n");
    }

    #[test]
    fn reads_whoami() {
        let id = "0123456789abcdef0123456789abcdef";
        let other = "ffffffffffffffffffffffffffffffff";
        assert_eq!(whoami_problem(0, id, Some(id)), None);
        assert_eq!(whoami_problem(0, "", Some(id)), None);
        assert_eq!(whoami_problem(0, "npm warn invalid config\nfetch failed\nYou are logged in", None), None);
        assert_eq!(whoami_problem(0, "You are not authenticated.", None).unwrap().key, "publish.badToken");
        assert_eq!(whoami_problem(0, id, Some(other)).unwrap().key, "publish.accountUnreachable");
        assert_eq!(whoami_problem(1, "", None).unwrap().key, "publish.badToken");
        assert_eq!(whoami_problem(1, "getaddrinfo ENOTFOUND", None).unwrap().key, "publish.offline");
    }

    #[test]
    fn explains_common_failures() {
        assert_eq!(explain_build("a.ts(1,1): error TS2322: x").key, "publish.typescript");
        assert_eq!(explain_build("something odd").key, "publish.seeLog");
        let deploy = |text| explain_deploy(text, DeployKind::Pages, "A").key;
        assert_eq!(deploy("No access to the specified resource."), "publish.noPagesPermission");
        assert_eq!(deploy("Authentication error [code: 10000]"), "publish.noPagesPermission");
        assert_eq!(deploy("getaddrinfo ENOTFOUND api.cloudflare.com"), "publish.offline");
    }
}
