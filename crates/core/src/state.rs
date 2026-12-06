//! Per-shoot SQLite file: marks, scores and cached metadata, keyed by path relative to the
//! shoot root so the folder can be moved or renamed.
use crate::analysis::Analysis;
use crate::edit::Edit;
use crate::model::{Mark, Meta};
use crate::paths;
use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct StateDb {
    conn: Connection,
    pub location: PathBuf,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS marks (rel_path TEXT PRIMARY KEY, mark TEXT NOT NULL, score INTEGER NOT NULL, updated INTEGER NOT NULL);
DROP TABLE IF EXISTS meta;
CREATE TABLE IF NOT EXISTS moves (id INTEGER PRIMARY KEY AUTOINCREMENT, batch INTEGER NOT NULL, from_path TEXT NOT NULL, to_path TEXT NOT NULL, from_rel TEXT, to_rel TEXT, undone INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS proposals (id INTEGER PRIMARY KEY AUTOINCREMENT, json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS last_import (rel_path TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS hidden (rel_path TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS analysis (rel_path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS edits (rel_path TEXT PRIMARY KEY, json TEXT NOT NULL, updated INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS meta_v2 (rel_path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, json TEXT NOT NULL);
";

impl StateDb {
    pub fn open_at(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn: Connection = Connection::open(path).with_context(|| format!("open state file {}", path.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        // Added 2026-12-02: the mark a photo had when it left the folder, so Undo can give it back.
        // Added 2026-12-05: the edit a photo had when it left.
        for column in ["mark TEXT", "score INTEGER", "edit TEXT"] {
            let _ = conn.execute(&format!("ALTER TABLE moves ADD COLUMN {column}"), []);
        }
        Ok(Self { conn, location: path.to_path_buf() })
    }

    /// Where the state for a shoot folder lives when it cannot live inside the folder.
    pub fn fallback_path(root: &Path) -> PathBuf {
        let canon: PathBuf = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let h: u64 = paths::stable_hash(&[canon.to_string_lossy().as_bytes()]);
        paths::support_dir().join("states").join(format!("{h:016x}.sqlite"))
    }

    /// Inside the shoot folder (`.cullinator/state.sqlite`) when it is local and writable;
    /// otherwise under Application Support (SQLite locking is unreliable on network storage).
    pub fn open_for(root: &Path) -> Result<Self> {
        let fallback: PathBuf = Self::fallback_path(root);
        // An existing fallback file wins, so a folder that was once read-only keeps its marks.
        if !fallback.exists() && paths::is_local_volume(root) {
            if let Ok(db) = Self::open_at(&root.join(".cullinator").join("state.sqlite")) {
                return Ok(db);
            }
        }
        Self::open_at(&fallback)
    }

    /// The files of the most recent import replace those of the one before.
    pub fn set_last_import(&mut self, rels: &[String]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM last_import", [])?;
        for r in rels {
            tx.execute("INSERT OR IGNORE INTO last_import (rel_path) VALUES (?1)", [r])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_last_import(&self) -> Result<std::collections::HashSet<String>> {
        let mut stmt = self.conn.prepare("SELECT rel_path FROM last_import")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn load_marks(&self) -> Result<HashMap<String, (Mark, u8)>> {
        let mut stmt = self.conn.prepare("SELECT rel_path, mark, score FROM marks")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        let mut out: HashMap<String, (Mark, u8)> = HashMap::new();
        for row in rows {
            let (path, mark, score) = row?;
            out.insert(path, (Mark::parse(&mark).unwrap_or(Mark::None), score.clamp(0, 5) as u8));
        }
        Ok(out)
    }

    pub fn set_marks(&mut self, rows: &[(String, Mark, u8)]) -> Result<()> {
        let now: i64 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let tx = self.conn.transaction()?;
        for (path, mark, score) in rows {
            tx.execute(
                "INSERT INTO marks (rel_path, mark, score, updated) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(rel_path) DO UPDATE SET mark = ?2, score = ?3, updated = ?4",
                params![path, mark.as_str(), *score as i64, now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Cached metadata, valid only while the file's size and modified time are unchanged.
    pub fn load_meta(&self) -> Result<HashMap<String, (u64, u64, Meta)>> {
        let mut stmt = self.conn.prepare("SELECT rel_path, size, mtime, json FROM meta_v2")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))?;
        let mut out: HashMap<String, (u64, u64, Meta)> = HashMap::new();
        for row in rows {
            let (path, size, mtime, json) = row?;
            if let Ok(meta) = serde_json::from_str::<Meta>(&json) {
                out.insert(path, (size as u64, mtime as u64, meta));
            }
        }
        Ok(out)
    }

    pub fn put_meta(&mut self, rows: &[(String, u64, u64, Meta)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (path, size, mtime, meta) in rows {
            tx.execute(
                "INSERT INTO meta_v2 (rel_path, size, mtime, json) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(rel_path) DO UPDATE SET size = ?2, mtime = ?3, json = ?4",
                params![path, *size as i64, *mtime as i64, serde_json::to_string(meta)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Recognition results, valid only while the file's size and modified time are unchanged.
    pub fn load_analysis(&self) -> Result<HashMap<String, (u64, u64, Analysis)>> {
        let mut stmt = self.conn.prepare("SELECT rel_path, size, mtime, json FROM analysis")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))?;
        let mut out: HashMap<String, (u64, u64, Analysis)> = HashMap::new();
        for row in rows {
            let (path, size, mtime, json) = row?;
            if let Ok(a) = serde_json::from_str::<Analysis>(&json) {
                out.insert(path, (size as u64, mtime as u64, a));
            }
        }
        Ok(out)
    }

    pub fn put_analysis(&mut self, rows: &[(String, u64, u64, Analysis)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (path, size, mtime, a) in rows {
            tx.execute(
                "INSERT INTO analysis (rel_path, size, mtime, json) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(rel_path) DO UPDATE SET size = ?2, mtime = ?3, json = ?4",
                params![path, *size as i64, *mtime as i64, serde_json::to_string(a)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_hidden(&self) -> Result<std::collections::HashSet<String>> {
        let mut stmt = self.conn.prepare("SELECT rel_path FROM hidden")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn set_hidden(&mut self, rows: &[(String, bool)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (path, hide) in rows {
            if *hide {
                tx.execute("INSERT OR IGNORE INTO hidden (rel_path) VALUES (?1)", params![path])?;
            } else {
                tx.execute("DELETE FROM hidden WHERE rel_path = ?1", params![path])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Store a new proposal (its id is assigned here and returned) or update an existing one.
    pub fn load_edits(&self) -> Result<HashMap<String, Edit>> {
        let mut stmt = self.conn.prepare("SELECT rel_path, json FROM edits")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.filter_map(|r| r.ok()).filter_map(|(k, j)| Some((k, serde_json::from_str::<Edit>(&j).ok()?))).collect())
    }

    /// Save or remove edits; `None` or an unedited `Edit` removes the row.
    pub fn set_edits(&mut self, rows: &[(String, Option<Edit>)]) -> Result<()> {
        let now: i64 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let tx = self.conn.transaction()?;
        for (rel, e) in rows {
            match e.as_ref().filter(|e| !e.is_default()) {
                Some(e) => {
                    tx.execute("INSERT OR REPLACE INTO edits (rel_path, json, updated) VALUES (?1, ?2, ?3)", params![rel, serde_json::to_string(e)?, now])?;
                }
                None => {
                    tx.execute("DELETE FROM edits WHERE rel_path = ?1", params![rel])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn save_proposal(&mut self, id: Option<i64>, json: &str) -> Result<i64> {
        match id {
            Some(id) => {
                self.conn.execute("UPDATE proposals SET json = ?2 WHERE id = ?1", params![id, json])?;
                Ok(id)
            }
            None => {
                self.conn.execute("INSERT INTO proposals (json) VALUES (?1)", params![json])?;
                Ok(self.conn.last_insert_rowid())
            }
        }
    }

    pub fn load_proposals(&self) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare("SELECT id, json FROM proposals ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn next_batch(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT COALESCE(MAX(batch), 0) + 1 FROM moves", [], |r| r.get(0))?)
    }

    /// Record a finished move and re-key (or drop) the rows that belong to the photo.
    /// `to_rel` is `None` when the photo left the shoot.
    pub fn record_move(&mut self, batch: i64, files: &[(PathBuf, PathBuf)], from_rel: &str, to_rel: Option<&str>) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (i, (from, to)) in files.iter().enumerate() {
            // Only the first file of a photo carries the shoot-relative names.
            let (fr, tr): (Option<&str>, Option<&str>) = if i == 0 { (Some(from_rel), to_rel) } else { (None, None) };
            tx.execute(
                "INSERT INTO moves (batch, from_path, to_path, from_rel, to_rel) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![batch, from.to_string_lossy(), to.to_string_lossy(), fr, tr],
            )?;
        }
        if to_rel.is_none() {
            // The photo leaves the folder and its mark row goes: keep the mark with the move.
            tx.execute(
                "UPDATE moves SET mark = (SELECT mark FROM marks WHERE rel_path = ?2), score = (SELECT score FROM marks WHERE rel_path = ?2), edit = (SELECT json FROM edits WHERE rel_path = ?2) WHERE batch = ?1 AND from_rel = ?2 AND undone = 0",
                params![batch, from_rel],
            )?;
        }
        rekey(&tx, from_rel, to_rel)?;
        tx.commit()?;
        Ok(())
    }

    /// Files of a batch still to be undone: (from, to, from_rel, to_rel), newest first.
    pub fn batch_moves(&self, batch: i64) -> Result<Vec<(PathBuf, PathBuf, Option<String>, Option<String>)>> {
        let mut stmt = self.conn.prepare("SELECT from_path, to_path, from_rel, to_rel FROM moves WHERE batch = ?1 AND undone = 0 ORDER BY id DESC")?;
        let rows = stmt.query_map(params![batch], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), PathBuf::from(r.get::<_, String>(1)?), r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Returns the mark and stars, and the edits, given back to photos that had left the folder.
    pub fn finish_undo(&mut self, batch: i64, pairs: &[(String, Option<String>)]) -> Result<(Vec<(String, Mark, u8)>, Vec<(String, Edit)>)> {
        let mut back: Vec<(String, Mark, u8)> = Vec::new();
        let mut edits: Vec<(String, Edit)> = Vec::new();
        for (from_rel, _) in pairs.iter().filter(|p| p.1.is_none()) {
            let json: Option<String> = self.conn.query_row("SELECT edit FROM moves WHERE batch = ?1 AND from_rel = ?2 AND undone = 0", params![batch, from_rel], |r| r.get(0)).ok().flatten();
            if let Some(e) = json.and_then(|j| serde_json::from_str::<Edit>(&j).ok()) {
                edits.push((from_rel.clone(), e));
            }
            let row: Option<(Option<String>, Option<i64>)> = self.conn.query_row("SELECT mark, score FROM moves WHERE batch = ?1 AND from_rel = ?2 AND undone = 0", params![batch, from_rel], |r| Ok((r.get(0)?, r.get(1)?))).ok();
            if let Some((Some(mark), score)) = row {
                back.push((from_rel.clone(), Mark::parse(&mark).unwrap_or(Mark::None), score.unwrap_or(0).clamp(0, 5) as u8));
            }
        }
        if !back.is_empty() {
            self.set_marks(&back)?;
        }
        if !edits.is_empty() {
            let rows: Vec<(String, Option<Edit>)> = edits.iter().map(|(r, e)| (r.clone(), Some(e.clone()))).collect();
            self.set_edits(&rows)?;
        }
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE moves SET undone = 1 WHERE batch = ?1", params![batch])?;
        for (from_rel, to_rel) in pairs {
            // Moving back: the photo returns from `to_rel` to `from_rel` (nothing to re-key if it left).
            if let Some(to) = to_rel {
                rekey(&tx, to, Some(from_rel))?;
            }
        }
        tx.commit()?;
        Ok((back, edits))
    }
}

fn rekey(tx: &rusqlite::Transaction, from: &str, to: Option<&str>) -> Result<()> {
    for table in ["marks", "meta_v2", "analysis", "hidden", "edits"] {
        match to {
            Some(to) => {
                tx.execute(&format!("DELETE FROM {table} WHERE rel_path = ?1"), params![to])?;
                tx.execute(&format!("UPDATE {table} SET rel_path = ?2 WHERE rel_path = ?1"), params![from, to])?;
            }
            None => {
                tx.execute(&format!("DELETE FROM {table} WHERE rel_path = ?1"), params![from])?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Edit;

    #[test]
    fn edits_follow_moves_and_undo() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = StateDb::open_at(&dir.path().join("s.sqlite")).unwrap();
        let e = Edit { rotate: 90, exposure: 0.5, ..Edit::default() };
        db.set_edits(&[("a.nef".into(), Some(e.clone()))]).unwrap();
        assert_eq!(db.load_edits().unwrap().get("a.nef"), Some(&e));

        // Inside the folder the row is re-keyed.
        let files = vec![(dir.path().join("a.nef"), dir.path().join("sub/a.nef"))];
        db.record_move(1, &files, "a.nef", Some("sub/a.nef")).unwrap();
        let all = db.load_edits().unwrap();
        assert!(all.get("a.nef").is_none() && all.get("sub/a.nef") == Some(&e));

        // Leaving the folder takes the row with the move; Undo brings it back.
        let out = vec![(dir.path().join("sub/a.nef"), dir.path().join("elsewhere/a.nef"))];
        db.record_move(2, &out, "sub/a.nef", None).unwrap();
        assert!(db.load_edits().unwrap().is_empty());
        let (_marks, edits) = db.finish_undo(2, &[("sub/a.nef".into(), None)]).unwrap();
        assert_eq!(edits, vec![("sub/a.nef".to_string(), e.clone())]);
        assert_eq!(db.load_edits().unwrap().get("sub/a.nef"), Some(&e));

        // A default edit (or none) removes the row.
        db.set_edits(&[("sub/a.nef".into(), Some(Edit::default())), ("x".into(), None)]).unwrap();
        assert!(db.load_edits().unwrap().is_empty());
    }
}
