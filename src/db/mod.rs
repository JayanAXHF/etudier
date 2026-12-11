//! SQLite persistence: one row of scheduling state per card that has ever been answered, plus an
//! append-only review log. Card ids come from the content files; state for ids that no longer
//! exist in the deck is simply never looked up.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, params};

use crate::errors::Result;
use crate::srs::{CardState, Phase, Rating};

pub struct Database {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct ReviewRecord {
    pub card_id: String,
    pub ts: i64,
    pub rating: Rating,
    pub ms_taken: i64,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::migrate(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::migrate(&conn)?;
        Ok(Self { conn })
    }

    fn migrate(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS card_state (
                 card_id       TEXT PRIMARY KEY,
                 phase         INTEGER NOT NULL,
                 step          INTEGER NOT NULL,
                 due           INTEGER NOT NULL,
                 interval_days REAL    NOT NULL,
                 ease          REAL    NOT NULL,
                 reps          INTEGER NOT NULL,
                 lapses        INTEGER NOT NULL,
                 first_seen    INTEGER
             );
             CREATE TABLE IF NOT EXISTS reviews (
                 id           INTEGER PRIMARY KEY AUTOINCREMENT,
                 card_id      TEXT    NOT NULL,
                 ts           INTEGER NOT NULL,
                 rating       INTEGER NOT NULL,
                 ms_taken     INTEGER NOT NULL,
                 mode         TEXT    NOT NULL,
                 typed_answer TEXT
             );
             CREATE INDEX IF NOT EXISTS reviews_ts ON reviews(ts);
             CREATE INDEX IF NOT EXISTS reviews_card ON reviews(card_id);",
        )?;
        Ok(())
    }

    pub fn load_states(&self) -> Result<HashMap<String, CardState>> {
        let mut stmt = self.conn.prepare(
            "SELECT card_id, phase, step, due, interval_days, ease, reps, lapses, first_seen
             FROM card_state",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                CardState {
                    phase: Phase::from_i64(row.get(1)?),
                    step: row.get::<_, i64>(2)? as u8,
                    due: row.get(3)?,
                    interval_days: row.get(4)?,
                    ease: row.get(5)?,
                    reps: row.get::<_, i64>(6)? as u32,
                    lapses: row.get::<_, i64>(7)? as u32,
                    first_seen: row.get(8)?,
                },
            ))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (id, state) = row?;
            map.insert(id, state);
        }
        Ok(map)
    }

    /// Persists a scheduling update and its review-log row in one transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn record_review(
        &mut self,
        card_id: &str,
        state: &CardState,
        rating: Rating,
        ts: i64,
        ms_taken: i64,
        mode: &str,
        typed_answer: Option<&str>,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO card_state
                 (card_id, phase, step, due, interval_days, ease, reps, lapses, first_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(card_id) DO UPDATE SET
                 phase = excluded.phase, step = excluded.step, due = excluded.due,
                 interval_days = excluded.interval_days, ease = excluded.ease,
                 reps = excluded.reps, lapses = excluded.lapses,
                 first_seen = excluded.first_seen",
            params![
                card_id,
                state.phase as i64,
                state.step as i64,
                state.due,
                state.interval_days,
                state.ease,
                state.reps as i64,
                state.lapses as i64,
                state.first_seen,
            ],
        )?;
        tx.execute(
            "INSERT INTO reviews (card_id, ts, rating, ms_taken, mode, typed_answer)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![card_id, ts, rating as i64, ms_taken, mode, typed_answer],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Logs a review without touching scheduling (cram mode).
    pub fn log_cram(&self, card_id: &str, rating: Rating, ts: i64, ms_taken: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO reviews (card_id, ts, rating, ms_taken, mode, typed_answer)
             VALUES (?1, ?2, ?3, ?4, 'cram', NULL)",
            params![card_id, ts, rating as i64, ms_taken],
        )?;
        Ok(())
    }

    pub fn reviews_since(&self, since: i64) -> Result<Vec<ReviewRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT card_id, ts, rating, ms_taken FROM reviews WHERE ts >= ?1 ORDER BY ts",
        )?;
        let rows = stmt.query_map([since], |row| {
            Ok(ReviewRecord {
                card_id: row.get(0)?,
                ts: row.get(1)?,
                rating: Rating::from_i64(row.get(2)?).unwrap_or(Rating::Good),
                ms_taken: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Forgets scheduling for the given cards (they become new again). The review log is kept.
    pub fn reset_cards(&mut self, ids: &[String]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        for id in ids {
            n += tx.execute("DELETE FROM card_state WHERE card_id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::srs::schedule;

    #[test]
    fn state_round_trips_and_logs_reviews() {
        let mut db = Database::open_in_memory().unwrap();
        let s = schedule(&CardState::default(), Rating::Easy, 100);
        db.record_review(
            "hist-01-001",
            &s,
            Rating::Easy,
            100,
            1200,
            "type",
            Some("ans"),
        )
        .unwrap();
        let states = db.load_states().unwrap();
        assert_eq!(states["hist-01-001"], s);

        let s2 = schedule(&s, Rating::Good, 200);
        db.record_review("hist-01-001", &s2, Rating::Good, 200, 900, "flip", None)
            .unwrap();
        assert_eq!(db.load_states().unwrap()["hist-01-001"], s2);
        db.log_cram("hist-01-002", Rating::Again, 300, 10).unwrap();

        let log = db.reviews_since(0).unwrap();
        assert_eq!(log.len(), 3);
        assert_eq!(log[2].rating, Rating::Again);
        assert_eq!(db.reviews_since(250).unwrap().len(), 1);
    }

    #[test]
    fn reset_removes_state_only() {
        let mut db = Database::open_in_memory().unwrap();
        let s = schedule(&CardState::default(), Rating::Good, 1);
        db.record_review("a", &s, Rating::Good, 1, 1, "flip", None)
            .unwrap();
        assert_eq!(db.reset_cards(&["a".into(), "b".into()]).unwrap(), 1);
        assert!(db.load_states().unwrap().is_empty());
        assert_eq!(db.reviews_since(0).unwrap().len(), 1);
    }
}
