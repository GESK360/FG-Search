mod deep_link;
mod index_store;
mod models;
mod prg_parser;
mod search_engine;
mod watcher;

use index_store::{resolve_data_dir, IndexStore};
use models::{FilePreviewResponse, IndexStatus, SearchFilesResponse, SearchQuery};
use search_engine::{build_file_preview, search_files};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use watcher::WatcherManager;

struct AppState {
    store: Arc<IndexStore>,
    watcher: Arc<WatcherManager>,
}

static WINDOW_SEQ: AtomicU64 = AtomicU64::new(2);

fn encode_url_component(input: &str) -> String {
    let mut out = String::new();
    for b in input.as_bytes() {
        let ch = *b as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn spawn_search_window(app: &AppHandle, initial_query: Option<String>) -> Result<String, String> {
    let seq = WINDOW_SEQ.fetch_add(1, Ordering::Relaxed);
    let label = format!("search-{seq}");
    let url = match initial_query {
        Some(q) if !q.trim().is_empty() => {
            format!("index.html?q={}", encode_url_component(q.trim()))
        }
        _ => "index.html".to_string(),
    };
    WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title("FG Search")
        .inner_size(1280.0, 820.0)
        .min_inner_size(920.0, 580.0)
        .center()
        .decorations(true)
        .resizable(true)
        .build()
        .map_err(|e| format!("创建新窗口失败: {e}"))?;
    Ok(label)
}

#[tauri::command]
fn get_index_status(state: State<'_, AppState>) -> IndexStatus {
    state.store.status()
}

#[tauri::command]
fn get_roots(state: State<'_, AppState>) -> Vec<String> {
    state.store.get_roots()
}

#[tauri::command]
async fn set_roots(
    app: AppHandle,
    state: State<'_, AppState>,
    roots: Vec<String>,
) -> Result<IndexStatus, String> {
    state.store.set_roots(roots)?;
    state.watcher.restart(app.clone(), state.store.clone());
    let store = state.store.clone();
    let app_clone = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || store.sync_roots(false))
        .await
        .map_err(|e| e.to_string())??;
    let _ = app_clone.emit("index:updated", status.clone());
    Ok(status)
}

#[tauri::command]
async fn trigger_reindex(
    app: AppHandle,
    state: State<'_, AppState>,
    full: bool,
) -> Result<IndexStatus, String> {
    let store = state.store.clone();
    let app_clone = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || store.sync_roots(full))
        .await
        .map_err(|e| e.to_string())??;
    let _ = app_clone.emit("index:updated", status.clone());
    Ok(status)
}

#[tauri::command]
async fn check_live_updates(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let store = state.store.clone();
    let app_clone = app.clone();
    let updated = tauri::async_runtime::spawn_blocking(move || store.check_live_wal_changes())
        .await
        .map_err(|e| e.to_string())??;
    if updated {
        let status = state.store.status();
        let _ = app_clone.emit("index:updated", status);
    }
    Ok(updated)
}

#[tauri::command]
async fn search_files_cmd(
    state: State<'_, AppState>,
    query: SearchQuery,
) -> Result<SearchFilesResponse, String> {
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mem = store.memory.read().map_err(|_| "内存索引锁异常".to_string())?;
        Ok(search_files(&mem, &query))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_file_preview(
    state: State<'_, AppState>,
    path: String,
    query: SearchQuery,
) -> Result<FilePreviewResponse, String> {
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let entry = store
            .find_entry_by_path(&path)
            .ok_or_else(|| format!("索引中未找到文件: {path}"))?;
        build_file_preview(&entry, &query)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_new_window(app: AppHandle, initial_query: Option<String>) -> Result<String, String> {
    spawn_search_window(&app, initial_query)
}

#[tauri::command]
fn open_in_flux_graph(
    path: String,
    target_uuid: Option<String>,
    doc_id: Option<String>,
) -> Result<String, String> {
    let url = deep_link::build_prg_deep_link(&path, target_uuid.as_deref(), doc_id.as_deref());
    deep_link::open_deep_link(&url)?;
    Ok(url)
}

#[tauri::command]
fn build_flux_graph_link(
    path: String,
    target_uuid: Option<String>,
    doc_id: Option<String>,
) -> String {
    deep_link::build_prg_deep_link(&path, target_uuid.as_deref(), doc_id.as_deref())
}

#[tauri::command]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    deep_link::reveal_in_explorer(&path)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = resolve_data_dir();
    let store = Arc::new(IndexStore::new(data_dir).expect("Failed to initialize FG Search index store"));
    let watcher = Arc::new(WatcherManager::new());

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Everything 风格：再次启动程序时直接新建一个独立搜索窗口
            let _ = spawn_search_window(app, None);
        }))
        .manage(AppState {
            store: store.clone(),
            watcher: watcher.clone(),
        })
        .invoke_handler(tauri::generate_handler![
            get_index_status,
            get_roots,
            set_roots,
            trigger_reindex,
            check_live_updates,
            search_files_cmd,
            get_file_preview,
            open_new_window,
            open_in_flux_graph,
            build_flux_graph_link,
            reveal_in_explorer,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // 系统托盘
            let new_win_item = MenuItem::with_id(&handle, "new_window", "新建搜索窗口", true, None::<&str>)?;
            let show_all_item = MenuItem::with_id(&handle, "show_all", "显示所有窗口", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(&handle, "quit", "退出 FG Search", true, None::<&str>)?;
            let menu = Menu::with_items(&handle, &[&new_win_item, &show_all_item, &quit_item])?;

            if let Some(icon) = app.default_window_icon().cloned() {
                let _ = TrayIconBuilder::new()
                    .icon(icon)
                    .tooltip("FG Search — Flux Graph 专用搜索")
                    .menu(&menu)
                    .on_menu_event(|app, event| match event.id().as_ref() {
                        "new_window" => {
                            let _ = spawn_search_window(app, None);
                        }
                        "show_all" => {
                            for (_, w) in app.webview_windows() {
                                let _ = w.show();
                                let _ = w.unminimize();
                                let _ = w.set_focus();
                            }
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            if let Some((_, w)) = app.webview_windows().into_iter().next() {
                                let _ = w.show();
                                let _ = w.unminimize();
                                let _ = w.set_focus();
                            } else {
                                let _ = spawn_search_window(app, None);
                            }
                        }
                    })
                    .build(app);
            }

            // 后台启动增量扫描与实时文件监听，不阻塞首屏打开
            let bg_store = store.clone();
            let bg_watcher = watcher.clone();
            let bg_app = handle.clone();
            std::thread::spawn(move || {
                let _ = bg_app.emit("index:updated", bg_store.status());
                if let Ok(status) = bg_store.sync_roots(false) {
                    let _ = bg_app.emit("index:updated", status);
                }
                bg_watcher.restart(bg_app, bg_store);
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running FG Search");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BlockKind, FormatKind, SourceKind};
    use crate::prg_parser::parse_prg_file;
    use crate::search_engine::{build_file_preview, search_files};
    use rmpv::Value as MsgVal;
    use rusqlite::Connection;
    use std::io::Write;
    use std::path::Path;
    use std::time::Instant;
    use zip::write::SimpleFileOptions;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("fg-search-test-{}-{}", std::process::id(), name))
    }

    #[test]
    fn test_parse_v3_and_exclude_pen_strokes() {
        let p = temp_path("sample_v3.prg");
        let _ = std::fs::remove_file(&p);
        {
            let conn = Connection::open(&p).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE entities (
                    uuid TEXT PRIMARY KEY, kind TEXT NOT NULL, parent_section_uuid TEXT,
                    text TEXT NOT NULL DEFAULT '', details_json TEXT NOT NULL DEFAULT '[]',
                    details_plain TEXT NOT NULL DEFAULT '', x REAL NOT NULL DEFAULT 0,
                    y REAL NOT NULL DEFAULT 0, w REAL NOT NULL DEFAULT 100, h REAL NOT NULL DEFAULT 50,
                    props_json TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL, is_row INTEGER NOT NULL DEFAULT 1, sort_order INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE edges (
                    uuid TEXT PRIMARY KEY, kind TEXT NOT NULL, source_uuid TEXT NOT NULL,
                    target_uuid TEXT NOT NULL, text TEXT NOT NULL DEFAULT '',
                    props_json TEXT NOT NULL DEFAULT '{}', sort_order INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE table_columns (
                    id TEXT PRIMARY KEY, canonical_key TEXT NOT NULL, name TEXT NOT NULL,
                    type TEXT NOT NULL, position INTEGER NOT NULL, config_json TEXT NOT NULL DEFAULT '{}'
                );
                CREATE TABLE cell_values (
                    entity_uuid TEXT NOT NULL, col_id TEXT NOT NULL, canonical_key TEXT NOT NULL,
                    val_type TEXT NOT NULL, val_text TEXT, val_num REAL, val_date TEXT, val_json TEXT
                );
                CREATE TABLE cell_multi_options (
                    entity_uuid TEXT NOT NULL, col_id TEXT NOT NULL, option_id TEXT NOT NULL, option_name TEXT NOT NULL
                );
                CREATE TABLE attachments (
                    id TEXT PRIMARY KEY, mime TEXT NOT NULL, size_bytes INTEGER NOT NULL, data_blob BLOB NOT NULL
                );
                INSERT INTO metadata VALUES ('docId', 'doc-abc-123'), ('format_version', '3.0.0');
                INSERT INTO entities VALUES ('sec-1', 'section', NULL, '高等数学', '[]', '', 0, 0, 300, 200, '{}', 100, 200, 1, 0);
                INSERT INTO entities VALUES ('txt-1', 'text', 'sec-1', '导数与微分 🚀', '[]', '数学可视化非常有用', 10, 20, 100, 50, '{}', 100, 200, 1, 1);
                INSERT INTO entities VALUES ('pen-1', 'pen_stroke', NULL, 'PEN_NOISE_12345', '[]', '', 0, 0, 10, 10, '{}', 100, 200, 1, 2);
                INSERT INTO edges VALUES ('edge-1', 'line', 'txt-1', 'sec-1', '核心关联词', '{}', 0);
                INSERT INTO table_columns VALUES ('col-1', 'ws:notes', '备注', 'text', 0, '{}');
                INSERT INTO cell_values VALUES ('txt-1', 'col-1', 'ws:notes', 'text', '重点复习数学题', NULL, NULL, NULL);
                ",
            )
            .unwrap();
        }

        let parsed = parse_prg_file(&p).unwrap();
        assert_eq!(parsed.meta.format_kind, FormatKind::V3);
        assert_eq!(parsed.meta.source_kind, SourceKind::Active);
        assert_eq!(parsed.meta.doc_id.as_deref(), Some("doc-abc-123"));
        assert_eq!(parsed.meta.pen_stroke_count, 1);
        assert_eq!(parsed.meta.entity_count, 2);

        let all_text: String = parsed.blocks.iter().map(|b| b.content.as_str()).collect::<Vec<_>>().join(" | ");
        assert!(all_text.contains("高等数学"));
        assert!(all_text.contains("导数与微分"));
        assert!(all_text.contains("数学可视化"));
        assert!(all_text.contains("核心关联词"));
        assert!(all_text.contains("重点复习数学题"));
        assert!(!all_text.contains("PEN_NOISE_12345"));

        // 测试搜索引擎 + UTF-16 偏移（含 emoji 🚀 代理对）
        let entry = index_store::IndexStore::new(temp_path("idx-dir"))
            .unwrap()
            .tap_parse(parsed);
        let q = SearchQuery {
            query: "数学".to_string(),
            ..Default::default()
        };
        let res = search_files(&[entry.clone()], &q);
        assert_eq!(res.total_files, 1);
        assert!(res.hits[0].match_count >= 3);

        let preview = build_file_preview(&entry, &q).unwrap();
        for occ in &preview.occurrences {
            let block = &preview.blocks[occ.block_index];
            let utf16: Vec<u16> = block.content.encode_utf16().collect();
            let sliced = String::from_utf16(&utf16[occ.start_char..occ.end_char]).unwrap();
            assert_eq!(sliced, "数学");
        }

        // 测试 1 字中文、AND/OR/NOT、title:、正则
        let q1 = SearchQuery { query: "数".to_string(), ..Default::default() };
        assert_eq!(search_files(&[entry.clone()], &q1).total_files, 1);
        let q_not = SearchQuery { query: "数学 -核心关联词".to_string(), ..Default::default() };
        assert_eq!(search_files(&[entry.clone()], &q_not).total_files, 0);
        let q_or = SearchQuery { query: "不存在的词 | 可视化".to_string(), ..Default::default() };
        assert_eq!(search_files(&[entry.clone()], &q_or).total_files, 1);
        let q_re = SearchQuery { query: "数学[可视化]+".to_string(), use_regex: true, ..Default::default() };
        assert_eq!(search_files(&[entry.clone()], &q_re).total_files, 1);

        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir_all(temp_path("idx-dir"));
    }

    #[test]
    fn test_parse_v2_zip_msgpack() {
        let p = temp_path("sample_v2.prg");
        let _ = std::fs::remove_file(&p);
        {
            let file = std::fs::File::create(&p).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            let meta = MsgVal::Map(vec![
                (MsgVal::from("docId"), MsgVal::from("v2-doc-999")),
                (MsgVal::from("version"), MsgVal::from("2.8.0")),
            ]);
            let mut meta_buf = Vec::new();
            rmpv::encode::write_value(&mut meta_buf, &meta).unwrap();
            zip.start_file("metadata.msgpack", opts).unwrap();
            zip.write_all(&meta_buf).unwrap();

            let stage = MsgVal::Array(vec![
                MsgVal::Map(vec![
                    (MsgVal::from("_"), MsgVal::from("PenStroke")),
                    (MsgVal::from("text"), MsgVal::from("SHOULD_SKIP")),
                ]),
                MsgVal::Map(vec![
                    (MsgVal::from("_"), MsgVal::from("Section")),
                    (MsgVal::from("uuid"), MsgVal::from("s1")),
                    (MsgVal::from("text"), MsgVal::from("物理专题")),
                    (
                        MsgVal::from("children"),
                        MsgVal::Array(vec![MsgVal::Map(vec![
                            (MsgVal::from("_"), MsgVal::from("TextNode")),
                            (MsgVal::from("uuid"), MsgVal::from("n1")),
                            (MsgVal::from("text"), MsgVal::from("电磁感应定律")),
                            (
                                MsgVal::from("details"),
                                MsgVal::Array(vec![MsgVal::Map(vec![
                                    (MsgVal::from("type"), MsgVal::from("p")),
                                    (
                                        MsgVal::from("children"),
                                        MsgVal::Array(vec![MsgVal::Map(vec![(
                                            MsgVal::from("text"),
                                            MsgVal::from("法拉第公式细节"),
                                        )])]),
                                    ),
                                ])]),
                            ),
                        ])]),
                    ),
                ]),
            ]);
            let mut stage_buf = Vec::new();
            rmpv::encode::write_value(&mut stage_buf, &stage).unwrap();
            zip.start_file("stage.msgpack", opts).unwrap();
            zip.write_all(&stage_buf).unwrap();
            zip.finish().unwrap();
        }

        let parsed = parse_prg_file(&p).unwrap();
        assert_eq!(parsed.meta.format_kind, FormatKind::V2);
        assert_eq!(parsed.meta.doc_id.as_deref(), Some("v2-doc-999"));
        assert_eq!(parsed.meta.pen_stroke_count, 1);
        assert!(parsed.blocks.iter().any(|b| b.kind == BlockKind::Section && b.content == "物理专题"));
        assert!(parsed.blocks.iter().any(|b| b.content == "电磁感应定律" && b.section_path == "物理专题"));
        assert!(parsed.blocks.iter().any(|b| b.kind == BlockKind::Details && b.content.contains("法拉第公式细节")));
        assert!(!parsed.blocks.iter().any(|b| b.content.contains("SHOULD_SKIP")));

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_real_corpus_smoke_readonly() {
        let root = Path::new(r"D:\Library Files D\flux graph");
        if !root.exists() {
            return;
        }
        let dir = temp_path("real-smoke-idx");
        let _ = std::fs::remove_dir_all(&dir);
        let store = IndexStore::new(dir.clone()).unwrap();
        store.set_roots(vec![root.to_string_lossy().to_string()]).unwrap();
        let t0 = Instant::now();
        let status = store.sync_roots(true).unwrap();
        let index_ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "[SMOKE] Indexed total={} (active={}, history={}, backup={}) in {:.1} ms",
            status.total_files, status.active_files, status.history_files, status.backup_files, index_ms
        );
        assert!(status.total_files > 0);

        let mem = store.memory.read().unwrap();
        let q = SearchQuery {
            query: "数学".to_string(),
            include_history: true,
            include_backup: true,
            ..Default::default()
        };
        let res = search_files(&mem, &q);
        println!(
            "[SMOKE] Search '数学' (all sources): {} files, {} hits in {:.2} ms",
            res.total_files, res.total_matches, res.elapsed_ms
        );
        assert!(res.total_files > 0);

        let link = deep_link::build_prg_deep_link(r"D:\a b\c&d.prg", Some("u-1"), Some("d-2"));
        assert_eq!(link, "prg://open?path=D:\\a%20b\\c%26d.prg&doc=d-2&target=u-1");

        drop(mem);
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_live_wal_change_detection_without_prg_mtime_change() {
        let dir = temp_path("live wal 中文");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let prg = dir.join("live_note.prg");
        let idx_dir = temp_path("live wal idx");
        let _ = std::fs::remove_dir_all(&idx_dir);

        // 保持写入连接打开（模拟 Flux Graph 正在编辑画布并持续提交至 WAL/SHM）
        let writer = Connection::open(&prg).unwrap();
        writer
            .execute_batch(
                "
                PRAGMA journal_mode = WAL;
                PRAGMA synchronous = NORMAL;
                CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE entities (
                    uuid TEXT PRIMARY KEY, kind TEXT NOT NULL, parent_section_uuid TEXT,
                    text TEXT NOT NULL DEFAULT '', details_json TEXT NOT NULL DEFAULT '[]',
                    details_plain TEXT NOT NULL DEFAULT '', x REAL NOT NULL DEFAULT 0,
                    y REAL NOT NULL DEFAULT 0, w REAL NOT NULL DEFAULT 100, h REAL NOT NULL DEFAULT 50,
                    props_json TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL, is_row INTEGER NOT NULL DEFAULT 1, sort_order INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE edges (
                    uuid TEXT PRIMARY KEY, kind TEXT NOT NULL, source_uuid TEXT NOT NULL,
                    target_uuid TEXT NOT NULL, text TEXT NOT NULL DEFAULT '',
                    props_json TEXT NOT NULL DEFAULT '{}', sort_order INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE table_columns (
                    id TEXT PRIMARY KEY, canonical_key TEXT NOT NULL, name TEXT NOT NULL,
                    type TEXT NOT NULL, position INTEGER NOT NULL, config_json TEXT NOT NULL DEFAULT '{}'
                );
                CREATE TABLE cell_values (
                    entity_uuid TEXT NOT NULL, col_id TEXT NOT NULL, canonical_key TEXT NOT NULL,
                    val_type TEXT NOT NULL, val_text TEXT, val_num REAL, val_date TEXT, val_json TEXT
                );
                CREATE TABLE cell_multi_options (
                    entity_uuid TEXT NOT NULL, col_id TEXT NOT NULL, option_id TEXT NOT NULL, option_name TEXT NOT NULL
                );
                INSERT INTO metadata VALUES ('docId', 'live-doc-1'), ('format_version', '3.0.0');
                INSERT INTO entities VALUES ('n1', 'text', NULL, '初始内容甲', '[]', '', 0, 0, 100, 50, '{}', 1000, 1000, 1, 0);
                ",
            )
            .unwrap();

        let store = IndexStore::new(idx_dir.clone()).unwrap();
        store.set_roots(vec![dir.to_string_lossy().to_string()]).unwrap();
        store.sync_roots(true).unwrap();

        {
            let mem = store.memory.read().unwrap();
            assert_eq!(search_files(&mem, &SearchQuery { query: "实时更新乙".into(), ..Default::default() }).total_files, 0);
            assert_eq!(search_files(&mem, &SearchQuery { query: "初始内容甲".into(), ..Default::default() }).total_files, 1);
        }

        // 在不 checkpoint 主 .prg 文件的情况下直接写入新提交（仅变更 -wal/-shm）
        writer
            .execute(
                "INSERT INTO entities VALUES ('n2', 'text', NULL, '实时更新乙', '[]', '画布新增详情丙', 0, 100, 100, 50, '{}', 2000, 9999999999999, 1, 1)",
                [],
            )
            .unwrap();

        // 验证 check_live_wal_changes 立即发现 WAL/SHM 指纹变化并同步
        let updated = store.check_live_wal_changes().unwrap();
        assert!(updated, "应当检测到活跃 WAL 提交变化");

        {
            let mem = store.memory.read().unwrap();
            let q = SearchQuery { query: "实时更新乙".into(), ..Default::default() };
            let hits = search_files(&mem, &q);
            assert_eq!(hits.total_files, 1);
            assert_eq!(hits.hits[0].file.mtime_ms, 9999999999999);
            let entry = store.find_entry_by_path(&prg.to_string_lossy()).unwrap();
            let preview = build_file_preview(&entry, &q).unwrap();
            assert!(preview.blocks.iter().any(|b| b.content.contains("画布新增详情丙")));
        }

        // 再次调用应返回 false（无新提交）
        assert!(!store.check_live_wal_changes().unwrap());

        drop(writer);
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&idx_dir);
    }

    #[test]
    fn test_closed_v3_parse_does_not_create_sidecars() {
        let dir = temp_path("closed immutable 中文");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let prg = dir.join("history snapshot.prg");

        {
            let conn = Connection::open(&prg).unwrap();
            conn.execute_batch(
                "
                PRAGMA journal_mode = WAL;
                CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE entities (
                    uuid TEXT PRIMARY KEY, kind TEXT NOT NULL, parent_section_uuid TEXT,
                    text TEXT NOT NULL DEFAULT '', details_json TEXT NOT NULL DEFAULT '[]',
                    details_plain TEXT NOT NULL DEFAULT '', x REAL NOT NULL DEFAULT 0,
                    y REAL NOT NULL DEFAULT 0, w REAL NOT NULL DEFAULT 100, h REAL NOT NULL DEFAULT 50,
                    props_json TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL, is_row INTEGER NOT NULL DEFAULT 1, sort_order INTEGER NOT NULL DEFAULT 0
                );
                INSERT INTO metadata VALUES ('docId', 'hist-1'), ('format_version', '3.0.0');
                INSERT INTO entities VALUES ('h1', 'text', NULL, '历史快照节点', '[]', '', 0, 0, 100, 50, '{}', 1000, 2000, 1, 0);
                ",
            )
            .unwrap();
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }

        let wal = dir.join("history snapshot.prg-wal");
        let shm = dir.join("history snapshot.prg-shm");
        let _ = std::fs::remove_file(&wal);
        let _ = std::fs::remove_file(&shm);
        assert!(!wal.exists() && !shm.exists());

        let parsed = parse_prg_file(&prg).unwrap();
        assert!(parsed.blocks.iter().any(|b| b.content == "历史快照节点"));
        assert!(!wal.exists(), "只读打开已关闭文件不应创建 -wal");
        assert!(!shm.exists(), "只读打开已关闭文件不应创建 -shm");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
trait TestStoreExt {
    fn tap_parse(self, parsed: models::ParsedPrgFile) -> search_engine::IndexedFileEntry;
}

#[cfg(test)]
impl TestStoreExt for index_store::IndexStore {
    fn tap_parse(self, parsed: models::ParsedPrgFile) -> search_engine::IndexedFileEntry {
        let path = parsed.meta.path.clone();
        self.sync_paths(&[std::path::PathBuf::from(&path)]).unwrap();
        self.find_entry_by_path(&path).unwrap()
    }
}
