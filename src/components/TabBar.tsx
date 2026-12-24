import { FolderCog, Plus, RefreshCw, Search, SquarePlus, X } from "lucide-react";
import type { IndexStatus, SearchTabState } from "../types";

interface TabBarProps {
  tabs: SearchTabState[];
  activeTabId: string;
  indexStatus: IndexStatus | null;
  onSelectTab: (id: string) => void;
  onAddTab: () => void;
  onCloseTab: (id: string) => void;
  onNewWindow: () => void;
  onOpenSettings: () => void;
  onRefreshIndex: () => void;
}

export function TabBar({
  tabs,
  activeTabId,
  indexStatus,
  onSelectTab,
  onAddTab,
  onCloseTab,
  onNewWindow,
  onOpenSettings,
  onRefreshIndex,
}: TabBarProps) {
  return (
    <div className="flex h-9 shrink-0 items-center justify-between border-b border-slate-300 bg-slate-200/80 px-1.5 select-none">
      {/* 搜索标签页 */}
      <div className="flex min-w-0 flex-1 items-end gap-1 overflow-x-auto pt-1">
        {tabs.map((tab) => {
          const isActive = tab.id === activeTabId;
          const q = tab.query.query.trim();
          const title = q ? q : "全部 .prg";
          return (
            <div
              key={tab.id}
              onClick={() => onSelectTab(tab.id)}
              onAuxClick={(e) => {
                if (e.button === 1 && tabs.length > 1) {
                  e.preventDefault();
                  onCloseTab(tab.id);
                }
              }}
              title={q ? `${q} (${tab.totalFiles} 个文件 / ${tab.totalMatches} 处匹配)` : `全部 .prg (${tab.totalFiles} 个文件)`}
              className={[
                "group flex h-7 max-w-52 min-w-28 cursor-pointer items-center gap-1.5 rounded-t-md border px-2 text-xs transition-colors",
                isActive
                  ? "border-b-white border-slate-300 bg-white font-medium text-slate-900 shadow-xs"
                  : "border-transparent bg-slate-300/50 text-slate-600 hover:bg-slate-100/80 hover:text-slate-900",
              ].join(" ")}
            >
              <Search
                className={`size-3 shrink-0 ${isActive ? "text-blue-600" : "text-slate-500"}`}
              />
              <span className="min-w-0 flex-1 truncate">{title}</span>
              <span className="tabular-nums shrink-0 rounded bg-slate-100 px-1 text-[10px] text-slate-500">
                {tab.totalFiles}
              </span>
              {tabs.length > 1 && (
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onCloseTab(tab.id);
                  }}
                  aria-label="关闭标签页"
                  className="rounded p-0.5 text-slate-400 hover:bg-red-100 hover:text-red-600"
                >
                  <X className="size-3" />
                </button>
              )}
            </div>
          );
        })}

        <button
          type="button"
          onClick={onAddTab}
          title="新建搜索标签页 (Ctrl+T)"
          className="mb-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded text-slate-600 hover:bg-white hover:text-blue-600"
        >
          <Plus className="size-3.5" />
        </button>
      </div>

      {/* 右侧窗口与索引操作 */}
      <div className="ml-2 flex shrink-0 items-center gap-1">
        {indexStatus && (
          <div
            onClick={onOpenSettings}
            title={`索引目录：${indexStatus.dataDir}\n正式：${indexStatus.activeFiles} · 历史：${indexStatus.historyFiles} · 备份：${indexStatus.backupFiles}`}
            className="mr-1 hidden cursor-pointer items-center gap-1.5 rounded border border-slate-300 bg-white/80 px-2 py-0.5 text-[11px] text-slate-600 hover:bg-white sm:flex"
          >
            <span
              className={`size-1.5 rounded-full ${
                indexStatus.indexing ? "animate-pulse bg-amber-500" : "bg-emerald-500"
              }`}
            />
            <span className="tabular-nums">
              {indexStatus.indexing
                ? "索引中…"
                : `${indexStatus.activeFiles} 正式 / ${indexStatus.totalFiles} 全部`}
            </span>
          </div>
        )}

        <button
          type="button"
          onClick={onRefreshIndex}
          disabled={indexStatus?.indexing}
          title="增量刷新索引"
          className="flex h-6 items-center gap-1 rounded border border-transparent px-1.5 text-xs text-slate-700 hover:border-slate-300 hover:bg-white disabled:opacity-50"
        >
          <RefreshCw className={`size-3.5 ${indexStatus?.indexing ? "animate-spin" : ""}`} />
        </button>

        <button
          type="button"
          onClick={onOpenSettings}
          title="索引目录与设置"
          className="flex h-6 items-center gap-1 rounded border border-transparent px-1.5 text-xs text-slate-700 hover:border-slate-300 hover:bg-white"
        >
          <FolderCog className="size-3.5" />
          <span className="hidden md:inline">目录</span>
        </button>

        <button
          type="button"
          onClick={onNewWindow}
          title="新建独立搜索窗口 (Ctrl+N)"
          className="flex h-6 items-center gap-1 rounded border border-blue-200 bg-blue-50 px-2 text-xs font-medium text-blue-700 hover:bg-blue-100"
        >
          <SquarePlus className="size-3.5" />
          <span>新窗口</span>
        </button>
      </div>
    </div>
  );
}
