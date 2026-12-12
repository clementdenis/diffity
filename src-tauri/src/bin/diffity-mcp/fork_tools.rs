//! Fork: schemas of the fork's MCP tools, appended to upstream's `tools::all()`. Dispatched in the app by
//! `fork::mcp::call`.

use rmcp::model::Tool;
use serde_json::json;

use crate::tools::tool;

pub fn all() -> Vec<Tool> {
    vec![tool(
        "get_file_classes",
        "Classify the files the review changes, in review order: source, test, migration, ci, build, config, manifest, \
         docs, lockfile, generated, vendored or binary, plus any mechanical edit (whitespace only, reformat, pure \
         rename, mode change), the reason for each, and the file each test covers. Read source, tests and migrations \
         closely; skim lockfiles, generated, vendored and binary files and mechanical edits.",
        json!({
            "type": "object",
            "properties": {
                "files": { "type": "array", "items": { "type": "string" }, "description": "Only these files, paths as get_diff lists them. Omit for every changed file." }
            }
        }),
        true,
    ),
    tool(
        "open_view",
        "Show the reviewer only part of the diff in Diffity: these files, these line ranges (hunks) and/or these file \
         classes, until they clear it from the banner. Use it to walk the reviewer through a change or to answer \
         \"show me X\". Call it with no files, hunks or classes to show the whole diff again. `focus` also scrolls to \
         a line.",
        json!({
            "type": "object",
            "properties": {
                "files": { "type": "array", "items": { "type": "string" }, "description": "Whole files to show, paths as get_diff lists them." },
                "hunks": { "type": "array", "description": "Line ranges to show; the hunks of the diff they overlap are kept.", "items": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string" },
                        "start": { "type": "integer", "minimum": 1 },
                        "end": { "type": "integer", "minimum": 1 },
                        "side": { "type": "string", "enum": ["new", "old"], "description": "Default new." }
                    },
                    "required": ["file", "start", "end"]
                } },
                "classes": { "type": "array", "items": { "type": "string" }, "description": "File classes to show, as get_file_classes names them (source, test, …)." },
                "note": { "type": "string", "description": "Why the view is scoped, in a few words, shown on the banner." },
                "focus": LINE.clone()
            }
        }),
        true,
    ),
    tool(
        "focus",
        "Scroll the reviewer's Diffity view to a line or block and outline it.",
        LINE.clone(),
        true,
    ),
    tool(
        "annotate",
        "Place markers on lines of the diff that the reviewer steps through in order with n and p: a walkthrough \
         (\"look here, then here\"). A marker points at code in a sentence or two; use add_comment for findings to fix. \
         Markers go in a named set (default \"walkthrough\"); `replace` swaps the set's markers. Mark lines the diff \
         shows, so the marker appears inline.",
        json!({
            "type": "object",
            "properties": {
                "set": { "type": "string", "description": "Name of the walk, e.g. \"auth-flow\"." },
                "replace": { "type": "boolean", "description": "Replace the set's markers instead of adding to the end." },
                "markers": { "type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string" },
                        "line": { "type": "integer", "minimum": 1 },
                        "end_line": { "type": "integer", "minimum": 1 },
                        "side": { "type": "string", "enum": ["new", "old"], "description": "Default new." },
                        "kind": { "type": "string", "enum": ["look", "why", "risk", "question"], "description": "Default look." },
                        "text": { "type": "string", "description": "Markdown, at most 400 characters." }
                    },
                    "required": ["file", "line", "text"]
                } }
            },
            "required": ["markers"]
        }),
        true,
    ),
    tool(
        "clear_annotations",
        "Remove the markers of one set, or every marker when `set` is omitted.",
        json!({ "type": "object", "properties": { "set": { "type": "string" } } }),
        true,
    ),
    tool(
        "list_annotations",
        "List the markers placed on this review, set by set, in order.",
        json!({ "type": "object", "properties": { "set": { "type": "string" } } }),
        true,
    ),
    ]
}

/// An in-app answer as text: a view tool's `{ ref, message }` reads as its message.
pub fn render(value: serde_json::Value) -> String {
    match value.get("message").and_then(serde_json::Value::as_str) {
        Some(message) if value.get("ref").is_some() => message.to_string(),
        _ => crate::render(value),
    }
}

/// Tools whose answer names the view they changed, so a terminal agent's call also brings Diffity to that view.
pub fn opens_view(name: &str) -> bool {
    matches!(name, "open_view" | "focus")
}

static LINE: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "file": { "type": "string" },
            "line": { "type": "integer", "minimum": 1 },
            "end_line": { "type": "integer", "minimum": 1, "description": "Last line of a block." },
            "side": { "type": "string", "enum": ["new", "old"], "description": "Default new." }
        },
        "required": ["file", "line"]
    })
});
