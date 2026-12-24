import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "./api";
import { BottomTabs } from "./components/BottomTabs";
import { FileTable } from "./components/FileTable";
import { PreviewPane } from "./components/PreviewPane";
import { SearchToolbar } from "./components/SearchToolbar";
import { SettingsDialog } from "./components/SettingsDialog";
import { TabBar } from "./components/TabBar";
import {
  createDefaultTab,
  EMPTY_COLUMN_FILTERS,
  type ColumnFilterState,
  type FilePreviewResponse,
  type FileSearchHit,
  type IndexStatus,
  type SearchQuery,
  type SearchTabState,
} from "./types";
import { applyColumnFilters } from "./utils";

let tabCounter = 2;

export default function App() {
  const initialQuery = useMemo(() => {
    const params = new URLSearchParams(window.location.search);
    return params.get("q") ?? "";
  }, []);

  const [tabs, setTabs] = useState<SearchTabState[]>(() => [
    createDefaultTab("tab-1", initialQuery),
  ]);
  const [activeTabId, setActiveTabId] = useState("tab-1");
  const [indexStatus, setIndexStatus] = useState<IndexStatus | null>(null);
  const [roots, setRoots] = useState<string[]>([]);
  const [showSettings, setShowSettings] = useState(false);

  const [hits, setHits] = useState<FileSearchHit[]>([]);
  const [elapsedMs, setElapsedMs] = useState(0);
  const [regexError, setRegexError] = useState<string | null>(null);

  const [preview, setPreview] = useState<FilePreviewResponse | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [jumpSeq, setJumpSeq] = useState(0);

  const [leftRatio, setLeftRatio] = useState(0.5);
  const [previewRatio, setPreviewRatio] = useState(0.62);
  const [toast, setToast] = useState<string | null>(null);

  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const mainContainerRef = useRef<HTMLDivElement | null>(null);
  const rightPaneRef = useRef<HTMLDivElement | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const lastQueryKeyRef = useRef<string>("");
  const previewPathRef = useRef<string | null>(null);

  const activeTab = useMemo(
    () => tabs.find((t) => t.id === activeTabId) ?? tabs[0],
    [tabs, activeTabId],
  );

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 2200);
  }, []);

  const updateActiveTab = useCallback(
    (updater: (tab: SearchTabState) => SearchTabState) => {
      setTabs((prev) =>
        prev.map((t) => (t.id === activeTabId ? updater(t) : t)),
      );
    },
    [activeTabId],
  );

  const refreshStatusAndRoots = useCallback(async () => {
    try {
      const [status, r] = await Promise.all([
        api.getIndexStatus(),
        api.getRoots(),
      ]);
      setIndexStatus(status);
      setRoots(r);
    } catch (err) {
      console.error("Failed to fetch index status:", err);
    }
  }, []);

  const [indexVersion, setIndexVersion] = useState(0);

  // 初始化 + 监听后端实时索引更新 + 窗口切回前台即时检测 WAL 变更
  useEffect(() => {
    void refreshStatusAndRoots();
    const unlistenPromise = listen<IndexStatus>("index:updated", (event) => {
      setIndexStatus(event.payload);
      setRoots(event.payload.indexedRoots);
      setIndexVersion((v) => v + 1);
    });
    const onFocus = () => {
      void api.checkLiveUpdates();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      window.removeEventListener("focus", onFocus);
      void unlistenPromise.then((fn) => fn());
    };
  }, [refreshStatusAndRoots]);

  // 实时搜索（输入防抖 60ms；索引热更新时 0ms 立即刷新）
  useEffect(() => {
    let cancelled = false;
    const queryKey = JSON.stringify(activeTab.query);
    const isQueryChange = lastQueryKeyRef.current !== queryKey;
    lastQueryKeyRef.current = queryKey;

    const runSearch = () => {
      void api
        .searchFiles(activeTab.query)
        .then((res) => {
          if (cancelled) return;
          setHits(res.hits);
          setElapsedMs(res.elapsedMs);
          setRegexError(res.regexError);
          setTabs((prev) =>
            prev.map((t) => {
              if (t.id !== activeTab.id) return t;
              const stillExists =
                t.selectedPath &&
                res.hits.some((h) => h.path === t.selectedPath);
              return {
                ...t,
                totalFiles: res.totalFiles,
                totalMatches: res.totalMatches,
                selectedPath: stillExists
                  ? t.selectedPath
                  : (res.hits[0]?.path ?? null),
                activeOccIndex: stillExists ? t.activeOccIndex : 0,
              };
            }),
          );
        })
        .catch((err) => {
          console.error("searchFiles error:", err);
        });
    };

    if (!isQueryChange) {
      runSearch();
      return () => {
        cancelled = true;
      };
    }
    const timer = window.setTimeout(runSearch, 60);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [activeTab.id, activeTab.query, indexVersion]);

  const filteredHits = useMemo(
    () => applyColumnFilters(hits, activeTab.columnFilters),
    [hits, activeTab.columnFilters],
  );

  // 如果内联筛选导致当前选中文件被过滤，自动选第一行
  useEffect(() => {
    if (
      activeTab.selectedPath &&
      !filteredHits.some((h) => h.path === activeTab.selectedPath)
    ) {
      updateActiveTab((t) => ({
        ...t,
        selectedPath: filteredHits[0]?.path ?? null,
        activeOccIndex: 0,
      }));
    }
  }, [filteredHits, activeTab.selectedPath, updateActiveTab]);

  // 加载右侧预览
  useEffect(() => {
    const path = activeTab.selectedPath;
    if (!path) {
      previewPathRef.current = null;
      setPreview(null);
      return;
    }
    let cancelled = false;
    if (previewPathRef.current !== path) {
      setPreviewLoading(true);
    }
    void api
      .getFilePreview(path, activeTab.query)
      .then((res) => {
        if (cancelled) return;
        previewPathRef.current = res.file.path;
        setPreview(res);
        setPreviewLoading(false);
        updateActiveTab((t) => ({
          ...t,
          activeOccIndex:
            res.occurrences.length === 0
              ? 0
              : Math.min(t.activeOccIndex, res.occurrences.length - 1),
        }));
      })
      .catch(() => {
        if (cancelled) return;
        setPreview(null);
        setPreviewLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activeTab.selectedPath, activeTab.query, indexVersion, updateActiveTab]);

  // 更新窗口标题体现当前搜索词
  useEffect(() => {
    const q = activeTab.query.query.trim();
    document.title = q ? `${q} — FG Search` : "FG Search";
  }, [activeTab.query.query]);

  const handleAddTab = useCallback(() => {
    const id = `tab-${tabCounter++}`;
    setTabs((prev) => [...prev, createDefaultTab(id, "")]);
    setActiveTabId(id);
    window.setTimeout(() => searchInputRef.current?.focus(), 0);
  }, []);

  const handleCloseTab = useCallback(
    (id: string) => {
      setTabs((prev) => {
        if (prev.length <= 1) return prev;
        const idx = prev.findIndex((t) => t.id === id);
        const next = prev.filter((t) => t.id !== id);
        if (activeTabId === id) {
          setActiveTabId(next[Math.max(0, idx - 1)].id);
        }
        return next;
      });
    },
    [activeTabId],
  );

  const handleNewWindow = useCallback(() => {
    void api.openNewWindow(activeTab.query.query || undefined);
  }, [activeTab.query.query]);

  const handleJumpOcc = useCallback(
    (occIndex: number) => {
      updateActiveTab((t) => ({ ...t, activeOccIndex: occIndex }));
      setJumpSeq((s) => s + 1);
    },
    [updateActiveTab],
  );

  // 全局快捷键
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
      } else if (e.ctrlKey && e.key.toLowerCase() === "t") {
        e.preventDefault();
        handleAddTab();
      } else if (e.ctrlKey && e.key.toLowerCase() === "w") {
        e.preventDefault();
        handleCloseTab(activeTabId);
      } else if (e.ctrlKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        handleNewWindow();
      } else if (e.key === "F3" && preview && preview.occurrences.length > 0) {
        e.preventDefault();
        const total = preview.occurrences.length;
        const next = e.shiftKey
          ? (activeTab.activeOccIndex - 1 + total) % total
          : (activeTab.activeOccIndex + 1) % total;
        handleJumpOcc(next);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    activeTabId,
    activeTab.activeOccIndex,
    handleAddTab,
    handleCloseTab,
    handleJumpOcc,
    handleNewWindow,
    preview,
  ]);

  // 拖拽分隔条：左右
  const startColDrag = (e: React.MouseEvent) => {
    e.preventDefault();
    const onMove = (ev: MouseEvent) => {
      const rect = mainContainerRef.current?.getBoundingClientRect();
      if (!rect) return;
      const ratio = (ev.clientX - rect.left) / rect.width;
      setLeftRatio(Math.max(0.28, Math.min(0.75, ratio)));
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  // 拖拽分隔条：右上/右下
  const startRowDrag = (e: React.MouseEvent) => {
    e.preventDefault();
    const onMove = (ev: MouseEvent) => {
      const rect = rightPaneRef.current?.getBoundingClientRect();
      if (!rect) return;
      const ratio = (ev.clientY - rect.top) / rect.height;
      setPreviewRatio(Math.max(0.25, Math.min(0.82, ratio)));
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const handleOpenInFluxGraph = useCallback(
    async (path: string, targetUuid?: string | null, docId?: string | null) => {
      try {
        await api.openInFluxGraph(path, targetUuid, docId);
        showToast(targetUuid ? "已在 Flux Graph 中定位节点" : "正在 Flux Graph 中打开…");
      } catch (err) {
        showToast(`打开失败：${String(err)}`);
      }
    },
    [showToast],
  );

  const handleCopyText = useCallback(
    async (text: string, label: string) => {
      try {
        await navigator.clipboard.writeText(text);
        showToast(label);
      } catch {
        showToast("复制失败");
      }
    },
    [showToast],
  );

  const handleCopyDeepLink = useCallback(
    async (path: string, targetUuid: string | null, docId: string | null) => {
      try {
        const url = await api.buildFluxGraphLink(path, targetUuid, docId);
        await navigator.clipboard.writeText(url);
        showToast("已复制 prg:// 深链接");
      } catch {
        showToast("复制深链接失败");
      }
    },
    [showToast],
  );

  const handleSaveRoots = async (nextRoots: string[]) => {
    const status = await api.setRoots(nextRoots);
    setIndexStatus(status);
    setRoots(status.indexedRoots);
    setIndexVersion((v) => v + 1);
    showToast("索引目录已更新并同步");
  };

  const handleRefreshIndex = async () => {
    try {
      const status = await api.triggerReindex(false);
      setIndexStatus(status);
      setIndexVersion((v) => v + 1);
      showToast("增量索引已刷新");
    } catch (err) {
      showToast(`刷新失败：${String(err)}`);
    }
  };

  const handleFullReindex = async () => {
    try {
      const status = await api.triggerReindex(true);
      setIndexStatus(status);
      setIndexVersion((v) => v + 1);
      showToast("全量索引重建完成");
    } catch (err) {
      showToast(`重建失败：${String(err)}`);
    }
  };

  const handleQueryPatch = useCallback(
    (patch: Partial<SearchQuery>) => {
      updateActiveTab((t) => ({ ...t, query: { ...t.query, ...patch } }));
    },
    [updateActiveTab],
  );

  const handleFilterPatch = useCallback(
    (patch: Partial<ColumnFilterState>) => {
      updateActiveTab((t) => ({
        ...t,
        columnFilters: { ...t.columnFilters, ...patch },
      }));
    },
    [updateActiveTab],
  );

  return (
    <div className="flex h-full w-full flex-col overflow-hidden bg-slate-100">
      <TabBar
        tabs={tabs}
        activeTabId={activeTab.id}
        indexStatus={indexStatus}
        onSelectTab={setActiveTabId}
        onAddTab={handleAddTab}
        onCloseTab={handleCloseTab}
        onNewWindow={handleNewWindow}
        onOpenSettings={() => setShowSettings(true)}
        onRefreshIndex={() => void handleRefreshIndex()}
      />

      <SearchToolbar
        query={activeTab.query}
        roots={roots}
        regexError={regexError}
        searchInputRef={searchInputRef}
        onChange={handleQueryPatch}
      />

      {/* 主体左右分栏 */}
      <div ref={mainContainerRef} className="flex min-h-0 flex-1 overflow-hidden">
        {/* 左侧：文件列表表格 */}
        <div
          style={{ width: `${leftRatio * 100}%` }}
          className="h-full min-h-0 min-w-64 shrink-0 overflow-hidden"
        >
          <FileTable
            hits={filteredHits}
            selectedPath={activeTab.selectedPath}
            columnFilters={activeTab.columnFilters}
            hasQuery={activeTab.query.query.trim().length > 0}
            onFilterChange={handleFilterPatch}
            onClearFilters={() =>
              updateActiveTab((t) => ({
                ...t,
                columnFilters: { ...EMPTY_COLUMN_FILTERS },
              }))
            }
            onSelectFile={(path) =>
              updateActiveTab((t) => ({
                ...t,
                selectedPath: path,
                activeOccIndex: 0,
              }))
            }
            onOpenInFluxGraph={(hit) =>
              void handleOpenInFluxGraph(hit.path, null, hit.docId)
            }
            onRevealInExplorer={(path) => void api.revealInExplorer(path)}
            onCopyText={(text, label) => void handleCopyText(text, label)}
            onCopyDeepLink={(hit) =>
              void handleCopyDeepLink(hit.path, null, hit.docId)
            }
          />
        </div>

        {/* 左右分隔条 */}
        <div
          onMouseDown={startColDrag}
          className="splitter-col h-full w-1 shrink-0 bg-slate-300"
        />

        {/* 右侧：上下分栏（预览 + 命中条目/文件信息/统计） */}
        <div
          ref={rightPaneRef}
          className="flex min-h-0 min-w-72 flex-1 flex-col overflow-hidden"
        >
          <div
            style={{ height: `${previewRatio * 100}%` }}
            className="min-h-0 shrink-0 overflow-hidden"
          >
            <PreviewPane
              preview={preview}
              loading={previewLoading}
              activeOccIndex={activeTab.activeOccIndex}
              jumpSeq={jumpSeq}
              onJumpOcc={handleJumpOcc}
              onOpenFileInFluxGraph={(path, docId) =>
                void handleOpenInFluxGraph(path, null, docId)
              }
              onOpenNodeInFluxGraph={(path, uuid, docId) =>
                void handleOpenInFluxGraph(path, uuid, docId)
              }
            />
          </div>

          {/* 上下分隔条 */}
          <div
            onMouseDown={startRowDrag}
            className="splitter-row h-1 w-full shrink-0 bg-slate-300"
          />

          <div className="min-h-0 flex-1 overflow-hidden">
            <BottomTabs
              preview={preview}
              activeTab={activeTab.bottomTab}
              activeOccIndex={activeTab.activeOccIndex}
              queryText={activeTab.query.query}
              onTabChange={(bottomTab) =>
                updateActiveTab((t) => ({ ...t, bottomTab }))
              }
              onJumpOcc={handleJumpOcc}
              onOpenNodeInFluxGraph={(path, uuid, docId) =>
                void handleOpenInFluxGraph(path, uuid, docId)
              }
              onCopyText={(text, label) => void handleCopyText(text, label)}
              onCopyDeepLink={(path, uuid, docId) =>
                void handleCopyDeepLink(path, uuid, docId)
              }
            />
          </div>
        </div>
      </div>

      {/* 底部状态栏 */}
      <div className="flex h-6 shrink-0 items-center justify-between gap-3 border-t border-slate-300 bg-slate-200/70 px-2.5 text-[11px] text-slate-600">
        <div className="flex min-w-0 items-center gap-2">
          <span className="tabular-nums shrink-0">
            文件数 {filteredHits.length}
            {activeTab.query.query.trim() ? ` · 共 ${activeTab.totalMatches} 处匹配` : ""}
          </span>
          <span className="text-slate-300">|</span>
          <span className="truncate font-mono text-[10.5px] text-slate-700" title={activeTab.selectedPath ?? ""}>
            {activeTab.selectedPath ?? "未选择文件"}
          </span>
        </div>
        <div className="tabular-nums flex shrink-0 items-center gap-2 text-slate-500">
          <span>耗时 {elapsedMs.toFixed(1)} ms</span>
          <span className="text-slate-300">|</span>
          <span>
            实时同步中
            {indexStatus?.lastIndexedMs
              ? ` · ${new Date(indexStatus.lastIndexedMs).toLocaleTimeString("zh-CN", { hour12: false })}`
              : ""}
          </span>
        </div>
      </div>

      {showSettings && (
        <SettingsDialog
          roots={roots}
          indexStatus={indexStatus}
          onClose={() => setShowSettings(false)}
          onSaveRoots={handleSaveRoots}
          onFullReindex={handleFullReindex}
        />
      )}

      {toast && (
        <div className="pointer-events-none fixed bottom-9 left-1/2 z-50 -translate-x-1/2 rounded-md bg-slate-900/90 px-3 py-1.5 text-xs text-white shadow-lg">
          {toast}
        </div>
      )}
    </div>
  );
}
