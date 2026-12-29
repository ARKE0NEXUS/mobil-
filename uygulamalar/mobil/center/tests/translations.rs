//! Every UI string has exactly one Turkish translation with the same placeholders.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn source_strings() -> BTreeSet<String> {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut found = BTreeSet::new();
    for entry in std::fs::read_dir(ui).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "slint") {
            let text = std::fs::read_to_string(path).unwrap();
            for part in text.split("@tr(\"").skip(1) {
                found.insert(part.split('"').next().unwrap().to_string());
            }
        }
    }
    found
}

fn catalog() -> BTreeMap<String, String> {
    let quoted = |line: &str| {
        line.split_once('"')
            .unwrap()
            .1
            .strip_suffix('"')
            .unwrap()
            .to_string()
    };
    let mut entries = BTreeMap::new();
    let mut id = None;
    for line in include_str!("../lang/tr/LC_MESSAGES/mobil-center.po").lines() {
        if line.starts_with("msgid ") {
            id = Some(quoted(line));
        } else if line.starts_with("msgstr ") {
            let id = id.take().expect("msgstr without msgid");
            assert!(
                entries.insert(id.clone(), quoted(line)).is_none(),
                "twice: {id}"
            );
        }
    }
    entries.remove("");
    entries
}

#[test]
fn turkish_catalog_is_complete() {
    let source = source_strings();
    let catalog = catalog();
    assert!(source.len() > 50);
    let translated: BTreeSet<String> = catalog.keys().cloned().collect();
    assert_eq!(
        source.difference(&translated).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "missing"
    );
    assert_eq!(
        translated.difference(&source).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "unused"
    );
    for (id, text) in &catalog {
        assert!(!text.is_empty(), "empty: {id}");
        assert_eq!(
            id.matches("{}").count(),
            text.matches("{}").count(),
            "placeholders: {id}"
        );
    }
}
