import {
  flexRender,
  getCoreRowModel,
  getSortedRowModel,
  useReactTable,
  type ColumnDef,
  type ColumnSizingState,
  type SortingState,
  type VisibilityState,
} from "@tanstack/react-table";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  ArrowDown,
  ArrowUp,
  Columns3,
  Copy,
  ExternalLink,
  FileText,
  FolderOpen,
  Link2,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { ColumnFilterState, FileSearchHit } from "../types";
import {
  formatBytes,
  formatDateTime,
  middleTruncatePath,
  sourceKindBadgeClass,
  sourceKindLabel,
} from "../utils";

const STORAGE_KEY_VIS = "fg-search:col-visibility:v1";
const STORAGE_KEY_SIZE = "fg-search:col-sizing:v1";

const DEFAULT_VISIBILITY: VisibilityState = {
  title: true,
  matchCount: true,
  mtimeMs: true,
  dirPath: true,
  sizeBytes: true,
  formatKind: true,
  sourceKind: true,
  entityCount: false,
  penStrokeCount: false,
  attachmentCount: false,
  textCharCount: false,
  ctimeMs: false,
  docId: false,
};

const COLUMN_LABELS: Record<string, string> = {
  title: "文件名（标题）",
  matchCount: "命中数",
  mtimeMs: "修改日期",
  dirPath: "所在目录",
  sizeBytes: "大小",
  formatKind: "格式",
  sourceKind: "来源",
  entityCount: "节点数",
  penStrokeCount: "笔迹数",
  attachmentCount: "附件数",
  textCharCount: "字数",
  ctimeMs: "创建日期",
  docId: "DocID",
};

interface FileTableProps {
  hits: FileSearchHit[];
  selectedPath: string | null;
  columnFilters: ColumnFilterState;
  hasQuery: boolean;
  onFilterChange: (patch: Partial<ColumnFilterState>) => void;
  onClearFilters: () => void;
  onSelectFile: (path: string) => void;
  onOpenInFluxGraph: (hit: FileSearchHit) => void;
  onRevealInExplorer: (path: string) => void;
  onCopyText: (text: string, label: string) => void;
  onCopyDeepLink: (hit: FileSearchHit) => void;
}

function renderTitleWithRanges(title: string, ranges: [number, number][]) {
  if (!ranges || ranges.length === 0) return title;
  const parts: React.ReactNode[] = [];
  let cursor = 0;
  for (let i = 0; i < ranges.length; i++) {
    const [s, e] = ranges[i];
    if (s > cursor) {
      parts.push(title.slice(cursor, s));
    }
    if (e > s) {
      parts.push(
        <mark key={i} className="fg-hit">
          {title.slice(s, e)}
        </mark>,
      );
    }
    cursor = Math.max(cursor, e);
  }
  if (cursor < title.length) {
    parts.push(title.slice(cursor));
  }
  return parts;
}

export function FileTable({
  hits,
  selectedPath,
  columnFilters,
  hasQuery,
  onFilterChange,
  onClearFilters,
  onSelectFile,
  onOpenInFluxGraph,
  onRevealInExplorer,
  onCopyText,
  onCopyDeepLink,
}: FileTableProps) {
  const [sorting, setSorting] = useState<SortingState>([]);
  const [columnVisibility, setColumnVisibility] = useState<VisibilityState>(() => {
    try {
      const saved = localStorage.getItem(STORAGE_KEY_VIS);
      if (saved) return { ...DEFAULT_VISIBILITY, ...JSON.parse(saved) };
    } catch {
      // ignore
    }
    return DEFAULT_VISIBILITY;
  });
  const [columnSizing, setColumnSizing] = useState<ColumnSizingState>(() => {
    try {
      const saved = localStorage.getItem(STORAGE_KEY_SIZE);
      if (saved) return JSON.parse(saved);
    } catch {
      // ignore
    }
    return {};
  });
  const [showColPicker, setShowColPicker] = useState<{ x: number; y: number } | null>(null);
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; hit: FileSearchHit } | null>(null);

  const scrollRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY_VIS, JSON.stringify(columnVisibility));
    } catch {
      // ignore
    }
  }, [columnVisibility]);

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY_SIZE, JSON.stringify(columnSizing));
    } catch {
      // ignore
    }
  }, [columnSizing]);

  useEffect(() => {
    const close = () => {
      setShowColPicker(null);
      setCtxMenu(null);
    };
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, []);

  const columns = useMemo<ColumnDef<FileSearchHit>[]>(
    () => [
      {
        id: "title",
        accessorKey: "title",
        header: "文件名（标题）",
        size: 190,
        minSize: 100,
        cell: ({ row }) => (
          <div className="flex min-w-0 items-center gap-1.5" title={row.original.title}>
            <FileText className="size-3.5 shrink-0 text-blue-600/80" />
            <span className="truncate font-medium text-slate-900">
              {renderTitleWithRanges(row.original.title, row.original.titleMatchRanges)}
            </span>
          </div>
        ),
      },
      {
        id: "matchCount",
        accessorKey: "matchCount",
        header: "命中",
        size: 56,
        minSize: 44,
        cell: ({ row }) => (
          <div className="tabular-nums text-right">
            {row.original.matchCount > 0 ? (
              <span className="inline-block rounded bg-blue-100 px-1.5 text-[11px] font-semibold text-blue-700">
                {row.original.matchCount}
              </span>
            ) : (
              <span className="text-slate-400">-</span>
            )}
          </div>
        ),
      },
      {
        id: "mtimeMs",
        accessorKey: "mtimeMs",
        header: "修改日期",
        size: 132,
        minSize: 95,
        cell: ({ row }) => (
          <span className="tabular-nums text-slate-600">
            {formatDateTime(row.original.mtimeMs)}
          </span>
        ),
      },
      {
        id: "dirPath",
        accessorKey: "dirPath",
        header: "目录",
        size: 200,
        minSize: 100,
        cell: ({ row }) => (
          <span className="truncate text-slate-600" title={row.original.dirPath}>
            {middleTruncatePath(row.original.dirPath, 40)}
          </span>
        ),
      },
      {
        id: "sizeBytes",
        accessorKey: "sizeBytes",
        header: "大小",
        size: 76,
        minSize: 60,
        cell: ({ row }) => (
          <span className="tabular-nums block text-right text-slate-600">
            {formatBytes(row.original.sizeBytes)}
          </span>
        ),
      },
      {
        id: "formatKind",
        accessorKey: "formatKind",
        header: "格式",
        size: 58,
        minSize: 46,
        cell: ({ row }) => (
          <span
            className="inline-block rounded border border-slate-200 bg-slate-50 px-1 text-[10px] font-medium text-slate-600 uppercase"
            title={`格式版本：${row.original.formatVersion}`}
          >
            {row.original.formatKind}
          </span>
        ),
      },
      {
        id: "sourceKind",
        accessorKey: "sourceKind",
        header: "来源",
        size: 58,
        minSize: 46,
        cell: ({ row }) => (
          <span
            className={`inline-block rounded border px-1 text-[10px] font-medium ${sourceKindBadgeClass(row.original.sourceKind)}`}
          >
            {sourceKindLabel(row.original.sourceKind)}
          </span>
        ),
      },
      {
        id: "entityCount",
        accessorKey: "entityCount",
        header: "节点",
        size: 56,
        minSize: 44,
        cell: ({ row }) => (
          <span className="tabular-nums block text-right text-slate-600">
            {row.original.entityCount}
          </span>
        ),
      },
      {
        id: "penStrokeCount",
        accessorKey: "penStrokeCount",
        header: "笔迹",
        size: 62,
        minSize: 46,
        cell: ({ row }) => (
          <span className="tabular-nums block text-right text-slate-500">
            {row.original.penStrokeCount}
          </span>
        ),
      },
      {
        id: "attachmentCount",
        accessorKey: "attachmentCount",
        header: "附件",
        size: 52,
        minSize: 42,
        cell: ({ row }) => (
          <span className="tabular-nums block text-right text-slate-500">
            {row.original.attachmentCount}
          </span>
        ),
      },
      {
        id: "textCharCount",
        accessorKey: "textCharCount",
        header: "字数",
        size: 68,
        minSize: 50,
        cell: ({ row }) => (
          <span className="tabular-nums block text-right text-slate-600">
            {row.original.textCharCount}
          </span>
        ),
      },
      {
        id: "ctimeMs",
        accessorKey: "ctimeMs",
        header: "创建日期",
        size: 132,
        minSize: 95,
        cell: ({ row }) => (
          <span className="tabular-nums text-slate-500">
            {formatDateTime(row.original.ctimeMs)}
          </span>
        ),
      },
      {
        id: "docId",
        accessorKey: "docId",
        header: "DocID",
        size: 170,
        minSize: 100,
        cell: ({ row }) => (
          <span className="truncate font-mono text-[11px] text-slate-500" title={row.original.docId ?? ""}>
            {row.original.docId ?? "-"}
          </span>
        ),
      },
    ],
    [],
  );

  const table = useReactTable({
    data: hits,
    columns,
    state: { sorting, columnVisibility, columnSizing },
    onSortingChange: setSorting,
    onColumnVisibilityChange: setColumnVisibility,
    onColumnSizingChange: setColumnSizing,
    columnResizeMode: "onChange",
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
  });

  const rows = table.getRowModel().rows;
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => 27,
    overscan: 12,
  });

  const filterInputMeta: Partial<Record<keyof ColumnFilterState, string>> = {
    title: "筛选标题…",
    matchCount: ">0",
    mtimeMs: "2026-11~2026-12",
    dirPath: "目录关键字…",
    sizeBytes: ">1MB",
    formatKind: "v3 / v2",
    sourceKind: "正式/历史",
  };

  const hasAnyColumnFilter = Object.values(columnFilters).some((v) => v.trim() !== "");

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (rows.length === 0) return;
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp" && e.key !== "Enter") return;
    const curIdx = rows.findIndex((r) => r.original.path === selectedPath);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      const next = curIdx < 0 ? 0 : Math.min(rows.length - 1, curIdx + 1);
      onSelectFile(rows[next].original.path);
      virtualizer.scrollToIndex(next);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      const prev = curIdx <= 0 ? 0 : curIdx - 1;
      onSelectFile(rows[prev].original.path);
      virtualizer.scrollToIndex(prev);
    } else if (e.key === "Enter" && curIdx >= 0) {
      e.preventDefault();
      onOpenInFluxGraph(rows[curIdx].original);
    }
  };

  return (
    <div
      className="flex h-full min-h-0 flex-col bg-white"
      tabIndex={0}
      onKeyDown={handleKeyDown}
    >
      {/* 表格小工具条 */}
      <div className="flex h-7 shrink-0 items-center justify-between border-b border-slate-200 bg-slate-50 px-2 text-[11px] text-slate-600">
        <span className="tabular-nums">
          {rows.length} 个文件
          {hasAnyColumnFilter && (
            <button
              type="button"
              onClick={onClearFilters}
              className="ml-2 text-blue-600 hover:underline"
            >
              清除表头筛选
            </button>
          )}
        </span>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            const rect = e.currentTarget.getBoundingClientRect();
            setShowColPicker({ x: rect.left - 110, y: rect.bottom + 4 });
          }}
          className="flex items-center gap-1 rounded px-1.5 py-0.5 text-slate-600 hover:bg-slate-200/70 hover:text-slate-900"
          title="新增/隐藏列"
        >
          <Columns3 className="size-3.5" />
          <span>列</span>
        </button>
      </div>

      {/* 滚动容器 */}
      <div ref={scrollRef} className="min-h-0 flex-1 overflow-auto">
        <div style={{ width: Math.max(table.getTotalSize(), 420), minWidth: "100%" }}>
          {/* 吸顶表头 + 内联筛选行 */}
          <div className="sticky top-0 z-10 border-b border-slate-300 bg-slate-100">
            {table.getHeaderGroups().map((hg) => (
              <div key={hg.id}>
                {/* 排序表头行 */}
                <div
                  className="flex h-7 items-center"
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setShowColPicker({ x: e.clientX, y: e.clientY });
                  }}
                >
                  {hg.headers.map((header) => {
                    const sorted = header.column.getIsSorted();
                    return (
                      <div
                        key={header.id}
                        style={{ width: header.getSize(), flexShrink: 0 }}
                        className="group relative flex h-full items-center border-r border-slate-200 px-2 text-xs font-semibold text-slate-700 select-none hover:bg-slate-200/60"
                      >
                        <button
                          type="button"
                          onClick={header.column.getToggleSortingHandler()}
                          className="flex min-w-0 flex-1 items-center gap-1 text-left"
                        >
                          <span className="truncate">
                            {flexRender(header.column.columnDef.header, header.getContext())}
                          </span>
                          {sorted === "asc" && <ArrowUp className="size-3 shrink-0 text-blue-600" />}
                          {sorted === "desc" && <ArrowDown className="size-3 shrink-0 text-blue-600" />}
                        </button>
                        {/* 列宽拖拽柄 */}
                        <div
                          onMouseDown={header.getResizeHandler()}
                          onTouchStart={header.getResizeHandler()}
                          className={`absolute top-0 right-0 h-full w-1.5 cursor-col-resize hover:bg-blue-400 ${
                            header.column.getIsResizing() ? "bg-blue-500" : ""
                          }`}
                        />
                      </div>
                    );
                  })}
                </div>

                {/* 内联表头筛选行（类似 AnyTXT） */}
                <div className="flex h-6 items-center border-t border-slate-200 bg-slate-50/95">
                  {hg.headers.map((header) => {
                    const colId = header.column.id as keyof ColumnFilterState;
                    const placeholder = filterInputMeta[colId];
                    return (
                      <div
                        key={`${header.id}-filter`}
                        style={{ width: header.getSize(), flexShrink: 0 }}
                        className="flex h-full items-center border-r border-slate-200 px-1"
                      >
                        {placeholder ? (
                          <input
                            type="text"
                            value={columnFilters[colId]}
                            onChange={(e) => onFilterChange({ [colId]: e.target.value })}
                            placeholder={placeholder}
                            className="h-4.5 w-full rounded border border-slate-200 bg-white px-1 text-[11px] text-slate-700 outline-none placeholder:text-slate-300 focus:border-blue-400"
                          />
                        ) : (
                          <span className="px-1 text-[10px] text-slate-300">—</span>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>

          {/* 虚拟化数据行 */}
          {rows.length === 0 ? (
            <div className="flex h-40 flex-col items-center justify-center gap-1 text-xs text-slate-400">
              <span>{hasQuery ? "没有找到匹配的 .prg 文件" : "当前筛选条件下没有 .prg 文件"}</span>
              <span className="text-[11px]">可尝试勾选「含历史 / 含备份」或检查右上角「目录」设置</span>
            </div>
          ) : (
            <div
              className="relative"
              style={{ height: virtualizer.getTotalSize() }}
            >
              {virtualizer.getVirtualItems().map((vRow) => {
                const row = rows[vRow.index];
                const isSelected = row.original.path === selectedPath;
                return (
                  <div
                    key={row.id}
                    onClick={() => onSelectFile(row.original.path)}
                    onDoubleClick={() => onOpenInFluxGraph(row.original)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      onSelectFile(row.original.path);
                      setCtxMenu({ x: e.clientX, y: e.clientY, hit: row.original });
                    }}
                    style={{
                      position: "absolute",
                      top: 0,
                      left: 0,
                      width: "100%",
                      height: vRow.size,
                      transform: `translateY(${vRow.start}px)`,
                    }}
                    className={[
                      "flex cursor-pointer items-center border-b border-slate-100 text-xs",
                      isSelected
                        ? "bg-blue-100/90 text-slate-950"
                        : vRow.index % 2 === 1
                          ? "bg-slate-50/40 hover:bg-blue-50/60"
                          : "bg-white hover:bg-blue-50/60",
                    ].join(" ")}
                  >
                    {row.getVisibleCells().map((cell) => (
                      <div
                        key={cell.id}
                        style={{ width: cell.column.getSize(), flexShrink: 0 }}
                        className="flex h-full min-w-0 items-center overflow-hidden border-r border-slate-100 px-2"
                      >
                        <div className="min-w-0 flex-1 truncate">
                          {flexRender(cell.column.columnDef.cell, cell.getContext())}
                        </div>
                      </div>
                    ))}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {/* 列显示/新增菜单 */}
      {showColPicker && (
        <div
          onClick={(e) => e.stopPropagation()}
          style={{
            left: Math.min(showColPicker.x, window.innerWidth - 180),
            top: Math.min(showColPicker.y, window.innerHeight - 320),
          }}
          className="fixed z-50 w-44 rounded-md border border-slate-300 bg-white py-1 shadow-lg"
        >
          <div className="border-b border-slate-100 px-2.5 py-1 text-[11px] font-semibold text-slate-500">
            显示 / 隐藏列
          </div>
          {table.getAllLeafColumns().map((col) => (
            <label
              key={col.id}
              className="flex cursor-pointer items-center gap-2 px-2.5 py-1 text-xs text-slate-700 hover:bg-slate-50"
            >
              <input
                type="checkbox"
                checked={col.getIsVisible()}
                disabled={col.id === "title"}
                onChange={col.getToggleVisibilityHandler()}
                className="accent-blue-600"
              />
              <span>{COLUMN_LABELS[col.id] ?? col.id}</span>
            </label>
          ))}
        </div>
      )}

      {/* 右键菜单 */}
      {ctxMenu && (
        <div
          onClick={(e) => e.stopPropagation()}
          style={{
            left: Math.min(ctxMenu.x, window.innerWidth - 200),
            top: Math.min(ctxMenu.y, window.innerHeight - 160),
          }}
          className="fixed z-50 w-48 rounded-md border border-slate-300 bg-white py-1 text-xs shadow-lg"
        >
          <button
            type="button"
            onClick={() => {
              onOpenInFluxGraph(ctxMenu.hit);
              setCtxMenu(null);
            }}
            className="flex w-full items-center gap-2 px-3 py-1.5 text-left text-slate-800 hover:bg-blue-50 hover:text-blue-700"
          >
            <ExternalLink className="size-3.5" />
            在 Flux Graph 中打开
          </button>
          <button
            type="button"
            onClick={() => {
              onRevealInExplorer(ctxMenu.hit.path);
              setCtxMenu(null);
            }}
            className="flex w-full items-center gap-2 px-3 py-1.5 text-left text-slate-800 hover:bg-slate-100"
          >
            <FolderOpen className="size-3.5" />
            在资源管理器中定位
          </button>
          <div className="my-1 border-t border-slate-100" />
          <button
            type="button"
            onClick={() => {
              onCopyText(ctxMenu.hit.path, "已复制文件路径");
              setCtxMenu(null);
            }}
            className="flex w-full items-center gap-2 px-3 py-1.5 text-left text-slate-800 hover:bg-slate-100"
          >
            <Copy className="size-3.5" />
            复制完整路径
          </button>
          <button
            type="button"
            onClick={() => {
              onCopyDeepLink(ctxMenu.hit);
              setCtxMenu(null);
            }}
            className="flex w-full items-center gap-2 px-3 py-1.5 text-left text-slate-800 hover:bg-slate-100"
          >
            <Link2 className="size-3.5" />
            复制 prg:// 链接
          </button>
        </div>
      )}
    </div>
  );
}
