use crate::index_store::IndexStore;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

fn normalize_prg_event_path(path: &Path) -> Option<PathBuf> {
    let s = path.to_string_lossy();
    let lower = s.to_lowercase();
    if lower.ends_with(".prg") {
        return Some(path.to_path_buf());
    }
    if lower.ends_with(".prg-wal") || lower.ends_with(".prg-shm") {
        let stripped = &s[..s.len() - 4];
        return Some(PathBuf::from(stripped));
    }
    None
}

pub struct WatcherManager {
    active: Mutex<Option<RecommendedWatcher>>,
    stop_flag: Mutex<Option<Arc<AtomicBool>>>,
}

impl WatcherManager {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
            stop_flag: Mutex::new(None),
        }
    }

    pub fn restart(&self, app: AppHandle, store: Arc<IndexStore>) {
        // 停止上一轮监听与轮询线程，避免重复线程累积
        if let Ok(mut guard) = self.stop_flag.lock() {
            if let Some(prev) = guard.take() {
                prev.store(true, Ordering::SeqCst);
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.stop_flag.lock() {
            *guard = Some(stop.clone());
        }

        let roots = store.get_roots();
        let (tx, rx) = mpsc::channel::<PathBuf>();

        let watcher_res = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                for p in event.paths {
                    if let Some(prg_path) = normalize_prg_event_path(&p) {
                        let _ = tx.send(prg_path);
                    }
                }
            }
        });

        let mut watcher = match watcher_res {
            Ok(w) => w,
            Err(_) => return,
        };

        for root in &roots {
            let p = Path::new(root);
            if p.exists() {
                let _ = watcher.watch(p, RecursiveMode::Recursive);
            }
        }

        if let Ok(mut guard) = self.active.lock() {
            *guard = Some(watcher);
        }

        thread::spawn(move || {
            let debounce = Duration::from_millis(150);
            let poll_interval = Duration::from_millis(500);
            let mut pending: HashSet<PathBuf> = HashSet::new();
            let mut deadline: Option<Instant> = None;
            let mut next_poll = Instant::now() + poll_interval;

            loop {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let now = Instant::now();
                let wait = match deadline {
                    Some(d) => d.saturating_duration_since(now),
                    None => next_poll.saturating_duration_since(now),
                };

                match rx.recv_timeout(wait) {
                    Ok(p) => {
                        pending.insert(p);
                        deadline = Some(Instant::now() + debounce);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if stop.load(Ordering::SeqCst) {
                            break;
                        }
                        if !pending.is_empty() {
                            let batch: Vec<PathBuf> = pending.drain().collect();
                            deadline = None;
                            if let Ok(true) = store.sync_paths(&batch) {
                                let status = store.status();
                                let _ = app.emit("index:updated", status);
                            }
                            next_poll = Instant::now() + poll_interval;
                        } else if Instant::now() >= next_poll {
                            next_poll = Instant::now() + poll_interval;
                            if let Ok(true) = store.check_live_wal_changes() {
                                let status = store.status();
                                let _ = app.emit("index:updated", status);
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
    }
}
