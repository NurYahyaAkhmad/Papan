//! Penyimpanan lokal Papan. Semua penulisan melalui satu koneksi.
use rusqlite::{
    backup::{Backup, StepResult},
    Connection, OptionalExtension, TransactionBehavior,
};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct Store {
    db: Connection,
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(error)?;
        let path = dir.join("papan.sqlite3");
        let existing = path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0);
        let db = Connection::open(&path).map_err(error)?;
        db.busy_timeout(Duration::from_millis(500)).map_err(error)?;
        // Ambil salinan konsisten sebelum mengubah skema. Kegagalan menulis
        // cadangan tidak boleh mencegah pengguna membuka papan yang sehat.
        if existing {
            if let Err(e) = backup_daily(&db, &dir.join("backups")) {
                eprintln!("Papan gagal membuat cadangan harian. {e}");
            }
        }
        db.execute_batch(
            "PRAGMA journal_mode = DELETE;
             PRAGMA synchronous = EXTRA;
             CREATE TABLE IF NOT EXISTS board (
                 slot INTEGER PRIMARY KEY CHECK (slot IN (0, 1)),
                 json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS images (
                 id INTEGER PRIMARY KEY,
                 bytes BLOB NOT NULL
             );",
        )
        .map_err(error)?;
        Ok(Self { db })
    }

    pub fn load(&self) -> Result<Option<String>, String> {
        self.db
            .query_row("SELECT json FROM board WHERE slot = 0", [], |r| r.get(0))
            .optional()
            .map_err(error)
    }

    /// Slot 0 memuat kondisi aktif, slot 1 menyimpan revisi berbeda terakhir.
    pub fn save(&mut self, json: &str) -> Result<(), String> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        tx.execute(
            "INSERT OR REPLACE INTO board(slot, json)
             SELECT 1, json FROM board WHERE slot = 0 AND json <> ?1",
            [json],
        )
        .map_err(error)?;
        tx.execute(
            "INSERT OR REPLACE INTO board(slot, json) VALUES(0, ?1)",
            [json],
        )
        .map_err(error)?;
        tx.commit().map_err(error)?;
        // Cleanup is best-effort: the board is already saved.
        if let Err(e) = self.prune_orphan_images(json) {
            eprintln!("Papan gagal membersihkan gambar yatim. {e}");
        }
        Ok(())
    }

    fn prune_orphan_images(&mut self, current: &str) -> Result<(), String> {
        // Keep images referenced by either revision so undo and restore still work.
        let mut used = Vec::new();
        collect_image_ids(current, &mut used);
        if let Ok(Some(prev)) = self.load_slot(1) {
            collect_image_ids(&prev, &mut used);
        }
        let mut stmt = self.db.prepare("SELECT id FROM images").map_err(error)?;
        let rows = stmt.query_map([], |r| r.get::<_, i64>(0)).map_err(error)?;
        let mut orphan = Vec::new();
        for row in rows {
            let id = row.map_err(error)?;
            if !used.contains(&id) {
                orphan.push(id);
            }
        }
        drop(stmt);
        if orphan.is_empty() {
            return Ok(());
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        for id in &orphan {
            tx.execute("DELETE FROM images WHERE id = ?1", [id])
                .map_err(error)?;
        }
        tx.commit().map_err(error)?;
        self.db.execute_batch("VACUUM").map_err(error)?;
        Ok(())
    }

    fn load_slot(&self, slot: i32) -> Result<Option<String>, String> {
        self.db
            .query_row("SELECT json FROM board WHERE slot = ?1", [slot], |r| {
                r.get(0)
            })
            .optional()
            .map_err(error)
    }

    pub fn put_image(&self, bytes: &[u8]) -> Result<i64, String> {
        self.db
            .execute("INSERT INTO images(bytes) VALUES(?1)", [bytes])
            .map_err(error)?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn image(&self, id: i64) -> Result<Vec<u8>, String> {
        self.db
            .query_row("SELECT bytes FROM images WHERE id = ?1", [id], |r| r.get(0))
            .map_err(error)
    }
}

fn collect_image_ids(json: &str, out: &mut Vec<i64>) {
    // Photo items store their image as `"id":<n>` in the serialized board.
    let mut rest = json;
    while let Some(pos) = rest.find("\"id\":") {
        rest = &rest[pos + 5..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(id) = digits.parse::<i64>() {
            out.push(id);
        }
        rest = &rest[digits.len()..];
    }
}

fn backup_daily(db: &Connection, dir: &Path) -> Result<(), String> {
    let day: String = db
        .query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))
        .map_err(error)?;
    let dest = dir.join(format!("papan-{day}.sqlite3"));
    if dest.is_file() {
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(error)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(error)?
        .as_nanos();
    let temp = dir.join(format!("snapshot-{}-{nonce}.tmp", std::process::id()));
    fs::File::create_new(&temp).map_err(error)?;
    let result = (|| {
        let mut to = Connection::open(&temp).map_err(error)?;
        {
            let backup = Backup::new(db, &mut to).map_err(error)?;
            if !matches!(backup.step(-1).map_err(error)?, StepResult::Done) {
                return Err("Basis data sedang dipakai.".to_owned());
            }
        }
        let check: String = to
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(error)?;
        if check != "ok" {
            return Err("Pemeriksaan integritas cadangan gagal.".to_owned());
        }
        to.close().map_err(|(_, e)| error(e))?;
        fs::rename(&temp, &dest).map_err(error)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    // Jangan hapus cadangan lama hingga salinan baru lengkap dan terverifikasi.
    let mut snapshots = Vec::new();
    for entry in fs::read_dir(dir).map_err(error)? {
        let entry = entry.map_err(error)?;
        if entry.file_type().map_err(error)?.is_file()
            && is_snapshot(&entry.file_name().to_string_lossy())
        {
            snapshots.push(entry.path());
        }
    }
    snapshots.sort_unstable();
    for old in snapshots.iter().rev().skip(3) {
        if *old != dest {
            fs::remove_file(old).map_err(error)?;
        }
    }
    Ok(())
}

fn is_snapshot(name: &str) -> bool {
    let Some(date) = name
        .strip_prefix("papan-")
        .and_then(|s| s.strip_suffix(".sqlite3"))
    else {
        return false;
    };
    date.len() == 10
        && date.bytes().enumerate().all(|(i, c)| match i {
            4 | 7 => c == b'-',
            _ => c.is_ascii_digit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "papan-store-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            // Direktori ini dibuat eksklusif oleh satu pengujian.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn persists_board_images_and_previous_revision() {
        let test = Fixture::new();
        let mut store = Store::open(&test.0).unwrap();
        assert_eq!(store.load().unwrap(), None);
        // Save the empty revision first so prune cannot drop the image yet.
        store.save("{}").unwrap();
        let id = store.put_image(&[0, 254, 128, 1]).unwrap();
        // Reference the image so prune keeps it; the JSON shape is only a marker.
        let json = format!(r#"{{"teks":"☑ Selayar 360°","id":{id}}}"#);
        let json = json.as_str();
        store.save(json).unwrap();
        store.save(json).unwrap();
        drop(store);
        let store = Store::open(&test.0).unwrap();
        assert_eq!(store.load().unwrap().as_deref(), Some(json));
        assert_eq!(store.image(id).unwrap(), [0, 254, 128, 1]);
        assert!(store.image(id + 1).is_err());
        let prev: String = store
            .db
            .query_row("SELECT json FROM board WHERE slot = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(prev, "{}");
    }

    #[test]
    fn prune_keeps_referenced_images_and_drops_orphans() {
        let test = Fixture::new();
        let mut store = Store::open(&test.0).unwrap();
        let kept = store.put_image(&[1, 2, 3]).unwrap();
        let orphan = store.put_image(&[4, 5, 6]).unwrap();
        // Photo with id `kept`; `orphan` is referenced by neither revision.
        store
            .save(&format!(
                r#"{{"items":[{{"k":{{"Photo":{{"id":{kept}}}}}}}]}}"#
            ))
            .unwrap();
        assert_eq!(store.image(kept).unwrap(), [1, 2, 3]);
        assert!(store.image(orphan).is_err());
    }

    #[test]
    fn failed_transaction_keeps_both_slots() {
        let test = Fixture::new();
        let mut store = Store::open(&test.0).unwrap();
        store.save("[1]").unwrap();
        store.save("[2]").unwrap();
        store
            .db
            .execute_batch(
                "CREATE TRIGGER fail BEFORE INSERT ON board WHEN new.slot = 0
             BEGIN SELECT RAISE(ABORT, 'test'); END;",
            )
            .unwrap();
        assert!(store.save("[3]").is_err());
        assert_eq!(store.load().unwrap().as_deref(), Some("[2]"));
        let prev: String = store
            .db
            .query_row("SELECT json FROM board WHERE slot = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(prev, "[1]");
    }

    #[test]
    fn daily_snapshot_contains_images_and_rolls_over() {
        let test = Fixture::new();
        let backups = test.0.join("backups");
        let mut store = Store::open(&test.0).unwrap();
        let id = store.put_image(&[9, 0, 7]).unwrap();
        // Reference the image so prune keeps it through the snapshot cycle.
        store.save(&format!(r#"{{"id":{id}}}"#)).unwrap();
        drop(store);
        fs::create_dir(&backups).unwrap();
        for day in 1..=3 {
            fs::write(backups.join(format!("papan-2000-01-0{day}.sqlite3")), []).unwrap();
        }
        let keep = backups.join("papan-manual.sqlite3");
        fs::write(&keep, []).unwrap();
        let mut store = Store::open(&test.0).unwrap();
        store.save("[2]").unwrap();
        drop(store);
        let _store = Store::open(&test.0).unwrap();
        assert!(keep.exists());
        assert!(!backups.join("papan-2000-01-01.sqlite3").exists());
        let mut files: Vec<_> = fs::read_dir(backups)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| is_snapshot(p.file_name().unwrap().to_str().unwrap()))
            .collect();
        assert_eq!(files.len(), 3);
        files.sort();
        let snap = Store {
            db: Connection::open(files.last().unwrap()).unwrap(),
        };
        assert_eq!(
            snap.load().unwrap().as_deref(),
            Some(format!(r#"{{"id":{id}}}"#).as_str())
        );
        assert_eq!(snap.image(id).unwrap(), [9, 0, 7]);
    }

    #[test]
    fn backup_failure_does_not_block_startup() {
        let test = Fixture::new();
        let mut store = Store::open(&test.0).unwrap();
        store.save("{}").unwrap();
        drop(store);
        fs::write(test.0.join("backups"), b"occupied").unwrap();
        let store = Store::open(&test.0).unwrap();
        assert_eq!(store.load().unwrap().as_deref(), Some("{}"));
    }
}
