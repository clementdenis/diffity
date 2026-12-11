//! Fork: the MCP tools that let an agent drive the reviewer's view. `open_view` and `focus` answer
//! `{ ref, message }` so the terminal sidecar can bring the app to that view; the others answer text.

use serde::Deserialize;
use serde_json::{json, Value};

use super::{LineRange, Marker, MarkerKind, NewMarker, Scope, DEFAULT_SET};
use crate::agents::backend::ReviewBackend;
use crate::agents::tools::Binding;
use crate::classify::Class;
use crate::core::store::{now, Store};
use crate::core::types::{DiffResult, Side};
use crate::core::{AppError, Result};

/// The most markers one call may place, and the longest marker text: markers point, comments explain.
const MAX_MARKERS: usize = 40;
const MAX_TEXT: usize = 400;

pub const TOOLS: &[&str] = &["open_view", "focus", "annotate", "clear_annotations", "list_annotations"];

/// Tools whose call changes what the open view shows, so the app refreshes it.
pub fn changes_view(tool: &str) -> bool {
    matches!(tool, "open_view" | "focus" | "annotate" | "clear_annotations")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lines {
    file: String,
    line: u32,
    #[serde(alias = "end_line")]
    end_line: Option<u32>,
    side: Option<Side>,
}

#[derive(Deserialize)]
struct HunkArg {
    file: String,
    side: Option<Side>,
    start: u32,
    end: u32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct OpenArgs {
    files: Vec<String>,
    hunks: Vec<HunkArg>,
    classes: Vec<String>,
    note: Option<String>,
    focus: Option<Lines>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarkerArg {
    #[serde(flatten)]
    at: Lines,
    kind: Option<MarkerKind>,
    text: String,
}

#[derive(Deserialize)]
struct AnnotateArgs {
    set: Option<String>,
    markers: Vec<MarkerArg>,
    #[serde(default)]
    replace: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SetArgs {
    set: Option<String>,
}

fn args<T: for<'de> Deserialize<'de> + Default>(raw: Value) -> Result<T> {
    if raw.is_null() {
        return Ok(T::default());
    }
    serde_json::from_value(raw).map_err(|e| AppError::invalid(format!("invalid arguments: {e}")))
}

fn clean(path: &str) -> String {
    path.trim().trim_start_matches("./").to_string()
}

fn set_name(set: Option<String>) -> String {
    set.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_SET.to_string())
}

/// The diff's path for `file` (a renamed file may be named by its old path), or an error naming the problem.
fn diff_path(diff: &DiffResult, file: &str) -> Result<String> {
    let file = clean(file);
    diff.files
        .iter()
        .find(|f| f.path == file || f.old_path.as_deref() == Some(file.as_str()))
        .map(|f| f.path.clone())
        .ok_or_else(|| AppError::invalid(format!("`{file}` is not in the diff. Call get_diff with summary: true for the file list")))
}

/// Checks a line range against the file's length on its side.
async fn check_lines(backend: &dyn ReviewBackend, b: &Binding, diff: &DiffResult, at: &Lines) -> Result<(String, Side, u32, u32)> {
    let path = diff_path(diff, &at.file)?;
    let side = at.side.unwrap_or_default();
    let end = at.end_line.unwrap_or(at.line).max(at.line);
    if at.line == 0 {
        return Err(AppError::invalid(format!("`{path}`: lines start at 1")));
    }
    let old_path = diff.files.iter().find(|f| f.path == path).and_then(|f| f.old_path.clone());
    let count = backend.side_line_count(&b.repo_path, &b.r#ref, &path, old_path.as_deref(), side).await?;
    match count {
        None => Err(AppError::invalid(format!("`{path}` has no {} side", side_label(side)))),
        Some(n) if end > n => Err(AppError::invalid(format!("`{path}` has {n} lines on the {} side, not {end}", side_label(side)))),
        Some(_) => Ok((path, side, at.line, end)),
    }
}

fn side_label(side: Side) -> &'static str {
    match side {
        Side::Old => "old",
        Side::New => "new",
    }
}

fn store(backend: &dyn ReviewBackend) -> Result<std::sync::Arc<Store>> {
    backend.fork_store().ok_or_else(|| AppError::internal("this backend keeps no view state"))
}

pub async fn call(backend: &dyn ReviewBackend, b: &Binding, tool: &str, raw: Value) -> Result<Value> {
    let store = store(backend)?;
    match tool {
        "open_view" => {
            let a: OpenArgs = args(raw)?;
            let diff = backend.diff(&b.repo_path, &b.r#ref).await?;
            let files = a.files.iter().map(|f| diff_path(&diff, f)).collect::<Result<Vec<_>>>()?;
            let mut hunks = Vec::new();
            for h in &a.hunks {
                let at = Lines { file: h.file.clone(), line: h.start, end_line: Some(h.end), side: h.side };
                let (file, side, start, end) = check_lines(backend, b, &diff, &at).await?;
                hunks.push(LineRange { file, side, start, end });
            }
            let classes = a
                .classes
                .iter()
                .map(|c| {
                    Class::parse(c).map(|c| c.name().to_string()).ok_or_else(|| {
                        let names: Vec<&str> = Class::ALL.iter().map(|c| c.name()).collect();
                        AppError::invalid(format!("unknown class `{c}`; use {}", names.join(", ")))
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let scoped = !(files.is_empty() && hunks.is_empty() && classes.is_empty());
            let scope = scoped.then(|| Scope {
                files: files.clone(),
                hunks: hunks.clone(),
                classes: classes.clone(),
                note: a.note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()),
                agent_name: b.agent_name.clone(),
                created_at: now(),
            });
            super::set_scope(&store, &b.session_id, scope.as_ref())?;
            if let Some(focus) = &a.focus {
                let (file, side, line, end) = check_lines(backend, b, &diff, focus).await?;
                super::set_focus(&store, &b.session_id, &file, side, line, Some(end))?;
            }
            let message = if scoped {
                let mut parts = Vec::new();
                let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
                if !files.is_empty() {
                    parts.push(count(files.len(), "file"));
                }
                if !hunks.is_empty() {
                    parts.push(count(hunks.len(), "hunk"));
                }
                if !classes.is_empty() {
                    parts.push(format!("classes {}", classes.join(", ")));
                }
                format!("The view of `{}` now shows only {}. The reviewer sees a banner and can clear it.", b.r#ref, parts.join(" and "))
            } else {
                format!("The view of `{}` shows the whole diff.", b.r#ref)
            };
            Ok(json!({ "ref": b.r#ref, "message": message }))
        }
        "focus" => {
            let a: Lines = serde_json::from_value(raw).map_err(|e| AppError::invalid(format!("invalid arguments: {e}")))?;
            let diff = backend.diff(&b.repo_path, &b.r#ref).await?;
            let (file, side, line, end) = check_lines(backend, b, &diff, &a).await?;
            super::set_focus(&store, &b.session_id, &file, side, line, Some(end))?;
            Ok(json!({ "ref": b.r#ref, "message": format!("Scrolled the view to {file}:{line}.") }))
        }
        "annotate" => {
            let a: AnnotateArgs = serde_json::from_value(raw).map_err(|e| AppError::invalid(format!("invalid arguments: {e}")))?;
            if a.markers.is_empty() {
                return Err(AppError::invalid("markers is empty"));
            }
            if a.markers.len() > MAX_MARKERS {
                return Err(AppError::invalid(format!("at most {MAX_MARKERS} markers per call; keep the walk to what matters")));
            }
            let diff = backend.diff(&b.repo_path, &b.r#ref).await?;
            let mut markers = Vec::new();
            for m in &a.markers {
                let text = m.text.trim();
                if text.is_empty() {
                    return Err(AppError::invalid("every marker needs text"));
                }
                if text.chars().count() > MAX_TEXT {
                    return Err(AppError::invalid(format!("marker text is over {MAX_TEXT} characters; a marker points, a comment explains")));
                }
                let (file_path, side, start_line, end_line) = check_lines(backend, b, &diff, &m.at).await?;
                markers.push(NewMarker { file_path, side, start_line, end_line, kind: m.kind.unwrap_or(MarkerKind::Look), body: text.to_string() });
            }
            let set = set_name(a.set);
            let all = super::annotate(&store, &b.session_id, &set, &b.agent_name, &markers, a.replace)?;
            Ok(Value::String(format!(
                "{} {} marker{} in set `{set}` ({} in all). The reviewer steps through them with n and p.",
                if a.replace { "Set" } else { "Added" },
                markers.len(),
                if markers.len() == 1 { "" } else { "s" },
                all.len()
            )))
        }
        "clear_annotations" => {
            let a: SetArgs = args(raw)?;
            let set = a.set.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let removed = super::clear_markers(&store, &b.session_id, set.as_deref())?;
            Ok(Value::String(format!("Removed {removed} marker{}.", if removed == 1 { "" } else { "s" })))
        }
        "list_annotations" => {
            let a: SetArgs = args(raw)?;
            let set = a.set.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let markers = super::list_markers(&store, &b.session_id, set.as_deref())?;
            Ok(Value::String(format_markers(&markers)))
        }
        other => Err(AppError::not_found(format!("unknown tool `{other}`"))),
    }
}

fn format_markers(markers: &[Marker]) -> String {
    if markers.is_empty() {
        return "No markers.".to_string();
    }
    let mut out = String::new();
    let mut current: Option<&str> = None;
    for m in markers {
        if current != Some(m.set_name.as_str()) {
            out.push_str(&format!("{}Set `{}`:\n", if current.is_some() { "\n" } else { "" }, m.set_name));
            current = Some(&m.set_name);
        }
        let lines = if m.end_line > m.start_line { format!("{}-{}", m.start_line, m.end_line) } else { m.start_line.to_string() };
        let side = if m.side == Side::Old { " (old)" } else { "" };
        out.push_str(&format!("{}. {}:{lines}{side} [{}] {}\n", m.ordinal + 1, m.file_path, m.kind.name(), m.body));
    }
    out
}
