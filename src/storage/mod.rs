mod actions;
mod listings;
mod messages;

pub use messages::SendOutcome;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result, ensure};
use rusqlite::Connection;
use std::{path::Path, time::Duration};

pub struct Store {
    connection: Connection,
}

impl Store {
    // Mental model: open one private workflow DB, verify schema, recover only interrupted sends.
    pub fn open(path: &Path) -> Result<Self> {
        let connection = Connection::open(path).context("Hindi mabuksan ang workflow database.")?;
        connection.busy_timeout(Duration::from_secs(5))?;
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        ensure!(
            (0..=2).contains(&version),
            "Mas bago ang database schema; hindi ito io-overwrite."
        );
        connection.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;",
        )?;
        if version == 0 {
            connection.execute_batch(include_str!("schema.sql"))?;
        }
        if version <= 1 {
            connection.execute_batch(include_str!("migrate_v2.sql"))?;
        }
        // Caller holds the dedicated-profile operation lock. No other live CLI send can own this row.
        let recovered = connection.execute(
            "UPDATE inquiries SET status='uncertain', approved_until=NULL WHERE status='sending'",
            [],
        )? + connection.execute(
            "UPDATE direct_messages SET status='uncertain', receipt='interrupted; review the thread, never resend automatically' WHERE status='sending'",
            [],
        )?;
        if recovered > 0 {
            crate::events::emit("inquiry.interrupted_recovered", "uncertain");
        }
        Ok(Self { connection })
    }
}
