//! Fork: file classes for a view (see src-tauri/src/classify).

use std::path::Path;

use crate::classify::{self, FileClass};
use crate::core::AppError;

use super::repo::blocking;

/// One class per changed file. `fingerprint` is the diff's, only so the front end can key its cache on it.
#[tauri::command]
pub async fn get_file_classes(repo_path: String, r#ref: String, fingerprint: Option<String>) -> Result<Vec<FileClass>, AppError> {
    let _ = fingerprint;
    blocking(move || classify::classify_view(Path::new(&repo_path), &r#ref)).await
}
