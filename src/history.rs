//! Local decisions only. Never store names, media, URLs or API keys.
use crate::{
    i18n::{decimal, tr},
    immich::Result,
};
use rusqlite::{Connection, params};
use std::{collections::HashSet, os::unix::fs::DirBuilderExt, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Keep,
    Trash,
    Skip,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub kept: u64,
    pub trashed: u64,
    pub skipped: u64,
    pub bytes: u64,
    pub unknown: u64,
}
impl Stats {
    pub fn reviewed(self) -> u64 {
        self.kept + self.trashed + self.skipped
    }
    pub fn update(&mut self, choice: Choice, bytes: Option<u64>, undo: bool) {
        let change = |n: &mut u64, value| {
            if undo {
                *n = n.saturating_sub(value)
            } else {
                *n = n.saturating_add(value)
            }
        };
        match choice {
            Choice::Keep => change(&mut self.kept, 1),
            Choice::Skip => change(&mut self.skipped, 1),
            Choice::Trash => {
                change(&mut self.trashed, 1);
                match bytes {
                    Some(n) => change(&mut self.bytes, n),
                    None => change(&mut self.unknown, 1),
                }
            }
        }
    }
    pub fn volume(self) -> String {
        let n = self.bytes as f64;
        let size = if self.bytes >= 1 << 30 {
            format!("{} {}", decimal(n / 1073741824., 2), tr("gib"))
        } else if self.bytes >= 1 << 20 {
            format!("{} {}", decimal(n / 1048576., 2), tr("mib"))
        } else if self.bytes >= 1024 {
            format!("{} {}", decimal(n / 1024., 1), tr("kib"))
        } else {
            format!("{} {}", self.bytes, tr("bytes"))
        };
        if self.unknown > 0 {
            tr("unknown")
                .replace("{size}", &size)
                .replace("{count}", &self.unknown.to_string())
        } else {
            size
        }
    }
}
pub const RECONNECT: &str = "reconnect";
const DB: &str = "db";
pub struct History {
    conn: Connection,
}
impl History {
    pub fn open(dir: &Path, profile: &str) -> Result<Self> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|_| DB)?;
        let name = gtk::glib::compute_checksum_for_string(gtk::glib::ChecksumType::Sha256, profile)
            .ok_or(DB)?;
        Self::init(Connection::open(dir.join(format!("{name}.sqlite3"))).map_err(|_| DB)?)
    }
    pub fn temporary() -> Result<Self> {
        Self::init(Connection::open_in_memory().map_err(|_| DB)?)
    }
    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("CREATE TABLE IF NOT EXISTS kept(id TEXT PRIMARY KEY NOT NULL);
        CREATE TABLE IF NOT EXISTS totals(singleton INTEGER PRIMARY KEY CHECK(singleton=1),kept INTEGER,trashed INTEGER,skipped INTEGER,bytes INTEGER,unknown INTEGER);
        INSERT OR IGNORE INTO totals VALUES(1,0,0,0,0,0);").map_err(|_|DB)?;
        Ok(Self { conn })
    }
    pub fn kept(&self) -> Result<HashSet<String>> {
        let mut stmt = self.conn.prepare("SELECT id FROM kept").map_err(|_| DB)?;
        stmt.query_map([], |row| row.get(0))
            .map_err(|_| DB)?
            .collect::<rusqlite::Result<_>>()
            .map_err(|_| DB)
    }
    pub fn reset(&self) -> Result<()> {
        self.conn.execute("DELETE FROM kept", []).map_err(|_| DB)?;
        Ok(())
    }
    pub fn totals(&self) -> Result<Stats> {
        self.conn
            .query_row(
                "SELECT kept,trashed,skipped,bytes,unknown FROM totals WHERE singleton=1",
                [],
                |row| {
                    let count = |index: usize| {
                        let value = row.get::<_, i64>(index)?;
                        u64::try_from(value)
                            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(index, value))
                    };
                    Ok(Stats {
                        kept: count(0)?,
                        trashed: count(1)?,
                        skipped: count(2)?,
                        bytes: count(3)?,
                        unknown: count(4)?,
                    })
                },
            )
            .map_err(|_| DB)
    }
    // Stage local changes first. Failed server operations roll back the transaction.
    pub fn record(
        &self,
        id: &str,
        choice: Choice,
        bytes: Option<u64>,
        undo: bool,
        remote: impl FnOnce() -> Result<()>,
    ) -> Result<Stats> {
        let tx = self.conn.unchecked_transaction().map_err(|_| DB)?;
        if choice == Choice::Keep {
            let sql = if undo {
                "DELETE FROM kept WHERE id=?1"
            } else {
                "INSERT OR IGNORE INTO kept VALUES(?1)"
            };
            tx.execute(sql, [id]).map_err(|_| DB)?;
        }
        let mut stats = self.totals()?;
        stats.update(choice, bytes, undo);
        tx.execute(
            "UPDATE totals SET kept=?,trashed=?,skipped=?,bytes=?,unknown=? WHERE singleton=1",
            params![
                i64::try_from(stats.kept).map_err(|_| DB)?,
                i64::try_from(stats.trashed).map_err(|_| DB)?,
                i64::try_from(stats.skipped).map_err(|_| DB)?,
                i64::try_from(stats.bytes).map_err(|_| DB)?,
                i64::try_from(stats.unknown).map_err(|_| DB)?
            ],
        )
        .map_err(|_| DB)?;
        remote()?;
        tx.commit().map_err(|_| {
            if choice == Choice::Trash {
                RECONNECT
            } else {
                DB
            }
        })?;
        Ok(stats)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_profile_and_reset() {
        let dir = tempfile::tempdir().unwrap();
        let db = |profile| History::open(dir.path(), profile).unwrap();
        let a = db("one");
        for (id, choice) in [
            ("a", Choice::Keep),
            ("b", Choice::Skip),
            ("c", Choice::Trash),
        ] {
            a.record(id, choice, Some(1234), false, || Ok(())).unwrap();
        }
        drop(a);
        let b = db("one");
        assert_eq!(b.kept().unwrap(), HashSet::from(["a".into()]));
        assert_eq!(b.totals().unwrap().reviewed(), 3);
        assert_eq!(b.totals().unwrap().bytes, 1234);
        assert_eq!(db("two").totals().unwrap(), Stats::default());
        b.reset().unwrap();
        assert!(b.kept().unwrap().is_empty());
        assert_eq!(b.totals().unwrap().kept, 1);
    }
    #[test]
    fn rollback_and_unknown_volume() {
        let a = History::temporary().unwrap();
        assert!(
            a.record("a", Choice::Trash, Some(77), false, || Err("blocked"))
                .is_err()
        );
        assert_eq!(a.totals().unwrap(), Stats::default());
        let s = a
            .record("a", Choice::Trash, None, false, || Ok(()))
            .unwrap();
        assert_eq!(
            s.volume(),
            tr("unknown")
                .replace("{size}", &format!("0 {}", tr("bytes")))
                .replace("{count}", "1")
        );
        assert!(
            a.record("a", Choice::Trash, None, true, || Err("missing"))
                .is_err()
        );
        assert_eq!(a.totals().unwrap(), s);
        assert_eq!(
            a.record("a", Choice::Trash, None, true, || Ok(())).unwrap(),
            Stats::default()
        );
    }
}
