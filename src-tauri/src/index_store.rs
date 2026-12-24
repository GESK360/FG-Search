use crate::models::{BlockKind, FormatKind, IndexStatus, IndexedFileMeta, ParsedPrgFile, SourceKind};
use crate::prg_parser::{compute_live_file_stamp, parse_prg_file, LiveFileStamp};
use crate::search_engine::{CachedBlock, IndexedFileEntry};
use rayon::prelude::*;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const DEFAULT_FLUX_DATA_ROOT: &str = r"D:\Library Files D\flux graph";

fn current_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn resolve_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("FG_SEARCH_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let norm = parent.to_string_lossy().to_lowercase();
            if norm.contains("fg search test") {
                return parent.join("data");
            }
        }
    }
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("FG Search")
}

pub fn normalize_path_key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

pub struct IndexStore {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    db_lock: Mutex<()>,
    pub memory: RwLock<Vec<IndexedFileEntry>>,
    pub stamps: RwLock<HashMap<String, LiveFileStamp>>,
    pub stamp_sigs: RwLock<HashMap<String, String>>,
    pub roots: RwLock<Vec<String>>,
    pub indexing: Arc<std::sync::atomic::AtomicBool>,
    pub last_indexed_ms: RwLock<i64>,
}

impl IndexStore {
    pub fn new(data_dir: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| format!("无法创建索引数据目录 {:?}: {e}", data_dir))?;
        let db_path = data_dir.join("fg-search-index.sqlite");
        let conn = Self::open_conn(&db_path)?;
        Self::init_schema(&conn)?;
        let roots = Self::load_or_seed_roots(&conn)?;
        let (entries, stamp_sigs) = Self::load_memory_from_db(&conn)?;
        drop(conn);

        Ok(Self {
            data_dir,
            db_path,
            db_lock: Mutex::new(()),
            memory: RwLock::new(entries),
            stamps: RwLock::new(HashMap::new()),
            stamp_sigs: RwLock::new(stamp_sigs),
            roots: RwLock::new(roots),
            indexing: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            last_indexed_ms: RwLock::new(0),
        })
    }

    fn open_conn(db_path: &Path) -> Result<Connection, String> {
        let conn = Connection::open(db_path)
            .map_err(|e| format!("无法打开索引数据库 {:?}: {e}", db_path))?;
        let _ = conn.busy_timeout(Duration::from_millis(5000));
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -32000;
            ",
        )
        .map_err(|e| format!("配置索引 SQLite PRAGMA 失败: {e}"))?;
        Ok(conn)
    }

    fn init_schema(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS settings (
              key   TEXT PRIMARY KEY,
              value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS files (
              path             TEXT PRIMARY KEY,
              dir_path         TEXT NOT NULL,
              title            TEXT NOT NULL,
              doc_id           TEXT,
              format_version   TEXT NOT NULL,
              format_kind      TEXT NOT NULL,
              source_kind      TEXT NOT NULL,
              size_bytes       INTEGER NOT NULL,
              mtime_ms         INTEGER NOT NULL,
              ctime_ms         INTEGER NOT NULL,
              entity_count     INTEGER NOT NULL,
              pen_stroke_count INTEGER NOT NULL,
              attachment_count INTEGER NOT NULL,
              text_char_count  INTEGER NOT NULL,
              stamp_sig        TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS blocks (
              id           INTEGER PRIMARY KEY AUTOINCREMENT,
              file_path    TEXT NOT NULL REFERENCES files(path) ON DELETE CASCADE,
              block_order  INTEGER NOT NULL,
              entity_uuid  TEXT,
              kind         TEXT NOT NULL,
              section_path TEXT NOT NULL,
              label        TEXT NOT NULL,
              content      TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_blocks_file_order ON blocks(file_path, block_order);

            CREATE VIRTUAL TABLE IF NOT EXISTS blocks_fts USING fts5(
              file_path UNINDEXED,
              content,
              tokenize='trigram'
            );
            ",
        )
        .map_err(|e| format!("初始化索引数据库 Schema 失败: {e}"))?;

        let has_stamp_sig: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('files') WHERE name = 'stamp_sig')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !has_stamp_sig {
            let _ = conn.execute(
                "ALTER TABLE files ADD COLUMN stamp_sig TEXT NOT NULL DEFAULT ''",
                [],
            );
        }
        Ok(())
    }

    fn load_or_seed_roots(conn: &Connection) -> Result<Vec<String>, String> {
        let existing: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'roots_json'",
                [],
                |r| r.get(0),
            )
            .ok();
        if let Some(json) = existing {
            if let Ok(roots) = serde_json::from_str::<Vec<String>>(&json) {
                return Ok(roots);
            }
        }
        let mut defaults = Vec::new();
        if Path::new(DEFAULT_FLUX_DATA_ROOT).is_dir() {
            defaults.push(DEFAULT_FLUX_DATA_ROOT.to_string());
        }
        let json = serde_json::to_string(&defaults).unwrap_or_else(|_| "[]".to_string());
        let _ = conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('roots_json', ?1)",
            params![json],
        );
        Ok(defaults)
    }

    fn load_memory_from_db(
        conn: &Connection,
    ) -> Result<(Vec<IndexedFileEntry>, HashMap<String, String>), String> {
        let mut meta_map: HashMap<String, IndexedFileEntry> = HashMap::new();
        let mut stamp_sigs: HashMap<String, String> = HashMap::new();
        let mut order: Vec<String> = Vec::new();

        {
            let mut stmt = conn
                .prepare(
                    "SELECT path, dir_path, title, doc_id, format_version, format_kind, source_kind,
                            size_bytes, mtime_ms, ctime_ms, entity_count, pen_stroke_count,
                            attachment_count, text_char_count, stamp_sig
                     FROM files
                     ORDER BY mtime_ms DESC",
                )
                .map_err(|e| format!("读取索引文件列表失败: {e}"))?;
            let rows = stmt
                .query_map([], |r| {
                    let path: String = r.get(0)?;
                    let dir_path: String = r.get(1)?;
                    let title: String = r.get(2)?;
                    let doc_id: Option<String> = r.get(3)?;
                    let format_version: String = r.get(4)?;
                    let format_kind = FormatKind::from_db_str(&r.get::<_, String>(5)?);
                    let source_kind = SourceKind::from_db_str(&r.get::<_, String>(6)?);
                    let size_bytes = r.get::<_, i64>(7)?.max(0) as u64;
                    let mtime_ms: i64 = r.get(8)?;
                    let ctime_ms: i64 = r.get(9)?;
                    let entity_count: i64 = r.get(10)?;
                    let pen_stroke_count: i64 = r.get(11)?;
                    let attachment_count: i64 = r.get(12)?;
                    let text_char_count: i64 = r.get(13)?;
                    let stamp_sig: String = r.get::<_, String>(14).unwrap_or_default();
                    Ok((
                        IndexedFileMeta {
                            path,
                            dir_path,
                            title,
                            doc_id,
                            format_version,
                            format_kind,
                            source_kind,
                            size_bytes,
                            mtime_ms,
                            ctime_ms,
                            entity_count,
                            pen_stroke_count,
                            attachment_count,
                            text_char_count,
                        },
                        stamp_sig,
                    ))
                })
                .map_err(|e| format!("遍历索引文件失败: {e}"))?;
            for (meta, sig) in rows.flatten() {
                let key = meta.path.clone();
                if !sig.is_empty() {
                    stamp_sigs.insert(normalize_path_key(&key), sig);
                }
                let title_lower = meta.title.to_lowercase();
                let dir_lower = meta.dir_path.to_lowercase();
                order.push(key.clone());
                meta_map.insert(
                    key,
                    IndexedFileEntry {
                        meta,
                        title_lower,
                        dir_lower,
                        blocks: Vec::new(),
                    },
                );
            }
        }

        if !order.is_empty() {
            let mut stmt = conn
                .prepare(
                    "SELECT file_path, block_order, entity_uuid, kind, section_path, label, content
                     FROM blocks
                     ORDER BY file_path ASC, block_order ASC",
                )
                .map_err(|e| format!("读取索引文本块失败: {e}"))?;
            let rows = stmt
                .query_map([], |r| {
                    let file_path: String = r.get(0)?;
                    let block_order: i64 = r.get(1)?;
                    let entity_uuid: Option<String> = r.get(2)?;
                    let kind = BlockKind::from_db_str(&r.get::<_, String>(3)?);
                    let section_path: String = r.get(4)?;
                    let label: String = r.get(5)?;
                    let content: String = r.get(6)?;
                    Ok((file_path, block_order, entity_uuid, kind, section_path, label, content))
                })
                .map_err(|e| format!("遍历索引文本块失败: {e}"))?;
            for (fp, bo, eu, kind, sp, label, content) in rows.flatten() {
                if let Some(entry) = meta_map.get_mut(&fp) {
                    let content_lower = content.to_lowercase();
                    entry.blocks.push(CachedBlock {
                        block_order: bo,
                        entity_uuid: eu,
                        kind,
                        section_path: sp,
                        label,
                        content,
                        content_lower,
                    });
                }
            }
        }

        let entries = order
            .into_iter()
            .filter_map(|k| meta_map.remove(&k))
            .collect();
        Ok((entries, stamp_sigs))
    }

    pub fn get_roots(&self) -> Vec<String> {
        self.roots.read().map(|r| r.clone()).unwrap_or_default()
    }

    pub fn set_roots(&self, new_roots: Vec<String>) -> Result<Vec<String>, String> {
        let mut deduped: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for r in new_roots {
            let trimmed = r.trim().trim_end_matches(&['\\', '/'][..]).to_string();
            if trimmed.is_empty() {
                continue;
            }
            let key = normalize_path_key(&trimmed);
            if seen.insert(key) {
                deduped.push(trimmed);
            }
        }

        let json = serde_json::to_string(&deduped).map_err(|e| e.to_string())?;
        {
            let _g = self.db_lock.lock().map_err(|_| "DB 锁异常".to_string())?;
            let conn = Self::open_conn(&self.db_path)?;
            conn.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES ('roots_json', ?1)",
                params![json],
            )
            .map_err(|e| format!("保存索引目录失败: {e}"))?;
        }
        if let Ok(mut w) = self.roots.write() {
            *w = deduped.clone();
        }
        Ok(deduped)
    }

    pub fn status(&self) -> IndexStatus {
        let (total, active, history, backup) = match self.memory.read() {
            Ok(mem) => {
                let mut a = 0usize;
                let mut h = 0usize;
                let mut b = 0usize;
                for e in mem.iter() {
                    match e.meta.source_kind {
                        SourceKind::Active => a += 1,
                        SourceKind::History => h += 1,
                        SourceKind::Backup => b += 1,
                    }
                }
                (mem.len(), a, h, b)
            }
            Err(_) => (0, 0, 0, 0),
        };
        IndexStatus {
            indexing: self.indexing.load(std::sync::atomic::Ordering::SeqCst),
            total_files: total,
            active_files: active,
            history_files: history,
            backup_files: backup,
            indexed_roots: self.get_roots(),
            last_indexed_ms: self.last_indexed_ms.read().map(|v| *v).unwrap_or(0),
            data_dir: self.data_dir.to_string_lossy().to_string(),
        }
    }

    fn parsed_to_entry(parsed: ParsedPrgFile) -> IndexedFileEntry {
        let title_lower = parsed.meta.title.to_lowercase();
        let dir_lower = parsed.meta.dir_path.to_lowercase();
        let blocks = parsed
            .blocks
            .into_iter()
            .map(|b| {
                let content_lower = b.content.to_lowercase();
                CachedBlock {
                    block_order: b.block_order,
                    entity_uuid: b.entity_uuid,
                    kind: b.kind,
                    section_path: b.section_path,
                    label: b.label,
                    content: b.content,
                    content_lower,
                }
            })
            .collect();
        IndexedFileEntry {
            meta: parsed.meta,
            title_lower,
            dir_lower,
            blocks,
        }
    }

    fn write_entry_tx(
        tx: &rusqlite::Transaction<'_>,
        parsed: &ParsedPrgFile,
        stamp_sig: &str,
    ) -> Result<(), String> {
        let m = &parsed.meta;
        tx.execute("DELETE FROM blocks_fts WHERE file_path = ?1", params![&m.path])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM blocks WHERE file_path = ?1", params![&m.path])
            .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT OR REPLACE INTO files (
                path, dir_path, title, doc_id, format_version, format_kind, source_kind,
                size_bytes, mtime_ms, ctime_ms, entity_count, pen_stroke_count,
                attachment_count, text_char_count, stamp_sig
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                &m.path,
                &m.dir_path,
                &m.title,
                &m.doc_id,
                &m.format_version,
                m.format_kind.as_str(),
                m.source_kind.as_str(),
                m.size_bytes as i64,
                m.mtime_ms,
                m.ctime_ms,
                m.entity_count,
                m.pen_stroke_count,
                m.attachment_count,
                m.text_char_count,
                stamp_sig,
            ],
        )
        .map_err(|e| e.to_string())?;

        let mut ins_block = tx
            .prepare_cached(
                "INSERT INTO blocks (file_path, block_order, entity_uuid, kind, section_path, label, content)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .map_err(|e| e.to_string())?;
        let mut ins_fts = tx
            .prepare_cached("INSERT INTO blocks_fts (file_path, content) VALUES (?1, ?2)")
            .map_err(|e| e.to_string())?;

        for b in &parsed.blocks {
            ins_block
                .execute(params![
                    &m.path,
                    b.block_order,
                    &b.entity_uuid,
                    b.kind.as_str(),
                    &b.section_path,
                    &b.label,
                    &b.content,
                ])
                .map_err(|e| e.to_string())?;
            ins_fts
                .execute(params![&m.path, &b.content])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// 扫描全部配置目录并做增量同步（`full == true` 时强制重建）。
    pub fn sync_roots(&self, full: bool) -> Result<IndexStatus, String> {
        self.indexing
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let result = self.sync_roots_inner(full);
        self.indexing
            .store(false, std::sync::atomic::Ordering::SeqCst);
        result
    }

    fn sync_roots_inner(&self, full: bool) -> Result<IndexStatus, String> {
        let roots = self.get_roots();
        let mut disk_files: HashMap<String, (PathBuf, LiveFileStamp, String)> = HashMap::new();
        for root in &roots {
            let root_path = Path::new(root);
            if !root_path.exists() {
                continue;
            }
            for entry in WalkDir::new(root_path).into_iter().filter_map(|e| e.ok()) {
                if !entry.file_type().is_file() {
                    continue;
                }
                let p = entry.path();
                let is_prg = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("prg"))
                    .unwrap_or(false);
                if !is_prg {
                    continue;
                }
                let stamp = compute_live_file_stamp(p);
                let sig = stamp.signature();
                let key = normalize_path_key(&p.to_string_lossy());
                disk_files.insert(key, (p.to_path_buf(), stamp, sig));
            }
        }

        let existing_paths: HashMap<String, String> = if full {
            HashMap::new()
        } else {
            self.memory
                .read()
                .map(|mem| {
                    mem.iter()
                        .map(|e| (normalize_path_key(&e.meta.path), e.meta.path.clone()))
                        .collect()
                })
                .unwrap_or_default()
        };

        let existing_sigs: HashMap<String, String> = if full {
            HashMap::new()
        } else {
            self.stamp_sigs
                .read()
                .map(|m| m.clone())
                .unwrap_or_default()
        };

        let mut to_parse: Vec<(PathBuf, LiveFileStamp, String)> = Vec::new();
        for (key, (path, stamp, sig)) in &disk_files {
            match existing_sigs.get(key) {
                Some(old_sig) if old_sig == sig && existing_paths.contains_key(key) => {}
                _ => to_parse.push((path.clone(), stamp.clone(), sig.clone())),
            }
        }

        let mut to_remove: Vec<String> = Vec::new();
        if !full {
            for (key, orig_path) in &existing_paths {
                if !disk_files.contains_key(key) {
                    to_remove.push(orig_path.clone());
                }
            }
        }

        // 先计算变更前指纹，再解析，避免解析期间恰好发生新写入而被误标为最新
        let parsed_results: Vec<(ParsedPrgFile, LiveFileStamp, String)> = to_parse
            .par_iter()
            .filter_map(|(p, stamp, sig)| {
                parse_prg_file(p)
                    .ok()
                    .map(|parsed| (parsed, stamp.clone(), sig.clone()))
            })
            .collect();

        if full || !parsed_results.is_empty() || !to_remove.is_empty() {
            let _g = self.db_lock.lock().map_err(|_| "DB 锁异常".to_string())?;
            let mut conn = Self::open_conn(&self.db_path)?;
            let tx = conn.transaction().map_err(|e| e.to_string())?;
            if full {
                tx.execute_batch("DELETE FROM blocks_fts; DELETE FROM blocks; DELETE FROM files;")
                    .map_err(|e| e.to_string())?;
            } else {
                for rm in &to_remove {
                    tx.execute("DELETE FROM blocks_fts WHERE file_path = ?1", params![rm])
                        .map_err(|e| e.to_string())?;
                    tx.execute("DELETE FROM files WHERE path = ?1", params![rm])
                        .map_err(|e| e.to_string())?;
                }
            }
            for (parsed, _, sig) in &parsed_results {
                Self::write_entry_tx(&tx, parsed, sig)?;
            }
            tx.commit().map_err(|e| e.to_string())?;

            // 更新内存热索引与指纹缓存
            if let Ok(mut stamps) = self.stamps.write() {
                if full {
                    stamps.clear();
                    for (_, stamp, _) in &parsed_results {
                        let _ = stamp;
                    }
                    for (key, (_, stamp, _)) in &disk_files {
                        stamps.insert(key.clone(), stamp.clone());
                    }
                } else {
                    for rm in &to_remove {
                        stamps.remove(&normalize_path_key(rm));
                    }
                    for (parsed, stamp, _) in &parsed_results {
                        stamps.insert(normalize_path_key(&parsed.meta.path), stamp.clone());
                    }
                }
            }
            if let Ok(mut sigs) = self.stamp_sigs.write() {
                if full {
                    sigs.clear();
                    for (parsed, _, sig) in &parsed_results {
                        sigs.insert(normalize_path_key(&parsed.meta.path), sig.clone());
                    }
                } else {
                    for rm in &to_remove {
                        sigs.remove(&normalize_path_key(rm));
                    }
                    for (parsed, _, sig) in &parsed_results {
                        sigs.insert(normalize_path_key(&parsed.meta.path), sig.clone());
                    }
                }
            }
            if let Ok(mut mem) = self.memory.write() {
                if full {
                    mem.clear();
                    for (p, _, _) in parsed_results {
                        mem.push(Self::parsed_to_entry(p));
                    }
                } else {
                    let mut remove_keys: HashSet<String> =
                        to_remove.iter().map(|s| normalize_path_key(s)).collect();
                    for (p, _, _) in &parsed_results {
                        remove_keys.insert(normalize_path_key(&p.meta.path));
                    }
                    mem.retain(|e| !remove_keys.contains(&normalize_path_key(&e.meta.path)));
                    for (p, _, _) in parsed_results {
                        mem.push(Self::parsed_to_entry(p));
                    }
                }
                mem.sort_by(|a, b| b.meta.mtime_ms.cmp(&a.meta.mtime_ms));
            }
        } else if let Ok(mut stamps) = self.stamps.write() {
            if stamps.is_empty() {
                for (key, (_, stamp, _)) in &disk_files {
                    stamps.insert(key.clone(), stamp.clone());
                }
            }
        }

        if let Ok(mut ts) = self.last_indexed_ms.write() {
            *ts = current_unix_ms();
        }
        Ok(self.status())
    }

    /// 供文件监听器调用：仅增量重索引变动的 `.prg` 路径。
    pub fn sync_paths(&self, paths: &[PathBuf]) -> Result<bool, String> {
        if paths.is_empty() {
            return Ok(false);
        }
        let mut unique: HashMap<String, PathBuf> = HashMap::new();
        for p in paths {
            unique.insert(normalize_path_key(&p.to_string_lossy()), p.clone());
        }

        let mut to_remove: Vec<String> = Vec::new();
        let mut to_parse: Vec<(PathBuf, LiveFileStamp, String)> = Vec::new();
        for (_, p) in unique {
            if p.exists() && p.is_file() {
                let stamp = compute_live_file_stamp(&p);
                let sig = stamp.signature();
                to_parse.push((p, stamp, sig));
            } else {
                to_remove.push(p.to_string_lossy().to_string());
            }
        }

        let parsed: Vec<(ParsedPrgFile, LiveFileStamp, String)> = to_parse
            .par_iter()
            .filter_map(|(p, stamp, sig)| {
                parse_prg_file(p)
                    .ok()
                    .map(|item| (item, stamp.clone(), sig.clone()))
            })
            .collect();

        if parsed.is_empty() && to_remove.is_empty() {
            return Ok(false);
        }

        {
            let _g = self.db_lock.lock().map_err(|_| "DB 锁异常".to_string())?;
            let mut conn = Self::open_conn(&self.db_path)?;
            let tx = conn.transaction().map_err(|e| e.to_string())?;
            for rm in &to_remove {
                let _ = tx.execute("DELETE FROM blocks_fts WHERE file_path = ?1", params![rm]);
                let _ = tx.execute("DELETE FROM files WHERE path = ?1", params![rm]);
            }
            for (p, _, sig) in &parsed {
                Self::write_entry_tx(&tx, p, sig)?;
            }
            tx.commit().map_err(|e| e.to_string())?;
        }

        if let Ok(mut stamps) = self.stamps.write() {
            for rm in &to_remove {
                stamps.remove(&normalize_path_key(rm));
            }
            for (p, stamp, _) in &parsed {
                stamps.insert(normalize_path_key(&p.meta.path), stamp.clone());
            }
        }
        if let Ok(mut sigs) = self.stamp_sigs.write() {
            for rm in &to_remove {
                sigs.remove(&normalize_path_key(rm));
            }
            for (p, _, sig) in &parsed {
                sigs.insert(normalize_path_key(&p.meta.path), sig.clone());
            }
        }
        if let Ok(mut mem) = self.memory.write() {
            let mut remove_keys: HashSet<String> =
                to_remove.iter().map(|s| normalize_path_key(s)).collect();
            for (p, _, _) in &parsed {
                remove_keys.insert(normalize_path_key(&p.meta.path));
            }
            mem.retain(|e| !remove_keys.contains(&normalize_path_key(&e.meta.path)));
            for (p, _, _) in parsed {
                mem.push(Self::parsed_to_entry(p));
            }
            mem.sort_by(|a, b| b.meta.mtime_ms.cmp(&a.meta.mtime_ms));
        }

        if let Ok(mut ts) = self.last_indexed_ms.write() {
            *ts = current_unix_ms();
        }
        Ok(true)
    }

    /// 极速轮询检测活跃 `.prg`（及已带 `-wal`/`-shm` 的文件）的实时 SQLite WAL/SHM 提交变化。
    /// 不打开任何 SQLite 连接，通常 < 1 ms 完成。
    pub fn check_live_wal_changes(&self) -> Result<bool, String> {
        let candidates: Vec<(String, PathBuf)> = self
            .memory
            .read()
            .map(|mem| {
                mem.iter()
                    .filter(|e| e.meta.source_kind == SourceKind::Active)
                    .map(|e| {
                        (
                            normalize_path_key(&e.meta.path),
                            PathBuf::from(&e.meta.path),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        if candidates.is_empty() {
            return Ok(false);
        }

        let mut changed: Vec<PathBuf> = Vec::new();
        {
            let stamps_guard = self.stamps.read().ok();
            let sigs_guard = self.stamp_sigs.read().ok();
            for (key, path) in candidates {
                let current = compute_live_file_stamp(&path);
                let is_changed = if let Some(prev) = stamps_guard.as_ref().and_then(|m| m.get(&key))
                {
                    *prev != current
                } else if let Some(prev_sig) = sigs_guard.as_ref().and_then(|m| m.get(&key)) {
                    *prev_sig != current.signature()
                } else {
                    true
                };
                if is_changed {
                    changed.push(path);
                }
            }
        }

        if changed.is_empty() {
            return Ok(false);
        }
        self.sync_paths(&changed)
    }

    pub fn find_entry_by_path(&self, path: &str) -> Option<IndexedFileEntry> {
        let key = normalize_path_key(path);
        self.memory
            .read()
            .ok()
            .and_then(|mem| mem.iter().find(|e| normalize_path_key(&e.meta.path) == key).cloned())
    }
}
