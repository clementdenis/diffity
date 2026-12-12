//! The fork's MCP tools, dispatched from upstream's `agents::tools::call` for tool names it does not know. Their
//! schemas live in `bin/diffity-mcp/fork_tools.rs`; read-only ones are listed in `agents::policy::READ_TOOLS`.

use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::agents::backend::ReviewBackend;
use crate::agents::tools::Binding;
use crate::annotations;
use crate::classify::{self, Class, FileClass};
use crate::core::{AppError, Result};

#[derive(Deserialize, Default)]
struct ClassesArgs {
    #[serde(default)]
    files: Vec<String>,
}

/// Fork tools whose call changes what the open view shows, so the app tells the view to refresh.
pub fn changes_view(tool: &str) -> bool {
    annotations::tools::changes_view(tool)
}

pub async fn call(backend: &dyn ReviewBackend, b: &Binding, tool: &str, raw: Value) -> Result<Value> {
    match tool {
        t if annotations::tools::TOOLS.contains(&t) => annotations::tools::call(backend, b, t, raw).await,
        "get_file_classes" => {
            let a: ClassesArgs = if raw.is_null() {
                ClassesArgs::default()
            } else {
                serde_json::from_value(raw).map_err(|e| AppError::invalid(format!("invalid arguments: {e}")))?
            };
            let (repo, r#ref) = (b.repo_path.clone(), b.r#ref.clone());
            let files = tokio::task::spawn_blocking(move || classify::classify_view(Path::new(&repo), &r#ref))
                .await
                .map_err(|e| AppError::internal(e.to_string()))??;
            let wanted = |f: &FileClass| {
                (b.paths.is_empty() || b.paths.contains(&f.path))
                    && (a.files.is_empty() || a.files.iter().any(|p| p.trim().trim_start_matches("./") == f.path))
            };
            let files: Vec<FileClass> = files.into_iter().filter(wanted).collect();
            Ok(Value::String(format_classes(&b.r#ref, &files)))
        }
        other => Err(AppError::not_found(format!("unknown tool `{other}`"))),
    }
}

/// One line per file in review order (what to read first), with the class, any mechanical edit, the reason and
/// a test's subject.
fn format_classes(r#ref: &str, files: &[FileClass]) -> String {
    let mut sorted: Vec<&FileClass> = files.iter().collect();
    sorted.sort_by_key(|f| (f.mechanical.is_some(), rank(f.class), f.path.clone()));
    let mut out = format!(
        "File classes for `{ref}` ({} files), in review order. Skim classes (lockfile, generated, vendored, binary) and \
         mechanical edits (whitespace, reformat, rename, mode) rarely need line-by-line reading.\n\n",
        files.len()
    );
    for f in sorted {
        out.push_str(&format!("{}  [{}", f.path, f.class.name()));
        if let Some(m) = f.mechanical {
            out.push_str(&format!(", mechanical: {}", m.name()));
        }
        out.push_str(&format!("]  {}", f.reason));
        if let Some(subject) = &f.pairs_with {
            out.push_str(&format!("; tests {subject}"));
        }
        out.push('\n');
    }
    out
}

/// Read → build & config → dependencies → docs → skim, as the UI orders files.
fn rank(class: Class) -> u8 {
    match class {
        Class::Source | Class::Test | Class::Migration => 0,
        Class::Ci | Class::Build | Class::Config => 1,
        Class::Manifest => 2,
        Class::Docs => 3,
        Class::Lockfile | Class::Generated | Class::Vendored | Class::Binary => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::Mechanical;

    fn fc(path: &str, class: Class, mechanical: Option<Mechanical>) -> FileClass {
        FileClass { path: path.into(), class, mechanical, reason: "r".into(), rule: "x".into(), pairs_with: None }
    }

    #[test]
    fn lists_files_in_review_order() {
        let text = format_classes(
            "work",
            &[
                fc("Cargo.lock", Class::Lockfile, None),
                fc("src/b.rs", Class::Source, Some(Mechanical::Whitespace)),
                fc("README.md", Class::Docs, None),
                fc("src/a.rs", Class::Source, None),
            ],
        );
        let order: Vec<&str> = text.lines().skip(2).map(|l| l.split("  ").next().unwrap()).collect();
        assert_eq!(order, ["src/a.rs", "README.md", "Cargo.lock", "src/b.rs"]);
        assert!(text.contains("src/b.rs  [source, mechanical: whitespace]"));
    }
}
