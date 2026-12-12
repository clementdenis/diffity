//! Fork: markers and the view state agents set (see src-tauri/src/annotations), for the review view.

use tauri::State;

use crate::annotations::{self, Marker, ViewState};
use crate::core::AppError;
use crate::state::AppState;

#[tauri::command]
pub async fn get_annotations(state: State<'_, AppState>, session_id: String) -> Result<Vec<Marker>, AppError> {
    annotations::list_markers(&state.store, &session_id, None)
}

/// The reviewer clears one set of markers, or all of them.
#[tauri::command]
pub async fn clear_annotations(state: State<'_, AppState>, session_id: String, set: Option<String>) -> Result<(), AppError> {
    annotations::clear_markers(&state.store, &session_id, set.as_deref()).map(|_| ())
}

#[tauri::command]
pub async fn get_view_state(state: State<'_, AppState>, session_id: String) -> Result<ViewState, AppError> {
    annotations::view_state(&state.store, &session_id)
}

/// The reviewer dismisses the agent's scope and sees the whole diff again.
#[tauri::command]
pub async fn clear_view_scope(state: State<'_, AppState>, session_id: String) -> Result<(), AppError> {
    annotations::set_scope(&state.store, &session_id, None)
}
