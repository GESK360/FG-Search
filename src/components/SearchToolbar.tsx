import { useState, type RefObject } from "react";
import {
  Archive,
  CaseSensitive,
  HelpCircle,
  History,
  Regex,
  Search,
  Table2,
  X,
} from "lucide-react";
import type { SearchQuery } from "../types";

interface SearchToolbarProps {
  query: SearchQuery;
  roots: string[];
  regexError: string | null;
  searchInputRef: RefObject<HTMLInputElement | null>;
  onChange: (patch: Partial<SearchQuery>) => void;
}

export function SearchToolbar({
  query,
  roots,
  regexError,
  searchInputRef,
  onChange,
}: SearchToolbarProps) {
  const [showHelp, setShowHelp] = useState(false);

  return (
    <div className="relative flex shrink-0 flex-col gap-1.5 border-b border-slate-300 bg-white px-2.5 py-2">
      {/* 第一行：主搜索框 + 目标范围 + 工具开关 */}
      <div className="flex flex-wrap items-center gap-1.5">
        <div
          className={[
            "flex h-8 min-w-60 flex-1 items-center gap-1.5 rounded-md border bg-white px-2.5 transition-colors",
            regexError
              ? "border-red-400 ring-1 ring-red-200"
              : "border-slate-300 focus-within:border-blue-500 focus-within:ring-1 focus-within:ring-blue-200",
          ].join(" ")}
        >
          <Search className="size-3.5 shrink-0 text-slate-400" />
          <input
            ref={searchInputRef}
            type="text"
            autoFocus
            value={query.query}
            onChange={(e) => onChange({ query: e.target.value })}
            onKeyDown={(e) => {
              if (e.key === "Escape" && query.query) {
                e.preventDefault();
                onChange({ query: "" });
              }
            }}
            placeholder="搜索 .prg 标题与内容（支持空格 AND、| OR、-排除、title: / path:）"
            className="min-w-0 flex-1 bg-transparent text-[13px] text-slate-900 outline-none placeholder:text-slate-400"
          />
          {query.query && (
            <button
              type="button"
              onClick={() => onChange({ query: "" })}
              title="清空搜索 (Esc)"
              className="rounded p-0.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
            >
              <X className="size-3.5" />
            </button>
          )}
        </div>

        <button
          type="button"
          onClick={() => onChange({ caseSensitive: !query.caseSensitive })}
          title="区分大小写"
          className={[
            "flex h-8 w-8 items-center justify-center rounded-md border transition-colors",
            query.caseSensitive
              ? "border-blue-500 bg-blue-50 text-blue-700"
              : "border-slate-300 bg-white text-slate-600 hover:bg-slate-50",
          ].join(" ")}
        >
          <CaseSensitive className="size-4" />
        </button>

        <button
          type="button"
          onClick={() => onChange({ useRegex: !query.useRegex })}
          title="正则表达式"
          className={[
            "flex h-8 w-8 items-center justify-center rounded-md border transition-colors",
            query.useRegex
              ? "border-blue-500 bg-blue-50 text-blue-700"
              : "border-slate-300 bg-white text-slate-600 hover:bg-slate-50",
          ].join(" ")}
        >
          <Regex className="size-4" />
        </button>

        <button
          type="button"
          onClick={() => setShowHelp((v) => !v)}
          title="检索语法说明"
          className={[
            "flex h-8 w-8 items-center justify-center rounded-md border transition-colors",
            showHelp
              ? "border-blue-500 bg-blue-50 text-blue-700"
              : "border-slate-300 bg-white text-slate-600 hover:bg-slate-50",
          ].join(" ")}
        >
          <HelpCircle className="size-4" />
        </button>
      </div>

      {/* 第二行：搜索范围 + 目录 + 格式 + 开关 */}
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <label className="flex items-center gap-1 text-slate-600">
          <span>范围:</span>
          <select
            value={query.searchTarget}
            onChange={(e) =>
              onChange({
                searchTarget: e.target.value as SearchQuery["searchTarget"],
              })
            }
            className="h-6 rounded border border-slate-300 bg-white px-1.5 text-xs text-slate-800 outline-none focus:border-blue-500"
          >
            <option value="all">标题 + 内容</option>
            <option value="title">仅文件标题</option>
            <option value="content">仅文件内容</option>
          </select>
        </label>

        <label className="flex items-center gap-1 text-slate-600">
          <span>目录:</span>
          <select
            value={query.rootFilter ?? ""}
            onChange={(e) =>
              onChange({ rootFilter: e.target.value || null })
            }
            className="h-6 max-w-60 rounded border border-slate-300 bg-white px-1.5 text-xs text-slate-800 outline-none focus:border-blue-500"
          >
            <option value="">全部已索引目录</option>
            {roots.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
        </label>

        <label className="flex items-center gap-1 text-slate-600">
          <span>格式:</span>
          <select
            value={query.formatFilter}
            onChange={(e) =>
              onChange({
                formatFilter: e.target.value as SearchQuery["formatFilter"],
              })
            }
            className="h-6 rounded border border-slate-300 bg-white px-1.5 text-xs text-slate-800 outline-none focus:border-blue-500"
          >
            <option value="all">全部 .prg</option>
            <option value="v3">仅 v3 SQLite</option>
            <option value="v2">仅 v2 ZIP</option>
          </select>
        </label>

        <div className="mx-0.5 h-4 w-px bg-slate-200" />

        <button
          type="button"
          onClick={() => onChange({ includeTableCells: !query.includeTableCells })}
          className={[
            "flex h-6 items-center gap-1 rounded border px-2 text-xs transition-colors",
            query.includeTableCells
              ? "border-amber-300 bg-amber-50 text-amber-800"
              : "border-slate-200 bg-slate-50 text-slate-500 hover:bg-slate-100",
          ].join(" ")}
          title="包含多维表格文本列与标签字段"
        >
          <Table2 className="size-3" />
          <span>含表格</span>
        </button>

        <button
          type="button"
          onClick={() => onChange({ includeHistory: !query.includeHistory })}
          className={[
            "flex h-6 items-center gap-1 rounded border px-2 text-xs transition-colors",
            query.includeHistory
              ? "border-blue-300 bg-blue-50 text-blue-700"
              : "border-slate-200 bg-slate-50 text-slate-500 hover:bg-slate-100",
          ].join(" ")}
          title="包含 .flux-graph/history/ 历史快照"
        >
          <History className="size-3" />
          <span>含历史</span>
        </button>

        <button
          type="button"
          onClick={() => onChange({ includeBackup: !query.includeBackup })}
          className={[
            "flex h-6 items-center gap-1 rounded border px-2 text-xs transition-colors",
            query.includeBackup
              ? "border-slate-400 bg-slate-200 text-slate-800"
              : "border-slate-200 bg-slate-50 text-slate-500 hover:bg-slate-100",
          ].join(" ")}
          title="包含 .flux-graph/backup-v2/ 旧版备份"
        >
          <Archive className="size-3" />
          <span>含备份</span>
        </button>
      </div>

      {regexError && (
        <div className="rounded border border-red-200 bg-red-50 px-2 py-1 text-xs text-red-700">
          正则表达式错误：{regexError}
        </div>
      )}

      {showHelp && (
        <div className="absolute top-11 right-2.5 z-40 w-80 rounded-lg border border-slate-300 bg-white p-3 text-xs text-slate-700 shadow-lg">
          <div className="mb-1.5 flex items-center justify-between font-semibold text-slate-900">
            <span>检索语法与快捷键</span>
            <button
              type="button"
              onClick={() => setShowHelp(false)}
              className="rounded p-0.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
            >
              <X className="size-3.5" />
            </button>
          </div>
          <ul className="space-y-1 text-[11px] leading-relaxed">
            <li><code className="rounded bg-slate-100 px-1">数学 导数</code> — 同时包含（AND）</li>
            <li><code className="rounded bg-slate-100 px-1">数学 | 物理</code> — 任意包含（OR）</li>
            <li><code className="rounded bg-slate-100 px-1">数学 -草稿</code> — 排除包含“草稿”的文档</li>
            <li><code className="rounded bg-slate-100 px-1">&quot;完整短语&quot;</code> — 精确短语匹配</li>
            <li><code className="rounded bg-slate-100 px-1">title:高考</code> — 仅匹配文件名标题</li>
            <li><code className="rounded bg-slate-100 px-1">path:03数</code> — 匹配目录路径</li>
            <li><code className="rounded bg-slate-100 px-1">content:公式</code> — 仅匹配正文内容</li>
            <li className="border-t border-slate-100 pt-1 text-slate-500">
              <code>Ctrl+F</code> 聚焦 · <code>Ctrl+T</code> 新标签 · <code>Ctrl+N</code> 新窗口 · <code>F3</code> 下一个匹配
            </li>
          </ul>
        </div>
      )}
    </div>
  );
}
