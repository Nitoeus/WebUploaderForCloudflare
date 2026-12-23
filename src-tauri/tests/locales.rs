//! Every message used by the backend or the interface must exist in every language.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

type Table = BTreeMap<String, String>;

fn ui() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("ui")
}

fn table(language: &str) -> Table {
    let path = ui().join("locales").join(format!("{language}.json"));
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn read_sources(dir: &Path, extension: &str, text: &mut String) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            read_sources(&path, extension, text);
        } else if path.extension().is_some_and(|e| e == extension) {
            text.push_str(&fs::read_to_string(path).unwrap());
        }
    }
}

#[test]
fn languages_have_the_same_messages_and_placeholders() {
    let placeholder = Regex::new(r"\{\w+\}").unwrap();
    let shape = |table: Table| -> BTreeMap<String, BTreeSet<String>> {
        let names = |text: &str| placeholder.find_iter(text).map(|m| m.as_str().to_owned()).collect();
        table.iter().map(|(key, text)| (key.clone(), names(text))).collect()
    };
    assert_eq!(shape(table("en")), shape(table("tr")));
}

#[test]
fn every_used_message_exists() {
    let mut text = String::new();
    read_sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), "rs", &mut text);
    read_sources(&ui().join("js"), "js", &mut text);
    let known = table("en");
    let groups: BTreeSet<&str> = known.keys().filter_map(|key| key.split('.').next()).collect();
    let quoted = Regex::new(r#"["']([a-z]+)\.([a-zA-Z]+)["']"#).unwrap();
    let missing: BTreeSet<String> = quoted
        .captures_iter(&text)
        .filter(|c| groups.contains(&c[1]))
        .map(|c| format!("{}.{}", &c[1], &c[2]))
        .filter(|key| !known.contains_key(key))
        .collect();
    assert!(missing.is_empty(), "missing messages: {missing:?}");
}
