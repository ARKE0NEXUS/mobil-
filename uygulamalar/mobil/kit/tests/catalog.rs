//! Every UI string has exactly one Turkish translation with the same placeholders.
//! `#[path = "../../kit/tests/catalog.rs"] mod catalog;`

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn source_strings(app: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for dir in [app.join("ui"), app.join("../kit")] {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "slint") {
                let text = std::fs::read_to_string(path).unwrap();
                for part in text.split("@tr(\"").skip(1) {
                    found.insert(part.split('"').next().unwrap().to_string());
                }
            }
        }
    }
    found
}

fn parse(catalog: &str) -> BTreeMap<String, String> {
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
    for line in catalog.lines() {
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

fn placeholders(text: &str) -> Vec<&str> {
    let mut found: Vec<&str> = text
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
        .collect();
    found.sort_unstable();
    found
}

/// `app` is the crate's folder, `catalog` the text of its Turkish .po file.
pub fn check(app: &str, catalog: &str) {
    let source = source_strings(Path::new(app));
    let catalog = parse(catalog);
    assert!(source.len() > 40);
    let translated: BTreeSet<String> = catalog.keys().cloned().collect();
    let missing: Vec<_> = source.difference(&translated).collect();
    let unused: Vec<_> = translated.difference(&source).collect();
    assert!(
        missing.is_empty() && unused.is_empty(),
        "missing: {missing:#?}\nunused: {unused:#?}"
    );
    for (id, text) in &catalog {
        assert!(!text.is_empty(), "empty: {id}");
        assert_eq!(placeholders(id), placeholders(text), "placeholders: {id}");
    }
}
