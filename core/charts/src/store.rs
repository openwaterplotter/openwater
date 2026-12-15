//! What's installed: a small SQLite database (FR-CHM-004, FR-CUR) with each cell's source,
//! edition and update, so status can be worked out against the catalogue.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::Error;

#[derive(Debug, Clone, PartialEq)]
pub struct InstalledCell {
    pub source: String,
    pub name: String,
    pub edition: u32,
    pub update: u32,
    /// Issue date of the installed edition/update, as the source gave it.
    pub issue_date: String,
    /// Size on disk of the converted chart data, bytes (FR-ACQ-010).
    pub size: u64,
    /// When it was installed (UTC, ISO 8601).
    pub installed_at: String,
}

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store, Error> {
        Self::init(Connection::open(path)?)
    }

    /// An in-memory store, for tests.
    pub fn in_memory() -> Result<Store, Error> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Store, Error> {
        // WAL: readers never block the writer, and a crash can't leave a half-written
        // database (NFR-REL-002).
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS installed (
                 source TEXT NOT NULL,
                 name TEXT NOT NULL,
                 edition INTEGER NOT NULL,
                 update_no INTEGER NOT NULL,
                 issue_date TEXT NOT NULL,
                 size INTEGER NOT NULL,
                 installed_at TEXT NOT NULL,
                 PRIMARY KEY (source, name)
             );",
        )?;
        Ok(Store { db })
    }

    /// Record a cell as installed (replacing an older record of it).
    pub fn put(&self, c: &InstalledCell) -> Result<(), Error> {
        self.db.execute(
            "INSERT OR REPLACE INTO installed VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                c.source,
                c.name,
                c.edition,
                c.update,
                c.issue_date,
                // SQLite integers are signed 64-bit.
                i64::try_from(c.size).unwrap_or(i64::MAX),
                c.installed_at
            ],
        )?;
        Ok(())
    }

    pub fn remove(&self, source: &str, name: &str) -> Result<(), Error> {
        self.db.execute(
            "DELETE FROM installed WHERE source = ?1 AND name = ?2",
            params![source, name],
        )?;
        Ok(())
    }

    pub fn get(&self, source: &str, name: &str) -> Result<Option<InstalledCell>, Error> {
        Ok(self
            .db
            .query_row(
                "SELECT source, name, edition, update_no, issue_date, size, installed_at
                 FROM installed WHERE source = ?1 AND name = ?2",
                params![source, name],
                row,
            )
            .optional()?)
    }

    pub fn all(&self) -> Result<Vec<InstalledCell>, Error> {
        let mut stmt = self.db.prepare(
            "SELECT source, name, edition, update_no, issue_date, size, installed_at FROM installed ORDER BY name",
        )?;
        let rows = stmt.query_map([], row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<InstalledCell> {
    Ok(InstalledCell {
        source: r.get(0)?,
        name: r.get(1)?,
        edition: r.get(2)?,
        update: r.get(3)?,
        issue_date: r.get(4)?,
        size: u64::try_from(r.get::<_, i64>(5)?).unwrap_or(0),
        installed_at: r.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(name: &str, update: u32) -> InstalledCell {
        InstalledCell {
            source: "noaa".into(),
            name: name.into(),
            edition: 1,
            update,
            issue_date: "2026-08-04".into(),
            size: 1000,
            installed_at: "2026-10-17T12:00:00Z".into(),
        }
    }

    #[test]
    fn put_get_replace_remove() {
        let s = Store::in_memory().unwrap();
        s.put(&cell("US5SEAGK", 0)).unwrap();
        s.put(&cell("US5SEAGK", 1)).unwrap(); // replaces
        s.put(&cell("US4WA1GJ", 3)).unwrap();
        assert_eq!(s.get("noaa", "US5SEAGK").unwrap().unwrap().update, 1);
        assert_eq!(s.all().unwrap().len(), 2);
        s.remove("noaa", "US5SEAGK").unwrap();
        assert!(s.get("noaa", "US5SEAGK").unwrap().is_none());
    }
}
