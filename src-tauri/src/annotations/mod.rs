//! Fork: what an agent points the reviewer at in a review session. Markers ("look here, in this order"), grouped in
//! named sets, and the view state an agent asks for: a scope (only these files, hunks or classes) and a line to jump
//! to. Neither is a comment: they never leave the app and have no lifecycle beyond being replaced or cleared.
//! Stored in the fork tables `fork_annotations` and `fork_view_state` (see `fork::store`).

pub mod tools;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::core::store::{new_id, now, Store};
use crate::core::types::Side;
use crate::core::{AppError, Result};

/// The set a marker goes in when the agent names none.
pub const DEFAULT_SET: &str = "walkthrough";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MarkerKind {
    /// Read this.
    Look,
    /// Why the code is the way it is.
    Why,
    /// Easy to get wrong: security, data loss, hard to revert.
    Risk,
    /// Something the agent could not settle.
    Question,
}

impl MarkerKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Look => "look",
            Self::Why => "why",
            Self::Risk => "risk",
            Self::Question => "question",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "why" => Self::Why,
            "risk" => Self::Risk,
            "question" => Self::Question,
            _ => Self::Look,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub id: String,
    pub set_name: String,
    /// Position in its set, from 0: the order to step through.
    pub ordinal: i64,
    pub file_path: String,
    pub side: Side,
    pub start_line: u32,
    pub end_line: u32,
    pub kind: MarkerKind,
    pub body: String,
    pub agent_name: String,
    pub created_at: String,
}

/// A marker as an agent places it.
#[derive(Clone, Debug)]
pub struct NewMarker {
    pub file_path: String,
    pub side: Side,
    pub start_line: u32,
    pub end_line: u32,
    pub kind: MarkerKind,
    pub body: String,
}

/// Lines `start..=end` of a file, on one side: what a scope keeps of a file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LineRange {
    pub file: String,
    pub side: Side,
    pub start: u32,
    pub end: u32,
}

/// Only these files, hunks and classes are shown until the reviewer clears it. Empty lists don't narrow.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub files: Vec<String>,
    pub hunks: Vec<LineRange>,
    pub classes: Vec<String>,
    /// Why the view is scoped, in a few words, for the banner.
    pub note: Option<String>,
    pub agent_name: String,
    pub created_at: String,
}

/// A line the agent asked to jump to. `id` changes with each request, so the view jumps once per request.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Focus {
    pub id: String,
    pub file: String,
    pub side: Side,
    pub line: u32,
    pub end_line: Option<u32>,
    pub at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ViewState {
    pub scope: Option<Scope>,
    pub focus: Option<Focus>,
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Old => "old",
        Side::New => "new",
    }
}

fn json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|e| AppError::internal(format!("encode: {e}")))
}

fn from_json<T: for<'de> Deserialize<'de>>(text: Option<String>) -> Option<T> {
    text.and_then(|t| serde_json::from_str(&t).ok())
}

/// Adds markers to the end of `set`, or replaces the set's markers when `replace` is set. Returns the set in order.
pub fn annotate(store: &Store, session_id: &str, set: &str, agent_name: &str, markers: &[NewMarker], replace: bool) -> Result<Vec<Marker>> {
    let mut conn = store.conn()?;
    let tx = conn.transaction()?;
    if replace {
        tx.execute("DELETE FROM fork_annotations WHERE session_id = ?1 AND set_name = ?2", params![session_id, set])?;
    }
    let next: i64 = tx.query_row(
        "SELECT COALESCE(MAX(ordinal) + 1, 0) FROM fork_annotations WHERE session_id = ?1 AND set_name = ?2",
        params![session_id, set],
        |r| r.get(0),
    )?;
    let created_at = now();
    for (offset, m) in markers.iter().enumerate() {
        tx.execute(
            "INSERT INTO fork_annotations (id, session_id, set_name, ordinal, file_path, side, start_line, end_line, kind, body, agent_name, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                new_id(),
                session_id,
                set,
                next + offset as i64,
                m.file_path,
                side_name(m.side),
                m.start_line,
                m.end_line,
                m.kind.name(),
                m.body,
                agent_name,
                created_at
            ],
        )?;
    }
    tx.commit()?;
    list(&conn, session_id, Some(set))
}

/// The session's markers, set by set (sets in the order they were started), each in order.
pub fn list_markers(store: &Store, session_id: &str, set: Option<&str>) -> Result<Vec<Marker>> {
    list(&*store.conn()?, session_id, set)
}

fn list(conn: &Connection, session_id: &str, set: Option<&str>) -> Result<Vec<Marker>> {
    let mut stmt = conn.prepare(
        "SELECT id, set_name, ordinal, file_path, side, start_line, end_line, kind, body, agent_name, created_at
           FROM fork_annotations a
          WHERE session_id = ?1 AND (?2 IS NULL OR set_name = ?2)
          ORDER BY (SELECT MIN(created_at) FROM fork_annotations s WHERE s.session_id = a.session_id AND s.set_name = a.set_name),
                   set_name, ordinal",
    )?;
    let rows = stmt.query_map(params![session_id, set], |r| {
        Ok(Marker {
            id: r.get(0)?,
            set_name: r.get(1)?,
            ordinal: r.get(2)?,
            file_path: r.get(3)?,
            side: if r.get::<_, String>(4)? == "old" { Side::Old } else { Side::New },
            start_line: r.get(5)?,
            end_line: r.get(6)?,
            kind: MarkerKind::parse(&r.get::<_, String>(7)?),
            body: r.get(8)?,
            agent_name: r.get(9)?,
            created_at: r.get(10)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Removes one set, or every set when `set` is `None`. Returns how many markers went.
pub fn clear_markers(store: &Store, session_id: &str, set: Option<&str>) -> Result<usize> {
    Ok(store.conn()?.execute(
        "DELETE FROM fork_annotations WHERE session_id = ?1 AND (?2 IS NULL OR set_name = ?2)",
        params![session_id, set],
    )?)
}

pub fn view_state(store: &Store, session_id: &str) -> Result<ViewState> {
    let row: Option<(Option<String>, Option<String>)> = store
        .conn()?
        .query_row(
            "SELECT scope_json, focus_json FROM fork_view_state WHERE session_id = ?1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(row.map(|(scope, focus)| ViewState { scope: from_json(scope), focus: from_json(focus) }).unwrap_or_default())
}

/// Sets or clears (`None`) the session's scope, keeping its focus.
pub fn set_scope(store: &Store, session_id: &str, scope: Option<&Scope>) -> Result<()> {
    let scope = scope.map(json).transpose()?;
    store.conn()?.execute(
        "INSERT INTO fork_view_state (session_id, scope_json) VALUES (?1, ?2)
         ON CONFLICT(session_id) DO UPDATE SET scope_json = excluded.scope_json",
        params![session_id, scope],
    )?;
    Ok(())
}

/// Asks the view to jump to a line, keeping the session's scope.
pub fn set_focus(store: &Store, session_id: &str, file: &str, side: Side, line: u32, end_line: Option<u32>) -> Result<Focus> {
    let focus = Focus { id: new_id(), file: file.to_string(), side, line, end_line, at: now() };
    store.conn()?.execute(
        "INSERT INTO fork_view_state (session_id, focus_json) VALUES (?1, ?2)
         ON CONFLICT(session_id) DO UPDATE SET focus_json = excluded.focus_json",
        params![session_id, json(&focus)?],
    )?;
    Ok(focus)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(file: &str, line: u32, kind: MarkerKind) -> NewMarker {
        NewMarker { file_path: file.into(), side: Side::New, start_line: line, end_line: line, kind, body: format!("{file}:{line}") }
    }

    #[test]
    fn markers_keep_their_order_and_sets() {
        let store = Store::open_in_memory().unwrap();
        annotate(&store, "s", "auth", "Claude", &[marker("a.rs", 3, MarkerKind::Look), marker("b.rs", 1, MarkerKind::Risk)], false).unwrap();
        let set = annotate(&store, "s", "auth", "Claude", &[marker("a.rs", 9, MarkerKind::Why)], false).unwrap();
        assert_eq!(set.iter().map(|m| (m.ordinal, m.body.as_str())).collect::<Vec<_>>(), [(0, "a.rs:3"), (1, "b.rs:1"), (2, "a.rs:9")]);
        assert_eq!(set[1].kind, MarkerKind::Risk);

        annotate(&store, "s", "db", "Claude", &[marker("c.rs", 2, MarkerKind::Question)], false).unwrap();
        annotate(&store, "other", "auth", "Claude", &[marker("z.rs", 1, MarkerKind::Look)], false).unwrap();
        let all = list_markers(&store, "s", None).unwrap();
        assert_eq!(all.iter().map(|m| m.set_name.as_str()).collect::<Vec<_>>(), ["auth", "auth", "auth", "db"]);

        let replaced = annotate(&store, "s", "auth", "Claude", &[marker("d.rs", 5, MarkerKind::Look)], true).unwrap();
        assert_eq!(replaced.iter().map(|m| (m.ordinal, m.file_path.as_str())).collect::<Vec<_>>(), [(0, "d.rs")]);

        assert_eq!(clear_markers(&store, "s", Some("db")).unwrap(), 1);
        assert_eq!(clear_markers(&store, "s", None).unwrap(), 1);
        assert_eq!(list_markers(&store, "other", None).unwrap().len(), 1);
    }

    #[test]
    fn scope_and_focus_are_kept_apart() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(view_state(&store, "s").unwrap(), ViewState::default());

        let scope = Scope { files: vec!["a.rs".into()], agent_name: "Claude".into(), ..Scope::default() };
        set_scope(&store, "s", Some(&scope)).unwrap();
        let focus = set_focus(&store, "s", "a.rs", Side::New, 4, Some(6)).unwrap();
        let state = view_state(&store, "s").unwrap();
        assert_eq!((state.scope.as_ref(), state.focus.as_ref()), (Some(&scope), Some(&focus)));

        let again = set_focus(&store, "s", "a.rs", Side::New, 4, None).unwrap();
        assert_ne!(again.id, focus.id);
        set_scope(&store, "s", None).unwrap();
        let state = view_state(&store, "s").unwrap();
        assert_eq!((state.scope, state.focus), (None, Some(again)));
    }
}
