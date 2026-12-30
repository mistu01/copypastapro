//! SQLite database layer for Mistus Copy Pasta.
//! 100% schema- and path-compatible with `%APPDATA%\CopyPasta\copypasta.db`.

use crate::security::{decrypt_string, encrypt_string};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn get_db_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("CopyPasta"))
        .unwrap_or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".copypasta")
        });
    let _ = fs::create_dir_all(&base);
    base.join("copypasta.db")
}

pub fn get_media_dir() -> PathBuf {
    let user_profile = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let pictures = user_profile.join("Pictures");
    let folder = if pictures.exists() {
        pictures.join("CopyPasta")
    } else {
        user_profile.join("Documents").join("CopyPasta")
    };
    let _ = fs::create_dir_all(&folder);
    folder
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageMeta {
    pub hash: String,
    pub image_path: String,
    #[serde(default)]
    pub thumb_path: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default = "default_png")]
    pub format: String,
    #[serde(default)]
    pub source_path: String,
}

fn default_png() -> String {
    "PNG".to_string()
}

#[derive(Debug, Clone)]
pub struct ClipboardItem {
    pub id: i64,
    pub content: String,
    pub content_type: String,
    pub char_count: i64,
    pub is_pinned: bool,
    pub pin_slot: Option<i64>,
    pub is_pill_pinned: bool,
    pub pill_pin_slot: Option<i64>,
    pub created_at: f64,
    pub last_used_at: f64,
    pub last_copied_at: f64,
}

impl ClipboardItem {
    pub fn image_meta(&self) -> Option<ImageMeta> {
        if self.content_type == "image" {
            serde_json::from_str(&self.content).ok()
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub struct TotpAccount {
    pub id: i64,
    pub issuer: String,
    pub account_name: String,
    pub secret: String,
    pub digits: u32,
    pub period: u32,
    pub algorithm: String,
    pub created_at: f64,
}

#[derive(Debug, Clone)]
pub struct ActiveTotp {
    pub secret: String,
    pub issuer: String,
    pub account_name: String,
    pub updated_at: f64,
    pub digits: u32,
    pub period: u32,
}

fn row_to_item(row: &Row<'_>) -> rusqlite::Result<ClipboardItem> {
    let created_at: f64 = row.get::<_, Option<f64>>("created_at")?.unwrap_or(0.0);
    let last_used_at: f64 = row.get::<_, Option<f64>>("last_used_at")?.unwrap_or(created_at);
    let last_copied_at: f64 = row.get::<_, Option<f64>>("last_copied_at")?.unwrap_or(created_at);
    Ok(ClipboardItem {
        id: row.get("id")?,
        content: row.get("content")?,
        content_type: row
            .get::<_, Option<String>>("content_type")?
            .unwrap_or_else(|| "text".to_string()),
        char_count: row.get::<_, Option<i64>>("char_count")?.unwrap_or(0),
        is_pinned: row.get::<_, Option<i64>>("is_pinned")?.unwrap_or(0) != 0,
        pin_slot: row.get("pin_slot")?,
        is_pill_pinned: row.get::<_, Option<i64>>("is_pill_pinned")?.unwrap_or(0) != 0,
        pill_pin_slot: row.get("pill_pin_slot")?,
        created_at,
        last_used_at,
        last_copied_at,
    })
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open_default() -> rusqlite::Result<Self> {
        let path = get_db_path();
        Self::open_path(&path)
    }

    pub fn open_path(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_tables()?;
        db.init_default_settings()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_tables()?;
        db.init_default_settings()?;
        Ok(db)
    }

    fn init_tables(&self) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA cache_size=-8000;
             PRAGMA temp_store=MEMORY;",
        );
        conn.execute(
            "CREATE TABLE IF NOT EXISTS clipboard_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                content TEXT NOT NULL,
                content_type TEXT DEFAULT 'text',
                char_count INTEGER,
                is_pinned INTEGER DEFAULT 0,
                pin_slot INTEGER DEFAULT NULL,
                is_pill_pinned INTEGER DEFAULT 0,
                pill_pin_slot INTEGER DEFAULT NULL,
                created_at REAL,
                last_used_at REAL,
                last_copied_at REAL
            )",
            [],
        )?;
        let _ = conn.execute(
            "ALTER TABLE clipboard_items ADD COLUMN is_pill_pinned INTEGER DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE clipboard_items ADD COLUMN pill_pin_slot INTEGER DEFAULT NULL",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE clipboard_items ADD COLUMN last_copied_at REAL",
            [],
        );
        let _ = conn.execute(
            "UPDATE clipboard_items SET last_copied_at = created_at WHERE last_copied_at IS NULL",
            [],
        );
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_is_pinned ON clipboard_items(is_pinned);
             CREATE INDEX IF NOT EXISTS idx_last_used ON clipboard_items(last_used_at);
             CREATE INDEX IF NOT EXISTS idx_pin_slot ON clipboard_items(pin_slot);
             CREATE INDEX IF NOT EXISTS idx_is_pill_pinned ON clipboard_items(is_pill_pinned);
             CREATE INDEX IF NOT EXISTS idx_pill_pin_slot ON clipboard_items(pill_pin_slot);
             CREATE INDEX IF NOT EXISTS idx_last_copied ON clipboard_items(last_copied_at);",
        )?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS totp_accounts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                issuer TEXT NOT NULL,
                account_name TEXT NOT NULL,
                encrypted_secret BLOB NOT NULL,
                digits INTEGER DEFAULT 6,
                period INTEGER DEFAULT 30,
                algorithm TEXT DEFAULT 'SHA1',
                created_at REAL
            )",
            [],
        )?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT
            )",
            [],
        )?;
        Ok(())
    }

    fn init_default_settings(&self) -> rusqlite::Result<()> {
        let defaults = [
            ("intercept_win_v", "true"),
            ("custom_hotkey_enabled", "true"),
            ("custom_hotkey", "Ctrl+Shift+V"),
            ("floating_bar_enabled", "true"),
            ("floating_bar_opacity", "0.95"),
            ("floating_bar_x", "-1"),
            ("floating_bar_y", "-1"),
            ("auto_paste_on_select", "true"),
            ("selection_c_copy_enabled", "true"),
            ("screenshot_enabled", "true"),
            ("floating_bar_entry_count", "5"),
            ("max_pinned_slots", "20"),
            ("max_history_count", "500"),
            ("screenshot_quality", "standard"),
            ("screenshot_dpi_mode", "standard"),
            ("theme", "dark"),
        ];
        let conn = self.conn.lock().unwrap();
        for (k, v) in defaults {
            conn.execute(
                "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
                params![k, v],
            )?;
        }
        Ok(())
    }

    // ================= Settings =================

    pub fn get_setting(&self, key: &str, default: &str) -> String {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or_else(|| default.to_string())
    }

    pub fn get_bool_setting(&self, key: &str, default: bool) -> bool {
        let def_str = if default { "true" } else { "false" };
        matches!(
            self.get_setting(key, def_str).to_ascii_lowercase().as_str(),
            "true" | "1" | "yes"
        )
    }

    pub fn get_i64_setting(&self, key: &str, default: i64) -> i64 {
        self.get_setting(key, &default.to_string())
            .parse::<i64>()
            .unwrap_or(default)
    }

    pub fn get_f32_setting(&self, key: &str, default: f32) -> f32 {
        self.get_setting(key, &default.to_string())
            .parse::<f32>()
            .unwrap_or(default)
    }

    pub fn set_setting(&self, key: &str, value: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        );
    }

    pub fn set_bool_setting(&self, key: &str, value: bool) {
        self.set_setting(key, if value { "true" } else { "false" });
    }

    // ================= Clipboard Items =================

    pub fn detect_content_type(text: &str) -> &'static str {
        static URL_RE: OnceLock<Regex> = OnceLock::new();
        static EMAIL_RE: OnceLock<Regex> = OnceLock::new();
        static COLOR_RE: OnceLock<Regex> = OnceLock::new();

        let s = text.trim();
        let url_re = URL_RE.get_or_init(|| Regex::new(r"^https?://[^\s]+$").unwrap());
        if url_re.is_match(s) {
            return "url";
        }
        let email_re = EMAIL_RE
            .get_or_init(|| Regex::new(r"^[a-zA-Z0-9_.+-]+@[a-zA-Z0-9-]+\.[a-zA-Z0-9-.]+$").unwrap());
        if email_re.is_match(s) {
            return "email";
        }
        let color_re = COLOR_RE.get_or_init(|| Regex::new(r"^#(?:[0-9a-fA-F]{3}){1,2}$").unwrap());
        if color_re.is_match(s) {
            return "color";
        }
        if s.contains('\n')
            && [
                "def ", "class ", "import ", "function", "const ", "let ", "var ", "SELECT ",
                "<div", "{", "}", "fn ", "pub ", "struct ",
            ]
            .iter()
            .any(|kw| s.contains(kw))
        {
            return "code";
        }
        "text"
    }

    fn cleanup_image_files(content: &str, media_dir: &Path) {
        if let Ok(meta) = serde_json::from_str::<ImageMeta>(content) {
            for p_str in [meta.image_path, meta.thumb_path] {
                if !p_str.is_empty() {
                    let p = Path::new(&p_str);
                    if p.is_file() && p.starts_with(media_dir) {
                        let _ = fs::remove_file(p);
                    }
                }
            }
        }
    }

    pub fn trim_history(&self) -> usize {
        let max_history = self.get_i64_setting("max_history_count", 500).max(10);
        let media_dir = get_media_dir();
        let conn = self.conn.lock().unwrap();

        if let Ok(mut stmt) = conn.prepare(
            "SELECT content, content_type FROM clipboard_items
             WHERE is_pinned = 0 AND is_pill_pinned = 0 AND id NOT IN (
                 SELECT id FROM clipboard_items
                 WHERE is_pinned = 0 AND is_pill_pinned = 0
                 ORDER BY last_used_at DESC
                 LIMIT ?1
             )",
        ) {
            if let Ok(rows) = stmt.query_map(params![max_history], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for (content, ctype) in rows.flatten() {
                    if ctype == "image" {
                        Self::cleanup_image_files(&content, &media_dir);
                    }
                }
            }
        }

        conn.execute(
            "DELETE FROM clipboard_items
             WHERE is_pinned = 0 AND is_pill_pinned = 0 AND id NOT IN (
                 SELECT id FROM clipboard_items
                 WHERE is_pinned = 0 AND is_pill_pinned = 0
                 ORDER BY last_used_at DESC
                 LIMIT ?1
             )",
            params![max_history],
        )
        .unwrap_or(0)
    }

    pub fn add_clipboard_item(&self, content: &str) -> Option<i64> {
        if content.trim().is_empty() {
            return None;
        }
        let now = now_secs();
        let c_type = Self::detect_content_type(content);
        let char_count = content.chars().count() as i64;

        let id = {
            let conn = self.conn.lock().unwrap();
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM clipboard_items WHERE content = ?1",
                    params![content],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten();

            if let Some(item_id) = existing {
                let _ = conn.execute(
                    "UPDATE clipboard_items SET last_used_at = ?1, last_copied_at = ?1 WHERE id = ?2",
                    params![now, item_id],
                );
                return Some(item_id);
            }

            conn.execute(
                "INSERT INTO clipboard_items (content, content_type, char_count, is_pinned, pin_slot, created_at, last_used_at, last_copied_at)
                 VALUES (?1, ?2, ?3, 0, NULL, ?4, ?4, ?4)",
                params![content, c_type, char_count, now],
            )
            .ok()?;
            conn.last_insert_rowid()
        };

        self.trim_history();
        Some(id)
    }

    pub fn add_image_item(&self, meta: &ImageMeta) -> Option<i64> {
        if meta.image_path.is_empty() {
            return None;
        }
        let content = serde_json::to_string(meta).ok()?;
        let now = now_secs();
        let id = {
            let conn = self.conn.lock().unwrap();
            let hash_like = format!("%\"{}\"%", meta.hash);
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM clipboard_items WHERE content_type = 'image' AND content LIKE ?1",
                    params![hash_like],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten();

            let existing = existing.or_else(|| {
                let path_like = format!("%\"{}\"%", meta.image_path);
                conn.query_row(
                    "SELECT id FROM clipboard_items WHERE content_type = 'image' AND content LIKE ?1",
                    params![path_like],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten()
            });

            if let Some(item_id) = existing {
                let _ = conn.execute(
                    "UPDATE clipboard_items SET last_used_at = ?1, last_copied_at = ?1 WHERE id = ?2",
                    params![now, item_id],
                );
                return Some(item_id);
            }

            conn.execute(
                "INSERT INTO clipboard_items (content, content_type, char_count, is_pinned, pin_slot, created_at, last_used_at, last_copied_at)
                 VALUES (?1, 'image', ?2, 0, NULL, ?3, ?3, ?3)",
                params![content, meta.size_bytes as i64, now],
            )
            .ok()?;
            conn.last_insert_rowid()
        };

        self.trim_history();
        Some(id)
    }

    pub fn get_history(&self, search: &str, limit: Option<i64>) -> Vec<ClipboardItem> {
        let lim = limit.unwrap_or_else(|| self.get_i64_setting("max_history_count", 500));
        let conn = self.conn.lock().unwrap();
        let trimmed = search.trim();
        if !trimmed.is_empty() {
            let query = format!("%{trimmed}%");
            let mut stmt = match conn.prepare(
                "SELECT * FROM clipboard_items
                 WHERE is_pinned = 0 AND content LIKE ?1
                 ORDER BY last_used_at DESC, id DESC
                 LIMIT ?2",
            ) {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            };
            stmt.query_map(params![query, lim], row_to_item)
                .map(|iter| iter.flatten().collect())
                .unwrap_or_default()
        } else {
            let mut stmt = match conn.prepare(
                "SELECT * FROM clipboard_items
                 WHERE is_pinned = 0
                 ORDER BY last_used_at DESC, id DESC
                 LIMIT ?1",
            ) {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            };
            stmt.query_map(params![lim], row_to_item)
                .map(|iter| iter.flatten().collect())
                .unwrap_or_default()
        }
    }

    pub fn get_pinned_items(&self) -> Vec<ClipboardItem> {
        let lim = self.get_i64_setting("max_pinned_slots", 20).clamp(1, 50);
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT * FROM clipboard_items
             WHERE is_pinned = 1
             ORDER BY pin_slot ASC, id DESC
             LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map(params![lim], row_to_item)
            .map(|iter| iter.flatten().collect())
            .unwrap_or_default()
    }

    pub fn get_pinned_count(&self) -> usize {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM clipboard_items WHERE is_pinned = 1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize
    }

    pub fn get_pill_pinned_items(&self, limit: Option<i64>) -> Vec<ClipboardItem> {
        let conn = self.conn.lock().unwrap();
        if let Some(lim) = limit {
            let mut stmt = match conn.prepare(
                "SELECT * FROM clipboard_items
                 WHERE is_pill_pinned = 1
                 ORDER BY pill_pin_slot ASC, id DESC
                 LIMIT ?1",
            ) {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            };
            stmt.query_map(params![lim], row_to_item)
                .map(|iter| iter.flatten().collect())
                .unwrap_or_default()
        } else {
            let mut stmt = match conn.prepare(
                "SELECT * FROM clipboard_items
                 WHERE is_pill_pinned = 1
                 ORDER BY pill_pin_slot ASC, id DESC",
            ) {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            };
            stmt.query_map([], row_to_item)
                .map(|iter| iter.flatten().collect())
                .unwrap_or_default()
        }
    }

    /// Unpinned items on the LEFT (ordered by `last_copied_at DESC`), pill-pinned items on the RIGHT.
    pub fn get_floating_bar_items(&self, bar_limit: i64) -> Vec<ClipboardItem> {
        let bar_limit = bar_limit.clamp(1, 10);
        let max_pinned = bar_limit.min(5);
        let pinned = self.get_pill_pinned_items(Some(max_pinned));
        let all_pinned_ids: Vec<i64> = self
            .get_pill_pinned_items(None)
            .into_iter()
            .map(|i| i.id)
            .collect();

        let remaining = (bar_limit - pinned.len() as i64).max(0);
        let mut unpinned = Vec::new();
        if remaining > 0 {
            let conn = self.conn.lock().unwrap();
            if all_pinned_ids.is_empty() {
                if let Ok(mut stmt) = conn.prepare(
                    "SELECT * FROM clipboard_items
                     ORDER BY COALESCE(last_copied_at, created_at, id) DESC, id DESC
                     LIMIT ?1",
                ) {
                    if let Ok(rows) = stmt.query_map(params![remaining], row_to_item) {
                        unpinned = rows.flatten().collect();
                    }
                }
            } else {
                let id_list: String = all_pinned_ids
                    .iter()
                    .map(|id| id.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                let sql = format!(
                    "SELECT * FROM clipboard_items
                     WHERE id NOT IN ({id_list})
                     ORDER BY COALESCE(last_copied_at, created_at, id) DESC, id DESC
                     LIMIT ?1"
                );
                if let Ok(mut stmt) = conn.prepare(&sql) {
                    if let Ok(rows) = stmt.query_map(params![remaining], row_to_item) {
                        unpinned = rows.flatten().collect();
                    }
                }
            }
        }

        unpinned.extend(pinned);
        unpinned
    }

    pub fn pin_item(&self, item_id: i64) -> (bool, String) {
        let max_slots = self.get_i64_setting("max_pinned_slots", 20).clamp(1, 50);
        let conn = self.conn.lock().unwrap();
        let row: Option<(i64, Option<i64>)> = conn
            .query_row(
                "SELECT is_pinned, pin_slot FROM clipboard_items WHERE id = ?1",
                params![item_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();

        let Some((is_pinned, pin_slot)) = row else {
            return (false, "Item not found.".to_string());
        };
        if is_pinned != 0 {
            return (
                true,
                format!("Already pinned to slot #{}.", pin_slot.unwrap_or(1)),
            );
        }

        let used_slots: Vec<i64> = conn
            .prepare("SELECT pin_slot FROM clipboard_items WHERE is_pinned = 1")
            .ok()
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, Option<i64>>(0))
                    .ok()
                    .map(|it| it.flatten().flatten().collect())
            })
            .unwrap_or_default();

        if used_slots.len() as i64 >= max_slots {
            return (
                false,
                format!("Maximum of {max_slots} pinned items reached. Unpin one first."),
            );
        }

        let available = (1..=max_slots)
            .find(|slot| !used_slots.contains(slot))
            .unwrap_or(max_slots);

        let _ = conn.execute(
            "UPDATE clipboard_items SET is_pinned = 1, pin_slot = ?1, last_used_at = ?2 WHERE id = ?3",
            params![available, now_secs(), item_id],
        );
        (true, format!("Pinned to slot #{available}."))
    }

    pub fn unpin_item(&self, item_id: i64) -> bool {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE clipboard_items SET is_pinned = 0, pin_slot = NULL WHERE id = ?1",
            params![item_id],
        )
        .unwrap_or(0)
            > 0
    }

    fn swap_slot_column(
        &self,
        flag_col: &str,
        slot_col: &str,
        item_a_id: i64,
        item_b_id: i64,
    ) -> bool {
        if item_a_id == item_b_id {
            return true;
        }
        let mut conn = self.conn.lock().unwrap();
        let Ok(tx) = conn.transaction() else {
            return false;
        };
        let select_sql = format!(
            "SELECT id, {slot_col} FROM clipboard_items WHERE {flag_col} = 1 ORDER BY {slot_col} ASC, id DESC"
        );
        let mut rows: Vec<(i64, Option<i64>)> = {
            let Ok(mut stmt) = tx.prepare(&select_sql) else {
                return false;
            };
            let collected = match stmt.query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
            }) {
                Ok(it) => it.flatten().collect(),
                Err(_) => return false,
            };
            collected
        };
        let Some(pos_a) = rows.iter().position(|(id, _)| *id == item_a_id) else {
            return false;
        };
        let Some(pos_b) = rows.iter().position(|(id, _)| *id == item_b_id) else {
            return false;
        };
        let update_sql = format!("UPDATE clipboard_items SET {slot_col} = ?1 WHERE id = ?2");
        if let (Some(sa), Some(sb)) = (rows[pos_a].1, rows[pos_b].1) {
            if sa != sb {
                if tx.execute(&update_sql, params![sb, item_a_id]).is_err()
                    || tx.execute(&update_sql, params![sa, item_b_id]).is_err()
                {
                    return false;
                }
                return tx.commit().is_ok();
            }
        }
        // Fallback when either slot is NULL or duplicates exist: swap positions and renumber 1..=len
        rows.swap(pos_a, pos_b);
        for (idx, (id, _)) in rows.iter().enumerate() {
            if tx.execute(&update_sql, params![(idx + 1) as i64, *id]).is_err() {
                return false;
            }
        }
        tx.commit().is_ok()
    }

    pub fn swap_pinned_slots(&self, item_a_id: i64, item_b_id: i64) -> bool {
        self.swap_slot_column("is_pinned", "pin_slot", item_a_id, item_b_id)
    }

    pub fn swap_pill_pinned_slots(&self, item_a_id: i64, item_b_id: i64) -> bool {
        self.swap_slot_column("is_pill_pinned", "pill_pin_slot", item_a_id, item_b_id)
    }

    pub fn pin_pill_item(&self, item_id: i64, max_limit: i64) -> (bool, String) {
        let conn = self.conn.lock().unwrap();
        let row: Option<(i64, Option<i64>)> = conn
            .query_row(
                "SELECT is_pill_pinned, pill_pin_slot FROM clipboard_items WHERE id = ?1",
                params![item_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();

        let Some((is_pinned, slot)) = row else {
            return (false, "Item not found.".to_string());
        };
        if is_pinned != 0 {
            return (
                true,
                format!("Already pinned to pill slot #{}.", slot.unwrap_or(1)),
            );
        }

        let used_slots: Vec<i64> = conn
            .prepare("SELECT pill_pin_slot FROM clipboard_items WHERE is_pill_pinned = 1")
            .ok()
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, Option<i64>>(0))
                    .ok()
                    .map(|it| it.flatten().flatten().collect())
            })
            .unwrap_or_default();

        if used_slots.len() as i64 >= max_limit {
            return (
                false,
                format!("Pill bar allows up to {max_limit} pinned items."),
            );
        }

        let available = (1..=max_limit)
            .find(|s| !used_slots.contains(s))
            .unwrap_or(1);

        let _ = conn.execute(
            "UPDATE clipboard_items SET is_pill_pinned = 1, pill_pin_slot = ?1 WHERE id = ?2",
            params![available, item_id],
        );
        (true, format!("Pinned to pill slot #{available}."))
    }

    pub fn unpin_pill_item(&self, item_id: i64) -> bool {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE clipboard_items SET is_pill_pinned = 0, pill_pin_slot = NULL WHERE id = ?1",
            params![item_id],
        )
        .unwrap_or(0)
            > 0
    }

    pub fn touch_item(&self, item_id: i64) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "UPDATE clipboard_items SET last_used_at = ?1 WHERE id = ?2",
            params![now_secs(), item_id],
        );
    }

    pub fn delete_item(&self, item_id: i64) -> bool {
        let media_dir = get_media_dir();
        let conn = self.conn.lock().unwrap();
        if let Ok(Some((content, ctype))) = conn
            .query_row(
                "SELECT content, content_type FROM clipboard_items WHERE id = ?1",
                params![item_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
        {
            if ctype == "image" {
                Self::cleanup_image_files(&content, &media_dir);
            }
        }
        conn.execute("DELETE FROM clipboard_items WHERE id = ?1", params![item_id])
            .unwrap_or(0)
            > 0
    }

    pub fn clear_unpinned_history(&self) -> usize {
        let media_dir = get_media_dir();
        let conn = self.conn.lock().unwrap();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT content, content_type FROM clipboard_items WHERE is_pinned = 0 AND is_pill_pinned = 0",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for (content, ctype) in rows.flatten() {
                    if ctype == "image" {
                        Self::cleanup_image_files(&content, &media_dir);
                    }
                }
            }
        }
        conn.execute(
            "DELETE FROM clipboard_items WHERE is_pinned = 0 AND is_pill_pinned = 0",
            [],
        )
        .unwrap_or(0)
    }

    // ================= 2FA TOTP Accounts =================

    pub fn add_totp_account(
        &self,
        issuer: &str,
        account_name: &str,
        secret: &str,
        digits: u32,
        period: u32,
        algorithm: &str,
    ) -> Result<i64, String> {
        let desc = format!("CopyPasta 2FA: {issuer} ({account_name})");
        let enc = encrypt_string(secret, &desc)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO totp_accounts (issuer, account_name, encrypted_secret, digits, period, algorithm, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                issuer.trim(),
                account_name.trim(),
                enc,
                digits as i64,
                period as i64,
                algorithm,
                now_secs()
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    pub fn get_totp_accounts(&self) -> Vec<TotpAccount> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT id, issuer, account_name, encrypted_secret, digits, period, algorithm, created_at
             FROM totp_accounts ORDER BY issuer ASC, account_name ASC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            let enc: Vec<u8> = r.get(3)?;
            let secret = decrypt_string(&enc).unwrap_or_default();
            Ok(TotpAccount {
                id: r.get(0)?,
                issuer: r.get(1)?,
                account_name: r.get(2)?,
                secret,
                digits: r.get::<_, Option<i64>>(4)?.unwrap_or(6) as u32,
                period: r.get::<_, Option<i64>>(5)?.unwrap_or(30) as u32,
                algorithm: r
                    .get::<_, Option<String>>(6)?
                    .unwrap_or_else(|| "SHA1".to_string()),
                created_at: r.get::<_, Option<f64>>(7)?.unwrap_or(0.0),
            })
        });
        rows.map(|it| it.flatten().collect()).unwrap_or_default()
    }

    pub fn delete_totp_account(&self, account_id: i64) -> bool {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM totp_accounts WHERE id = ?1",
            params![account_id],
        )
        .unwrap_or(0)
            > 0
    }

    // ================= Active / Live 2FA Key =================

    pub fn set_active_totp(&self, secret: &str, issuer: &str, account_name: &str) -> bool {
        if secret.is_empty() {
            return false;
        }
        let Ok(enc) = encrypt_string(secret, "CopyPasta Active 2FA") else {
            return false;
        };
        let enc_b64 = BASE64.encode(enc);
        self.set_setting("active_totp_secret", &enc_b64);
        self.set_setting("active_totp_issuer", issuer);
        self.set_setting("active_totp_account", account_name);
        self.set_setting("active_totp_updated_at", &now_secs().to_string());
        true
    }

    pub fn get_active_totp(&self) -> Option<ActiveTotp> {
        let enc_b64 = self.get_setting("active_totp_secret", "");
        if enc_b64.is_empty() {
            return None;
        }
        let enc = BASE64.decode(enc_b64.as_bytes()).ok()?;
        let secret = decrypt_string(&enc).ok()?;
        if secret.is_empty() {
            return None;
        }
        Some(ActiveTotp {
            secret,
            issuer: self.get_setting("active_totp_issuer", "Auto-Detected"),
            account_name: self.get_setting("active_totp_account", "Live Key"),
            updated_at: self.get_f32_setting("active_totp_updated_at", 0.0) as f64,
            digits: 6,
            period: 30,
        })
    }

    pub fn clear_active_totp(&self) {
        self.set_setting("active_totp_secret", "");
        self.set_setting("active_totp_issuer", "");
        self.set_setting("active_totp_account", "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_pin_and_order() {
        let db = Database::open_in_memory().unwrap();
        let a = db.add_clipboard_item("hello world").unwrap();
        let b = db.add_clipboard_item("https://example.com").unwrap();
        assert_eq!(db.get_history("", None).len(), 2);

        let (ok, _) = db.pin_item(a);
        assert!(ok);
        let hist = db.get_history("", None);
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].id, b);
        assert_eq!(hist[0].content_type, "url");
        let pinned = db.get_pinned_items();
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].id, a);
    }

    #[test]
    fn test_swap_pinned_and_pill_slots() {
        let db = Database::open_in_memory().unwrap();
        let a = db.add_clipboard_item("alpha").unwrap();
        let b = db.add_clipboard_item("beta").unwrap();
        let c = db.add_clipboard_item("gamma").unwrap();

        assert!(db.pin_item(a).0);
        assert!(db.pin_item(b).0);
        assert!(db.pin_item(c).0);
        assert_eq!(db.get_pinned_count(), 3);

        // Swap #1 (alpha) and #3 (gamma)
        assert!(db.swap_pinned_slots(a, c));
        let pinned: Vec<i64> = db.get_pinned_items().into_iter().map(|i| i.id).collect();
        assert_eq!(pinned, vec![c, b, a]);

        // Max pinned entries limits displayed items without deleting them
        db.set_setting("max_pinned_slots", "2");
        assert_eq!(db.get_pinned_items().len(), 2);
        assert_eq!(db.get_pinned_count(), 3);
        assert!(!db.pin_item(db.add_clipboard_item("delta").unwrap()).0);

        // Pill bar drag-and-drop swap
        assert!(db.pin_pill_item(a, 5).0);
        assert!(db.pin_pill_item(b, 5).0);
        assert!(db.swap_pill_pinned_slots(a, b));
        let pill_ids: Vec<i64> = db
            .get_pill_pinned_items(None)
            .into_iter()
            .map(|i| i.id)
            .collect();
        assert_eq!(pill_ids, vec![b, a]);
    }
}
