use crate::models::{BlockKind, FormatKind, IndexedFileMeta, ParsedBlock, ParsedPrgFile, SourceKind};
use rmpv::Value as MsgVal;
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};
use zip::ZipArchive;

const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";
const ZIP_MAGIC: &[u8; 4] = b"PK\x03\x04";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveFileStamp {
    pub prg_size: u64,
    pub prg_mtime_ms: i64,
    pub wal_size: u64,
    pub wal_mtime_ms: i64,
    pub shm_hdr: [u8; 48],
    pub wal_hdr: [u8; 32],
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

impl LiveFileStamp {
    pub fn signature(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}",
            self.prg_size,
            self.prg_mtime_ms,
            self.wal_size,
            self.wal_mtime_ms,
            bytes_to_hex(&self.wal_hdr),
            bytes_to_hex(&self.shm_hdr),
        )
    }

    #[allow(dead_code)]
    pub fn effective_mtime_ms(&self) -> i64 {
        self.prg_mtime_ms.max(self.wal_mtime_ms)
    }
}

fn sidecar_path(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn read_header_prefix<const N: usize>(path: &Path) -> [u8; N] {
    let mut buf = [0u8; N];
    if let Ok(mut f) = File::open(path) {
        let _ = f.read(&mut buf);
    }
    buf
}

/// 零 SQLite 连接读取 `.prg` + `-wal` + `-shm` 头部指纹（< 0.05 ms），
/// 可精确捕捉 Windows NTFS 上已打开 WAL 句柄的每次 SQLite 提交。
pub fn compute_live_file_stamp(path: &Path) -> LiveFileStamp {
    let (prg_size, prg_mtime_ms, _) = file_timestamps_and_size(path);
    let wal_path = sidecar_path(path, "-wal");
    let shm_path = sidecar_path(path, "-shm");

    let (wal_size, wal_mtime_ms) = if wal_path.exists() {
        let (ws, wm, _) = file_timestamps_and_size(&wal_path);
        (ws, wm)
    } else {
        (0, 0)
    };

    let wal_hdr = if wal_size > 0 {
        read_header_prefix::<32>(&wal_path)
    } else {
        [0u8; 32]
    };

    let shm_hdr = if shm_path.exists() {
        read_header_prefix::<48>(&shm_path)
    } else {
        [0u8; 48]
    };

    LiveFileStamp {
        prg_size,
        prg_mtime_ms,
        wal_size,
        wal_mtime_ms,
        shm_hdr,
        wal_hdr,
    }
}

fn build_immutable_sqlite_uri(path: &Path) -> String {
    let mut raw = path.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = raw.strip_prefix("//?/") {
        raw = stripped.to_string();
    }
    let mut encoded = String::with_capacity(raw.len() * 2);
    for b in raw.as_bytes() {
        let ch = *b as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~' | '/' | ':') {
            encoded.push(ch);
        } else {
            encoded.push_str(&format!("%{:02X}", b));
        }
    }
    if encoded.starts_with('/') {
        format!("file:{encoded}?mode=ro&immutable=1")
    } else {
        format!("file:/{encoded}?mode=ro&immutable=1")
    }
}

pub fn detect_format(path: &Path) -> Result<FormatKind, String> {
    let mut file = File::open(path).map_err(|e| format!("无法打开文件 {:?}: {e}", path))?;
    let mut header = [0u8; 16];
    let n = file
        .read(&mut header)
        .map_err(|e| format!("无法读取文件头 {:?}: {e}", path))?;
    if n >= 16 && &header == SQLITE_MAGIC {
        return Ok(FormatKind::V3);
    }
    if n >= 4 && &header[..4] == ZIP_MAGIC {
        return Ok(FormatKind::V2);
    }
    Ok(FormatKind::Unknown)
}

pub fn classify_source_kind(path: &Path) -> SourceKind {
    let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
    if normalized.contains("/.flux-graph/history/") {
        SourceKind::History
    } else if normalized.contains("/.flux-graph/backup-v2/") {
        SourceKind::Backup
    } else {
        SourceKind::Active
    }
}

pub fn file_timestamps_and_size(path: &Path) -> (u64, i64, i64) {
    match std::fs::metadata(path) {
        Ok(meta) => {
            let size = meta.len();
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let ctime = meta
                .created()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(mtime);
            (size, mtime, ctime)
        }
        Err(_) => (0, 0, 0),
    }
}

fn title_and_dir_from_path(path: &Path) -> (String, String) {
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_else(|| {
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Untitled")
        })
        .to_string();
    let dir_path = path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    (title, dir_path)
}

pub fn parse_prg_file(path: &Path) -> Result<ParsedPrgFile, String> {
    let format = detect_format(path)?;
    let (size_bytes, mtime_ms, ctime_ms) = file_timestamps_and_size(path);
    let source_kind = classify_source_kind(path);
    let (title, dir_path) = title_and_dir_from_path(path);
    let path_str = path.to_string_lossy().to_string();

    match format {
        FormatKind::V3 => parse_v3(
            path,
            path_str,
            dir_path,
            title,
            source_kind,
            size_bytes,
            mtime_ms,
            ctime_ms,
        ),
        FormatKind::V2 => parse_v2(
            path,
            path_str,
            dir_path,
            title,
            source_kind,
            size_bytes,
            mtime_ms,
            ctime_ms,
        ),
        FormatKind::Unknown => Err(format!("不支持的 .prg 格式: {:?}", path)),
    }
}

fn parse_v3(
    path: &Path,
    path_str: String,
    dir_path: String,
    title: String,
    source_kind: SourceKind,
    size_bytes: u64,
    mtime_ms: i64,
    ctime_ms: i64,
) -> Result<ParsedPrgFile, String> {
    let wal_path = sidecar_path(path, "-wal");
    let shm_path = sidecar_path(path, "-shm");
    let wal_meta = std::fs::metadata(&wal_path).ok();
    let wal_len = wal_meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let wal_mtime_ms = wal_meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let has_active_sidecar = wal_len > 0 || shm_path.exists();

    // 已关闭且无活跃 -wal/-shm 的文件使用 immutable=1 只读打开，防止产生多余边车文件；
    // 正在 Flux Graph 中打开编辑的文件使用普通只读模式，实时读取 WAL 中的最新提交。
    let conn = if !has_active_sidecar {
        let uri = build_immutable_sqlite_uri(path);
        match Connection::open_with_flags(
            &uri,
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
                | OpenFlags::SQLITE_OPEN_URI,
        ) {
            Ok(c) => c,
            Err(_) => Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .map_err(|e| format!("只读打开 v3 SQLite 失败 {:?}: {e}", path))?,
        }
    } else {
        Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| format!("只读打开 v3 SQLite 失败 {:?}: {e}", path))?
    };
    let _ = conn.busy_timeout(Duration::from_millis(1500));

    let max_entity_updated_at: i64 = conn
        .query_row("SELECT COALESCE(MAX(updated_at), 0) FROM entities", [], |r| r.get(0))
        .unwrap_or(0);
    let effective_mtime_ms = mtime_ms.max(wal_mtime_ms).max(max_entity_updated_at);

    let mut doc_id: Option<String> = None;
    let mut format_version = "3.0.0".to_string();
    let mut readme: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();

    if let Ok(mut stmt) = conn.prepare("SELECT key, value FROM metadata") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for row in rows.flatten() {
                match row.0.as_str() {
                    "docId" if !row.1.trim().is_empty() => doc_id = Some(row.1),
                    "format_version" if !row.1.trim().is_empty() => format_version = row.1,
                    "readme" if !row.1.trim().is_empty() => readme = Some(row.1),
                    "tags_json" => {
                        if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&row.1) {
                            tags = parsed;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let mut entity_count: i64 = 0;
    let mut pen_stroke_count: i64 = 0;
    if let Ok(mut stmt) = conn.prepare("SELECT kind, COUNT(*) FROM entities GROUP BY kind") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for row in rows.flatten() {
                if row.0 == "pen_stroke" {
                    pen_stroke_count += row.1;
                } else {
                    entity_count += row.1;
                }
            }
        }
    }

    let attachment_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM attachments", [], |r| r.get(0))
        .unwrap_or(0);

    struct RawEntity {
        uuid: String,
        kind: String,
        parent_section_uuid: Option<String>,
        text: String,
        details_plain: String,
        props_json: String,
    }

    let mut raw_entities: Vec<RawEntity> = Vec::new();
    let mut section_map: HashMap<String, (String, Option<String>)> = HashMap::new();

    if let Ok(mut stmt) = conn.prepare(
        "SELECT uuid, kind, parent_section_uuid, text, details_plain, props_json
         FROM entities
         WHERE kind != 'pen_stroke'
         ORDER BY y ASC, x ASC, sort_order ASC",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(RawEntity {
                uuid: r.get(0)?,
                kind: r.get(1)?,
                parent_section_uuid: r.get(2)?,
                text: r.get::<_, String>(3).unwrap_or_default(),
                details_plain: r.get::<_, String>(4).unwrap_or_default(),
                props_json: r.get::<_, String>(5).unwrap_or_default(),
            })
        }) {
            for e in rows.flatten() {
                if e.kind == "section" {
                    section_map.insert(
                        e.uuid.clone(),
                        (e.text.trim().to_string(), e.parent_section_uuid.clone()),
                    );
                }
                raw_entities.push(e);
            }
        }
    }

    let resolve_section_path = |start: Option<&str>| -> String {
        let mut parts: Vec<String> = Vec::new();
        let mut visited: HashSet<String> = HashSet::new();
        let mut current = start.map(|s| s.to_string());
        while let Some(uid) = current {
            if !visited.insert(uid.clone()) {
                break;
            }
            if let Some((sec_title, parent)) = section_map.get(&uid) {
                if !sec_title.is_empty() {
                    parts.push(sec_title.clone());
                }
                current = parent.clone();
            } else {
                break;
            }
        }
        parts.reverse();
        parts.join(" > ")
    };

    let mut entity_section_path: HashMap<String, String> = HashMap::new();
    let mut blocks: Vec<ParsedBlock> = Vec::new();
    let mut next_order: i64 = 0;

    let mut push_block = |entity_uuid: Option<String>,
                          kind: BlockKind,
                          section_path: String,
                          label: String,
                          content: String| {
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return;
        }
        blocks.push(ParsedBlock {
            block_order: next_order,
            entity_uuid,
            kind,
            section_path,
            label,
            content: trimmed.to_string(),
        });
        next_order += 1;
    };

    for e in &raw_entities {
        let sec_path = resolve_section_path(e.parent_section_uuid.as_deref());
        entity_section_path.insert(e.uuid.clone(), sec_path.clone());

        match e.kind.as_str() {
            "section" => {
                if !e.text.trim().is_empty() {
                    push_block(
                        Some(e.uuid.clone()),
                        BlockKind::Section,
                        sec_path.clone(),
                        "分组标题".to_string(),
                        e.text.clone(),
                    );
                }
            }
            "url" => {
                let mut url_str = String::new();
                let mut url_title = e.text.trim().to_string();
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&e.props_json) {
                    if let Some(u) = val.get("url").and_then(|v| v.as_str()) {
                        url_str = u.trim().to_string();
                    }
                    if url_title.is_empty() {
                        if let Some(t) = val.get("title").and_then(|v| v.as_str()) {
                            url_title = t.trim().to_string();
                        }
                    }
                }
                let combined = match (url_title.is_empty(), url_str.is_empty()) {
                    (false, false) => format!("{url_title}\n{url_str}"),
                    (false, true) => url_title,
                    (true, false) => url_str,
                    (true, true) => String::new(),
                };
                push_block(
                    Some(e.uuid.clone()),
                    BlockKind::Url,
                    sec_path.clone(),
                    "链接".to_string(),
                    combined,
                );
            }
            "latex" => {
                let mut latex_text = e.text.trim().to_string();
                if latex_text.is_empty() {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&e.props_json) {
                        if let Some(t) = val.get("text").and_then(|v| v.as_str()) {
                            latex_text = t.trim().to_string();
                        }
                    }
                }
                push_block(
                    Some(e.uuid.clone()),
                    BlockKind::Latex,
                    sec_path.clone(),
                    "公式".to_string(),
                    latex_text,
                );
            }
            "image" | "svg" | "media" | "connect_point" => {
                if !e.text.trim().is_empty() {
                    push_block(
                        Some(e.uuid.clone()),
                        BlockKind::Text,
                        sec_path.clone(),
                        kind_display_label(&e.kind),
                        e.text.clone(),
                    );
                }
            }
            _ => {
                if !e.text.trim().is_empty() {
                    push_block(
                        Some(e.uuid.clone()),
                        BlockKind::Text,
                        sec_path.clone(),
                        kind_display_label(&e.kind),
                        e.text.clone(),
                    );
                }
            }
        }

        if !e.details_plain.trim().is_empty() {
            push_block(
                Some(e.uuid.clone()),
                BlockKind::Details,
                sec_path,
                "节点详情".to_string(),
                e.details_plain.clone(),
            );
        }
    }

    // 连线文本
    if let Ok(mut stmt) = conn.prepare(
        "SELECT uuid, text FROM edges WHERE TRIM(text) != '' ORDER BY sort_order ASC",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for (uuid, text) in rows.flatten() {
                push_block(
                    Some(uuid),
                    BlockKind::Edge,
                    String::new(),
                    "连线标注".to_string(),
                    text,
                );
            }
        }
    }

    // 多维表格字段（文本/单选/日期等 val_text）
    if let Ok(mut stmt) = conn.prepare(
        "SELECT c.entity_uuid, COALESCE(tc.name, c.canonical_key), c.val_text
         FROM cell_values c
         LEFT JOIN table_columns tc ON tc.id = c.col_id
         WHERE c.val_text IS NOT NULL AND TRIM(c.val_text) != ''",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }) {
            for (entity_uuid, col_name, val_text) in rows.flatten() {
                let sec_path = entity_section_path
                    .get(&entity_uuid)
                    .cloned()
                    .unwrap_or_default();
                push_block(
                    Some(entity_uuid),
                    BlockKind::TableCell,
                    sec_path,
                    format!("表格 · {}", col_name),
                    val_text,
                );
            }
        }
    }

    // 多维表格多选标签
    if let Ok(mut stmt) = conn.prepare(
        "SELECT m.entity_uuid, COALESCE(tc.name, m.col_id), m.option_name
         FROM cell_multi_options m
         LEFT JOIN table_columns tc ON tc.id = m.col_id
         WHERE TRIM(m.option_name) != ''",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }) {
            // 按 (entity_uuid, col_name) 聚合显示更清爽
            let mut grouped: HashMap<(String, String), Vec<String>> = HashMap::new();
            let mut order: Vec<(String, String)> = Vec::new();
            for (eu, col_name, opt) in rows.flatten() {
                let key = (eu, col_name);
                if !grouped.contains_key(&key) {
                    order.push(key.clone());
                }
                grouped.entry(key).or_default().push(opt);
            }
            for key in order {
                if let Some(opts) = grouped.remove(&key) {
                    let sec_path = entity_section_path.get(&key.0).cloned().unwrap_or_default();
                    push_block(
                        Some(key.0),
                        BlockKind::TableCell,
                        sec_path,
                        format!("表格 · {}", key.1),
                        opts.join("、"),
                    );
                }
            }
        }
    }

    if let Some(rm) = readme {
        push_block(None, BlockKind::Readme, String::new(), "README".to_string(), rm);
    }

    if !tags.is_empty() {
        push_block(
            None,
            BlockKind::Tag,
            String::new(),
            "文档标签".to_string(),
            tags.join("、"),
        );
    }

    let text_char_count: i64 = blocks.iter().map(|b| b.content.chars().count() as i64).sum();

    Ok(ParsedPrgFile {
        meta: IndexedFileMeta {
            path: path_str,
            dir_path,
            title,
            doc_id,
            format_version,
            format_kind: FormatKind::V3,
            source_kind,
            size_bytes,
            mtime_ms: effective_mtime_ms,
            ctime_ms,
            entity_count,
            pen_stroke_count,
            attachment_count,
            text_char_count,
        },
        blocks,
    })
}

fn kind_display_label(kind: &str) -> String {
    match kind {
        "text" => "文本节点".to_string(),
        "section" => "分组标题".to_string(),
        "url" => "链接".to_string(),
        "latex" => "公式".to_string(),
        "image" => "图片说明".to_string(),
        "header_table" => "表格节点".to_string(),
        "reference_block" => "引用块".to_string(),
        _ => "节点".to_string(),
    }
}

fn msgval_get<'a>(map: &'a MsgVal, key: &str) -> Option<&'a MsgVal> {
    if let MsgVal::Map(entries) = map {
        for (k, v) in entries {
            if let Some(ks) = k.as_str() {
                if ks == key {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn msgval_str(map: &MsgVal, key: &str) -> Option<String> {
    msgval_get(map, key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn extract_plate_plain_text_msgpack(val: &MsgVal, out: &mut String) {
    match val {
        MsgVal::Array(items) => {
            for item in items {
                extract_plate_plain_text_msgpack(item, out);
            }
        }
        MsgVal::Map(_) => {
            if let Some(t) = msgval_str(val, "text") {
                if !t.is_empty() {
                    out.push_str(&t);
                }
            }
            if let Some(children) = msgval_get(val, "children") {
                extract_plate_plain_text_msgpack(children, out);
                if msgval_get(val, "type").is_some() && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_v2_stage_value(
    val: &MsgVal,
    section_stack: &mut Vec<String>,
    blocks: &mut Vec<ParsedBlock>,
    next_order: &mut i64,
    entity_count: &mut i64,
    pen_stroke_count: &mut i64,
) {
    let items = match val {
        MsgVal::Array(arr) => arr,
        _ => return,
    };

    for obj in items {
        if !matches!(obj, MsgVal::Map(_)) {
            continue;
        }
        let type_name = msgval_str(obj, "_").unwrap_or_default();
        if type_name == "PenStroke" {
            *pen_stroke_count += 1;
            continue;
        }

        let uuid = msgval_str(obj, "uuid").filter(|s| !s.is_empty());
        let sec_path = section_stack.join(" > ");

        let push = |blocks: &mut Vec<ParsedBlock>,
                    next_order: &mut i64,
                    eu: Option<String>,
                    kind: BlockKind,
                    sp: String,
                    label: &str,
                    content: &str| {
            let trimmed = content.trim();
            if trimmed.is_empty() {
                return;
            }
            blocks.push(ParsedBlock {
                block_order: *next_order,
                entity_uuid: eu,
                kind,
                section_path: sp,
                label: label.to_string(),
                content: trimmed.to_string(),
            });
            *next_order += 1;
        };

        match type_name.as_str() {
            "Section" => {
                *entity_count += 1;
                let text = msgval_str(obj, "text").unwrap_or_default();
                let trimmed = text.trim().to_string();
                if !trimmed.is_empty() {
                    push(
                        blocks,
                        next_order,
                        uuid.clone(),
                        BlockKind::Section,
                        sec_path.clone(),
                        "分组标题",
                        &trimmed,
                    );
                }
                if let Some(details) = msgval_get(obj, "details") {
                    let mut plain = String::new();
                    extract_plate_plain_text_msgpack(details, &mut plain);
                    if !plain.trim().is_empty() {
                        push(
                            blocks,
                            next_order,
                            uuid.clone(),
                            BlockKind::Details,
                            sec_path.clone(),
                            "节点详情",
                            &plain,
                        );
                    }
                }
                let pushed = !trimmed.is_empty();
                if pushed {
                    section_stack.push(trimmed);
                }
                if let Some(children) = msgval_get(obj, "children") {
                    walk_v2_stage_value(
                        children,
                        section_stack,
                        blocks,
                        next_order,
                        entity_count,
                        pen_stroke_count,
                    );
                }
                if pushed {
                    section_stack.pop();
                }
            }
            "LineEdge" | "ArcEdge" | "CubicCatmullRomSplineEdge" | "MultiTargetUndirectedEdge" => {
                if let Some(text) = msgval_str(obj, "text") {
                    push(
                        blocks,
                        next_order,
                        uuid,
                        BlockKind::Edge,
                        sec_path,
                        "连线标注",
                        &text,
                    );
                }
            }
            "UrlNode" => {
                *entity_count += 1;
                let title = msgval_str(obj, "title").unwrap_or_default();
                let url = msgval_str(obj, "url").unwrap_or_default();
                let combined = match (title.trim().is_empty(), url.trim().is_empty()) {
                    (false, false) => format!("{}\n{}", title.trim(), url.trim()),
                    (false, true) => title.trim().to_string(),
                    (true, false) => url.trim().to_string(),
                    (true, true) => String::new(),
                };
                push(
                    blocks,
                    next_order,
                    uuid.clone(),
                    BlockKind::Url,
                    sec_path.clone(),
                    "链接",
                    &combined,
                );
                if let Some(details) = msgval_get(obj, "details") {
                    let mut plain = String::new();
                    extract_plate_plain_text_msgpack(details, &mut plain);
                    push(
                        blocks,
                        next_order,
                        uuid,
                        BlockKind::Details,
                        sec_path,
                        "节点详情",
                        &plain,
                    );
                }
            }
            "LatexNode" => {
                *entity_count += 1;
                if let Some(text) = msgval_str(obj, "text") {
                    push(
                        blocks,
                        next_order,
                        uuid,
                        BlockKind::Latex,
                        sec_path,
                        "公式",
                        &text,
                    );
                }
            }
            _ => {
                *entity_count += 1;
                if let Some(text) = msgval_str(obj, "text") {
                    push(
                        blocks,
                        next_order,
                        uuid.clone(),
                        BlockKind::Text,
                        sec_path.clone(),
                        "文本节点",
                        &text,
                    );
                }
                if let Some(details) = msgval_get(obj, "details") {
                    let mut plain = String::new();
                    extract_plate_plain_text_msgpack(details, &mut plain);
                    push(
                        blocks,
                        next_order,
                        uuid,
                        BlockKind::Details,
                        sec_path,
                        "节点详情",
                        &plain,
                    );
                }
            }
        }
    }
}

fn parse_v2(
    path: &Path,
    path_str: String,
    dir_path: String,
    title: String,
    source_kind: SourceKind,
    size_bytes: u64,
    mtime_ms: i64,
    ctime_ms: i64,
) -> Result<ParsedPrgFile, String> {
    let file = File::open(path).map_err(|e| format!("无法打开 v2 ZIP {:?}: {e}", path))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("无效的 v2 ZIP {:?}: {e}", path))?;

    let mut doc_id: Option<String> = None;
    let mut format_version = "2.x".to_string();
    let mut tags: Vec<String> = Vec::new();
    let mut readme: Option<String> = None;
    let mut attachment_count: i64 = 0;
    let mut stage_bytes: Option<Vec<u8>> = None;

    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if name.starts_with("attachments/") {
            attachment_count += 1;
            continue;
        }
        match name.as_str() {
            "metadata.msgpack" => {
                let mut buf = Vec::new();
                if entry.read_to_end(&mut buf).is_ok() {
                    if let Ok(val) = rmpv::decode::read_value(&mut buf.as_slice()) {
                        if let Some(id) = msgval_str(&val, "docId") {
                            if !id.trim().is_empty() {
                                doc_id = Some(id);
                            }
                        }
                        if let Some(v) = msgval_str(&val, "version") {
                            if !v.trim().is_empty() {
                                format_version = v;
                            }
                        }
                    }
                }
            }
            "tags.msgpack" => {
                let mut buf = Vec::new();
                if entry.read_to_end(&mut buf).is_ok() {
                    if let Ok(MsgVal::Array(arr)) = rmpv::decode::read_value(&mut buf.as_slice()) {
                        for item in arr {
                            if let Some(s) = item.as_str() {
                                if !s.trim().is_empty() {
                                    tags.push(s.to_string());
                                }
                            }
                        }
                    }
                }
            }
            "README.md" => {
                let mut s = String::new();
                if entry.read_to_string(&mut s).is_ok() && !s.trim().is_empty() {
                    readme = Some(s);
                }
            }
            "stage.msgpack" => {
                let mut buf = Vec::new();
                if entry.read_to_end(&mut buf).is_ok() {
                    stage_bytes = Some(buf);
                }
            }
            _ => {}
        }
    }

    let mut blocks: Vec<ParsedBlock> = Vec::new();
    let mut next_order: i64 = 0;
    let mut entity_count: i64 = 0;
    let mut pen_stroke_count: i64 = 0;

    if let Some(bytes) = stage_bytes {
        if let Ok(stage_val) = rmpv::decode::read_value(&mut bytes.as_slice()) {
            let mut section_stack: Vec<String> = Vec::new();
            walk_v2_stage_value(
                &stage_val,
                &mut section_stack,
                &mut blocks,
                &mut next_order,
                &mut entity_count,
                &mut pen_stroke_count,
            );
        }
    }

    if let Some(rm) = readme {
        blocks.push(ParsedBlock {
            block_order: next_order,
            entity_uuid: None,
            kind: BlockKind::Readme,
            section_path: String::new(),
            label: "README".to_string(),
            content: rm.trim().to_string(),
        });
        next_order += 1;
    }

    if !tags.is_empty() {
        blocks.push(ParsedBlock {
            block_order: next_order,
            entity_uuid: None,
            kind: BlockKind::Tag,
            section_path: String::new(),
            label: "文档标签".to_string(),
            content: tags.join("、"),
        });
    }

    let text_char_count: i64 = blocks.iter().map(|b| b.content.chars().count() as i64).sum();

    Ok(ParsedPrgFile {
        meta: IndexedFileMeta {
            path: path_str,
            dir_path,
            title,
            doc_id,
            format_version,
            format_kind: FormatKind::V2,
            source_kind,
            size_bytes,
            mtime_ms,
            ctime_ms,
            entity_count,
            pen_stroke_count,
            attachment_count,
            text_char_count,
        },
        blocks,
    })
}
