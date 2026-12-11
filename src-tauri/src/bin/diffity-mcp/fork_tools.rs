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
    )]
}
