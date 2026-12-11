//! The fork's own schema, versioned apart from upstream's `PRAGMA user_version` so the two never collide:
//! if both used `user_version`, an upstream v15 landing after a fork v15 would be skipped on our databases.
//! Fork tables are prefixed `fork_`; upstream builds ignore them.

use rusqlite::Connection;

use crate::core::error::Result;

/// Fork migrations in order; `MIGRATIONS[n]` takes the fork schema from version `n` to `n + 1`.
/// Append only: never edit or reorder a shipped entry.
const MIGRATIONS: &[&str] = &[];

/// Runs after upstream's `Store::migrate`, on the same connection.
pub fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS fork_schema (version INTEGER NOT NULL)")?;
    let version: Option<i64> = conn
        .query_row("SELECT version FROM fork_schema", [], |r| r.get(0))
        .ok();
    let current = version.unwrap_or(0) as usize;
    if version.is_some() && current >= MIGRATIONS.len() {
        return Ok(());
    }
    conn.execute_batch("BEGIN")?;
    let applied = (|| -> Result<()> {
        for sql in &MIGRATIONS[current.min(MIGRATIONS.len())..] {
            conn.execute_batch(sql)?;
        }
        conn.execute("DELETE FROM fork_schema", [])?;
        conn.execute("INSERT INTO fork_schema (version) VALUES (?1)", [MIGRATIONS.len() as i64])?;
        Ok(())
    })();
    if let Err(e) = applied {
        let _ = conn.execute_batch("ROLLBACK");
        return Err(e);
    }
    conn.execute_batch("COMMIT")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_fork_schema_version_once() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let rows: i64 = conn.query_row("SELECT COUNT(*) FROM fork_schema", [], |r| r.get(0)).unwrap();
        let version: i64 = conn.query_row("SELECT version FROM fork_schema", [], |r| r.get(0)).unwrap();
        assert_eq!((rows, version), (1, MIGRATIONS.len() as i64));
    }

    #[test]
    fn leaves_upstream_user_version_alone() {
        let store = crate::core::Store::open_in_memory().unwrap();
        let conn = store.conn().unwrap();
        let user_version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        let fork: i64 = conn.query_row("SELECT version FROM fork_schema", [], |r| r.get(0)).unwrap();
        assert_eq!((user_version, fork), (14, MIGRATIONS.len() as i64));
    }
}
