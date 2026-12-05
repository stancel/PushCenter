// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Local message history in SQLite.
//!
//! Default location: `$XDG_DATA_HOME/pushcenter/messages.db`
//! (`~/.local/share/pushcenter/messages.db`). The directory is created 0700
//! and the file 0600: message text can be as private as the secret.
//!
//! Read state lives only here. Pushover's Open Client API has no way to
//! mark a message read on the user's other devices.

use crate::error::{Error, Result};
use crate::model::Message;
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA_VERSION: i64 = 1;

/// A message plus its local state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMessage {
    pub message: Message,
    pub read: bool,
    /// Unix time PushCenter stored it.
    pub received_at: i64,
}

/// Filter for [`Store::list`]. Default: everything, newest first, 200 rows.
#[derive(Debug, Clone)]
pub struct Query {
    pub unread_only: bool,
    /// Only messages from this application id.
    pub aid: Option<u64>,
    /// Case-insensitive substring of title, message or app name.
    pub search: Option<String>,
    /// Only messages at or above this priority (2 = emergency).
    pub min_priority: Option<i8>,
    pub limit: usize,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            unread_only: false,
            aid: None,
            search: None,
            min_priority: None,
            limit: 200,
        }
    }
}

/// One sending application, for a sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSummary {
    pub aid: u64,
    pub app: String,
    pub icon: Option<String>,
    pub total: u64,
    pub unread: u64,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// `$XDG_DATA_HOME/pushcenter/messages.db`.
    pub fn default_path() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join("pushcenter").join("messages.db"))
    }

    /// Open (creating if needed) the database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            create_private_dir(dir)?;
        }
        let conn = Connection::open(path)?;
        restrict_file(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let version: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(Error::InvalidInput(format!(
                "message database is schema {version}, newer than this PushCenter understands ({SCHEMA_VERSION})"
            )));
        }
        if version < 1 {
            self.conn.execute_batch(
                "BEGIN;
                 CREATE TABLE messages (
                     id          INTEGER PRIMARY KEY,
                     umid        INTEGER NOT NULL,
                     title       TEXT,
                     message     TEXT NOT NULL,
                     app         TEXT NOT NULL,
                     aid         INTEGER NOT NULL,
                     icon        TEXT,
                     date        INTEGER NOT NULL,
                     priority    INTEGER NOT NULL,
                     sound       TEXT,
                     url         TEXT,
                     url_title   TEXT,
                     acked       INTEGER NOT NULL DEFAULT 0,
                     receipt     TEXT,
                     html        INTEGER NOT NULL DEFAULT 0,
                     read        INTEGER NOT NULL DEFAULT 0,
                     received_at INTEGER NOT NULL
                 );
                 CREATE INDEX messages_date   ON messages(date DESC);
                 CREATE INDEX messages_unread ON messages(read) WHERE read = 0;
                 CREATE INDEX messages_aid    ON messages(aid);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        Ok(())
    }

    /// Insert messages not seen before. Returns the ones that were new, in
    /// id order. Runs in one transaction, so either all are stored or none.
    pub fn insert_new(&mut self, messages: &[Message]) -> Result<Vec<Message>> {
        let now = unix_now();
        let tx = self.conn.transaction()?;
        let mut fresh = Vec::new();
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO messages
                 (id, umid, title, message, app, aid, icon, date, priority, sound,
                  url, url_title, acked, receipt, html, read, received_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,0,?16)",
            )?;
            for m in messages {
                let changed = stmt.execute(params![
                    to_i64(m.id)?,
                    to_i64(m.umid)?,
                    m.title,
                    m.message,
                    m.app,
                    to_i64(m.aid)?,
                    m.icon,
                    m.date,
                    m.priority,
                    m.sound,
                    m.url,
                    m.url_title,
                    m.acked,
                    m.receipt,
                    m.html,
                    now,
                ])?;
                if changed == 1 {
                    fresh.push(m.clone());
                }
            }
        }
        // A repeat of an emergency message that was already acknowledged
        // here needs no second acknowledgement.
        tx.execute(
            "UPDATE messages SET acked = 1, read = 1
             WHERE acked = 0 AND receipt IN
                   (SELECT receipt FROM messages WHERE acked = 1 AND receipt IS NOT NULL)",
            [],
        )?;
        tx.commit()?;
        for m in &mut fresh {
            if m.receipt.is_some() && !m.acked {
                m.acked = self.is_acked(m.id)?;
            }
        }
        fresh.sort_by_key(|m| m.id);
        Ok(fresh)
    }

    fn is_acked(&self, id: u64) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT acked FROM messages WHERE id = ?1",
                [to_i64(id)?],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false))
    }

    pub fn get(&self, id: u64) -> Result<Option<StoredMessage>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM messages WHERE id = ?1"),
                [to_i64(id)?],
                row_to_stored,
            )
            .optional()?)
    }

    /// Messages matching `q`, newest first.
    pub fn list(&self, q: &Query) -> Result<Vec<StoredMessage>> {
        let aid = q.aid.map(to_i64).transpose()?;
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM messages
             WHERE (?1 = 0 OR read = 0)
               AND (?2 IS NULL OR aid = ?2)
               AND (?3 IS NULL
                    OR instr(lower(coalesce(title,'')), lower(?3)) > 0
                    OR instr(lower(message), lower(?3)) > 0
                    OR instr(lower(app), lower(?3)) > 0)
               AND (?5 IS NULL OR priority >= ?5)
             ORDER BY date DESC, id DESC
             LIMIT ?4"
        ))?;
        let rows = stmt.query_map(
            params![q.unread_only, aid, q.search, q.limit as i64, q.min_priority],
            row_to_stored,
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Set read state. Returns false if no such message.
    pub fn set_read(&self, id: u64, read: bool) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE messages SET read = ?2 WHERE id = ?1",
            params![to_i64(id)?, read],
        )? == 1)
    }

    /// Mark every unread message (optionally only one app's) read. Returns
    /// how many changed.
    pub fn mark_all_read(&self, aid: Option<u64>) -> Result<usize> {
        let aid = aid.map(to_i64).transpose()?;
        Ok(self.conn.execute(
            "UPDATE messages SET read = 1 WHERE read = 0 AND (?1 IS NULL OR aid = ?1)",
            params![aid],
        )?)
    }

    /// Mark an emergency message acknowledged and read, together with every
    /// repeat of it (Pushover re-sends emergency messages under the same
    /// receipt until acknowledged). Returns false if no such message.
    pub fn set_acked(&self, id: u64) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE messages SET acked = 1, read = 1
             WHERE id = ?1
                OR (receipt IS NOT NULL
                    AND receipt = (SELECT receipt FROM messages WHERE id = ?1))",
            params![to_i64(id)?],
        )? >= 1)
    }

    /// Remove from local history.
    pub fn delete(&self, id: u64) -> Result<bool> {
        Ok(self
            .conn
            .execute("DELETE FROM messages WHERE id = ?1", params![to_i64(id)?])?
            == 1)
    }

    /// Delete local history older than `cutoff` (unix seconds). Returns rows removed.
    pub fn prune_before(&self, cutoff: i64) -> Result<usize> {
        Ok(self
            .conn
            .execute("DELETE FROM messages WHERE date < ?1", params![cutoff])?)
    }

    pub fn unread_count(&self) -> Result<u64> {
        let n: i64 =
            self.conn
                .query_row("SELECT count(*) FROM messages WHERE read = 0", [], |r| {
                    r.get(0)
                })?;
        Ok(n as u64)
    }

    /// Emergency messages still waiting for an acknowledgement.
    pub fn pending_acks(&self) -> Result<Vec<StoredMessage>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM messages
             WHERE priority >= 2 AND acked = 0 AND receipt IS NOT NULL
             ORDER BY date DESC"
        ))?;
        let rows = stmt.query_map([], row_to_stored)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Sending applications with counts, most recently active first.
    pub fn apps(&self) -> Result<Vec<AppSummary>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT aid,
                    (SELECT app  FROM messages m2 WHERE m2.aid = m.aid ORDER BY date DESC LIMIT 1),
                    (SELECT icon FROM messages m2 WHERE m2.aid = m.aid ORDER BY date DESC LIMIT 1),
                    count(*),
                    sum(read = 0)
             FROM messages m
             GROUP BY aid
             ORDER BY max(date) DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(AppSummary {
                aid: r.get::<_, i64>(0)? as u64,
                app: r.get(1)?,
                icon: r.get(2)?,
                total: r.get::<_, i64>(3)? as u64,
                unread: r.get::<_, i64>(4)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

const COLUMNS: &str = "id, umid, title, message, app, aid, icon, date, priority, sound, \
                       url, url_title, acked, receipt, html, read, received_at";

fn row_to_stored(r: &Row<'_>) -> rusqlite::Result<StoredMessage> {
    Ok(StoredMessage {
        message: Message {
            id: r.get::<_, i64>(0)? as u64,
            umid: r.get::<_, i64>(1)? as u64,
            title: r.get(2)?,
            message: r.get(3)?,
            app: r.get(4)?,
            aid: r.get::<_, i64>(5)? as u64,
            icon: r.get(6)?,
            date: r.get(7)?,
            priority: r.get(8)?,
            sound: r.get(9)?,
            url: r.get(10)?,
            url_title: r.get(11)?,
            acked: r.get(12)?,
            receipt: r.get(13)?,
            html: r.get(14)?,
        },
        read: r.get(15)?,
        received_at: r.get(16)?,
    })
}

/// SQLite integers are signed; Pushover ids are 64-bit but far below 2^63.
fn to_i64(v: u64) -> Result<i64> {
    i64::try_from(v).map_err(|_| Error::Protocol(format!("id {v} too large to store")))
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn create_private_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(dir)?;
    Ok(())
}

fn restrict_file(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: u64, aid: u64, app: &str, title: &str, date: i64, priority: i8) -> Message {
        Message {
            id,
            umid: id + 1000,
            title: Some(title.into()),
            message: format!("body of {title}"),
            app: app.into(),
            aid,
            icon: Some(format!("icon{aid}")),
            date,
            priority,
            sound: None,
            url: None,
            url_title: None,
            acked: false,
            receipt: (priority >= 2).then(|| format!("rcpt{id}")),
            html: false,
        }
    }

    #[test]
    fn insert_is_idempotent_and_round_trips() {
        let mut s = Store::open_in_memory().unwrap();
        let a = msg(380698969174458372, 7, "backup", "Backup done", 100, 0);
        let b = msg(2, 8, "grafana", "Disk 82%", 200, 1);
        let fresh = s.insert_new(&[b.clone(), a.clone()]).unwrap();
        assert_eq!(fresh, vec![b.clone(), a.clone()], "returned in id order");
        assert!(
            s.insert_new(std::slice::from_ref(&a)).unwrap().is_empty(),
            "duplicate ignored"
        );
        let got = s.get(a.id).unwrap().unwrap();
        assert_eq!(got.message, a);
        assert!(!got.read);
        assert_eq!(s.unread_count().unwrap(), 2);
    }

    #[test]
    fn list_filters_and_order() {
        let mut s = Store::open_in_memory().unwrap();
        s.insert_new(&[
            msg(1, 7, "backup", "Backup done", 100, 0),
            msg(2, 8, "grafana", "Disk 82% full", 300, 1),
            msg(3, 7, "backup", "Backup FAILED", 200, 1),
        ])
        .unwrap();
        let all = s.list(&Query::default()).unwrap();
        assert_eq!(
            all.iter().map(|m| m.message.id).collect::<Vec<_>>(),
            [2, 3, 1]
        );

        let backup = s
            .list(&Query {
                aid: Some(7),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(backup.len(), 2);

        let search = s
            .list(&Query {
                search: Some("failed".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(search.len(), 1);
        assert_eq!(search[0].message.id, 3);

        s.set_read(2, true).unwrap();
        let unread = s
            .list(&Query {
                unread_only: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            unread.iter().map(|m| m.message.id).collect::<Vec<_>>(),
            [3, 1]
        );

        let limited = s
            .list(&Query {
                limit: 1,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(limited.len(), 1);

        let urgent = s
            .list(&Query {
                min_priority: Some(1),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            urgent.iter().map(|m| m.message.id).collect::<Vec<_>>(),
            [2, 3]
        );
    }

    #[test]
    fn emergency_repeats_share_one_ack() {
        let mut s = Store::open_in_memory().unwrap();
        let mut first = msg(1, 7, "pager", "DOWN", 1, 2);
        first.receipt = Some("same".into());
        let mut repeat = msg(2, 7, "pager", "DOWN", 2, 2);
        repeat.receipt = Some("same".into());
        s.insert_new(&[first, repeat]).unwrap();
        assert_eq!(s.pending_acks().unwrap().len(), 2);
        assert!(s.set_acked(1).unwrap());
        assert!(s.pending_acks().unwrap().is_empty(), "repeat acked too");

        // A later repeat of an acknowledged emergency arrives already acked.
        let mut late = msg(3, 7, "pager", "DOWN", 3, 2);
        late.receipt = Some("same".into());
        let fresh = s.insert_new(&[late]).unwrap();
        assert!(fresh[0].acked);
        assert!(!fresh[0].needs_ack());
        assert!(s.get(3).unwrap().unwrap().read);
    }

    #[test]
    fn read_state_and_mark_all() {
        let mut s = Store::open_in_memory().unwrap();
        s.insert_new(&[
            msg(1, 7, "backup", "a", 1, 0),
            msg(2, 8, "grafana", "b", 2, 0),
            msg(3, 8, "grafana", "c", 3, 0),
        ])
        .unwrap();
        assert!(s.set_read(1, true).unwrap());
        assert!(!s.set_read(99, true).unwrap());
        assert_eq!(s.mark_all_read(Some(8)).unwrap(), 2);
        assert_eq!(s.unread_count().unwrap(), 0);
        assert!(s.set_read(3, false).unwrap());
        assert_eq!(s.unread_count().unwrap(), 1);
        assert_eq!(s.mark_all_read(None).unwrap(), 1);
    }

    #[test]
    fn apps_summary() {
        let mut s = Store::open_in_memory().unwrap();
        s.insert_new(&[
            msg(1, 7, "backup", "a", 1, 0),
            msg(2, 8, "grafana", "b", 5, 0),
            msg(3, 7, "backup-renamed", "c", 3, 0),
        ])
        .unwrap();
        s.set_read(1, true).unwrap();
        let apps = s.apps().unwrap();
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].aid, 8, "most recent first");
        assert_eq!(apps[1].app, "backup-renamed", "latest name wins");
        assert_eq!((apps[1].total, apps[1].unread), (2, 1));
    }

    #[test]
    fn emergency_ack_tracking() {
        let mut s = Store::open_in_memory().unwrap();
        s.insert_new(&[
            msg(1, 7, "pager", "DOWN", 1, 2),
            msg(2, 7, "pager", "ok", 2, 0),
        ])
        .unwrap();
        let pending = s.pending_acks().unwrap();
        assert_eq!(pending.len(), 1);
        assert!(s.set_acked(1).unwrap());
        assert!(s.pending_acks().unwrap().is_empty());
        assert!(s.get(1).unwrap().unwrap().read, "acknowledging marks read");
    }

    #[test]
    fn delete_and_prune() {
        let mut s = Store::open_in_memory().unwrap();
        s.insert_new(&[
            msg(1, 7, "a", "a", 10, 0),
            msg(2, 7, "a", "b", 20, 0),
            msg(3, 7, "a", "c", 30, 0),
        ])
        .unwrap();
        assert!(s.delete(3).unwrap());
        assert_eq!(s.prune_before(15).unwrap(), 1);
        assert_eq!(s.list(&Query::default()).unwrap().len(), 1);
    }

    #[test]
    fn file_is_private_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("messages.db");
        {
            let mut s = Store::open(&path).unwrap();
            s.insert_new(&[msg(1, 7, "a", "a", 10, 0)]).unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.unread_count().unwrap(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            let dmode = std::fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dmode, 0o700);
        }
    }
}
