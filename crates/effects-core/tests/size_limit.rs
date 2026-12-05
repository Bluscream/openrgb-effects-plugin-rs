//! Project rule: no source file over 1000 lines, in every crate of the workspace and the
//! plugin itself (the C++ oracle harness included).

use std::path::{Path, PathBuf};

const LIMIT: usize = 1000;

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "target" | "vendor" | ".git" | "fixtures") {
                sources(&path, out);
            }
        } else if path
            .extension()
            .is_some_and(|e| ["rs", "cpp", "h"].iter().any(|x| e == *x))
        {
            out.push(path);
        }
    }
}

#[test]
fn no_source_file_exceeds_limit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["crates", "src", "tools"] {
        sources(&root.join(dir), &mut files);
    }
    assert!(
        files.len() > 10,
        "too few sources found under {}",
        root.display()
    );

    let over: Vec<String> = files
        .iter()
        .filter_map(|f| {
            let lines = std::fs::read_to_string(f).ok()?.lines().count();
            (lines > LIMIT).then(|| format!("{} - {lines} lines", f.display()))
        })
        .collect();
    assert!(
        over.is_empty(),
        "files over {LIMIT} lines:\n{}",
        over.join("\n")
    );
}
