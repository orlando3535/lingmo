use std::fs;
use std::path::PathBuf;

use crate::loader::find_package_root;

pub struct ExampleInfo {
    pub name: String,
    pub title: String,
    pub source: String,
}

fn title_from_source(source: &str) -> String {
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("; title:") {
            return rest.trim().to_string();
        }
    }
    "Untitled model".to_string()
}

pub fn examples_dir() -> PathBuf {
    find_package_root().join("examples")
}

pub fn list_examples() -> Vec<ExampleInfo> {
    let dir = examples_dir();
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("ling") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("model")
            .to_string();
        if let Ok(source) = fs::read_to_string(&path) {
            let title = title_from_source(&source);
            out.push(ExampleInfo {
                name,
                title,
                source,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn get_example(name: &str) -> Option<ExampleInfo> {
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    let path = examples_dir().join(format!("{name}.ling"));
    let source = fs::read_to_string(path).ok()?;
    let title = title_from_source(&source);
    Some(ExampleInfo {
        name: name.to_string(),
        title,
        source,
    })
}
