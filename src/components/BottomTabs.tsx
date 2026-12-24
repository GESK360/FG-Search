import { useVirtualizer } from "@tanstack/react-virtual";
import { BarChart3, Copy, Info, Link2, ListOrdered } from "lucide-react";
import { useEffect, useRef } from "react";
import type { BottomTabId, FilePreviewResponse } from "../types";
import {
  blockKindBadgeClass,
  blockKindLabel,
  formatBytes,
  formatDateTime,
  sourceKindLabel,
} from "../utils";

interface BottomTabsProps {
  preview: FilePreviewResponse | null;
  activeTab: BottomTabId;
  activeOccIndex: number;
  queryText: string;
  onTabChange: (tab: BottomTabId) => void;
  onJumpOcc: (occIndex: number) => void;
  onOpenNodeInFluxGraph: (path: string, entityUuid: string, docId: string | null) => void;
  onCopyText: (text: string, label: string) => void;
  onCopyDeepLink: (path: string, targetUuid: string | null, docId: string | null) => void;
}

export function BottomTabs({
  preview,
  activeTab,
  activeOccIndex,
  queryText,
  onTabChange,
  onJumpOcc,
  onOpenNodeInFluxGraph,
  onCopyText,
  onCopyDeepLink,
}: BottomTabsProps) {
  const listRef = useRef<HTMLDivElement | null>(null);
  const occurrences = preview?.occurrences ?? [];

  const virtualizer = useVirtualizer({
    count: occurrences.length,
    getScrollElement: () => listRef.current,
    estimateSize: () => 28,
    overscan: 10,
  });

  useEffect(() => {
    if (activeTab === "matches" && occurrences.length > 0 && activeOccIndex >= 0) {
      virtualizer.scrollToIndex(Math.min(activeOccIndex, occurrences.length - 1), {
        align: "auto",
      });
    }
  }, [activeTab, activeOccIndex, occurrences.length]);

  return (
    <div className="flex h-full min-h-0 flex-col bg-white">
      {/* 底部标签内容 */}
      <div className="min-h-0 flex-1 overflow-hidden">
        {activeTab === "matches" && (
          <div className="flex h-full min-h-0 flex-col">
            <div className="flex h-6 shrink-0 items-center justify-between border-b border-slate-200 bg-slate-50 px-2.5 text-[11px] text-slate-600">
              <span className="truncate">
                {queryText.trim()
                  ? `${queryText.trim()}（${occurrences.length} 个结果）`
                  : "输入关键词以定位文件内具体词句"}
              </span>
              {occurrences.length > 0 && (
                <span className="shrink-0 text-[10px] text-slate-400">
                  单击跳转预览 · 双击在 Flux Graph 定位节点
                </span>
              )}
            </div>
            <div ref={listRef} className="min-h-0 flex-1 overflow-y-auto">
              {occurrences.length === 0 ? (
                <div className="flex h-full items-center justify-center text-xs text-slate-400">
                  {preview ? "此文件正文中无匹配条目" : "未选择文件"}
                </div>
              ) : (
                <div
                  className="relative"
                  style={{ height: virtualizer.getTotalSize() }}
                >
                  {virtualizer.getVirtualItems().map((vItem) => {
                    const occ = occurrences[vItem.index];
                    const isActive = occ.occIndex === activeOccIndex;
                    return (
                      <div
                        key={occ.occIndex}
                        onClick={() => onJumpOcc(occ.occIndex)}
                        onDoubleClick={() => {
                          if (preview && occ.entityUuid) {
                            onOpenNodeInFluxGraph(
                              preview.file.path,
                              occ.entityUuid,
                              preview.file.docId,
                            );
                          }
                        }}
                        style={{
                          position: "absolute",
                          top: 0,
                          left: 0,
                          width: "100%",
                          height: vItem.size,
                          transform: `translateY(${vItem.start}px)`,
                        }}
                        className={[
                          "flex cursor-pointer items-center gap-2 border-b border-slate-100 px-2.5 text-xs",
                          isActive
                            ? "bg-orange-100/90 text-slate-950"
                            : "hover:bg-blue-50/70",
                        ].join(" ")}
                      >
                        <span className="tabular-nums w-6 shrink-0 text-right text-[11px] text-slate-400">
                          {occ.occIndex + 1}
                        </span>
                        <span
                          className={`shrink-0 rounded border px-1 text-[10px] ${blockKindBadgeClass(occ.kind)}`}
                        >
                          {blockKindLabel(occ.kind)}
                        </span>
                        <div className="min-w-0 flex-1 truncate text-slate-700">
                          <span>{occ.snippetBefore}</span>
                          <mark className={isActive ? "fg-hit-active" : "fg-hit"}>
                            {occ.snippetMatch}
                          </mark>
                          <span>{occ.snippetAfter}</span>
                        </div>
                        {occ.sectionPath && (
                          <span
                            className="hidden max-w-36 shrink-0 truncate text-[10px] text-slate-400 lg:inline"
                            title={occ.sectionPath}
                          >
                            {occ.sectionPath}
                          </span>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        )}

        {activeTab === "info" && (
          <div className="h-full overflow-y-auto p-3 text-xs">
            {!preview ? (
              <div className="text-slate-400">未选择文件</div>
            ) : (
              <div className="space-y-2">
                <div className="grid grid-cols-[88px_1fr] gap-x-2 gap-y-1.5">
                  <span className="text-slate-500">文件标题</span>
                  <span className="font-medium text-slate-900">{preview.file.title}.prg</span>

                  <span className="text-slate-500">完整路径</span>
                  <div className="flex items-center gap-1.5">
                    <span className="min-w-0 flex-1 break-all text-slate-800">
                      {preview.file.path}
                    </span>
                    <button
                      type="button"
                      onClick={() => onCopyText(preview.file.path, "已复制完整路径")}
                      className="shrink-0 rounded border border-slate-200 px-1.5 py-0.5 text-[11px] text-slate-600 hover:bg-slate-100"
                    >
                      <Copy className="size-3" />
                    </button>
                  </div>

                  <span className="text-slate-500">DocID</span>
                  <span className="font-mono text-[11px] text-slate-700">
                    {preview.file.docId ?? "-"}
                  </span>

                  <span className="text-slate-500">格式版本</span>
                  <span className="text-slate-800">
                    {preview.file.formatKind.toUpperCase()} ({preview.file.formatVersion})
                  </span>

                  <span className="text-slate-500">来源分类</span>
                  <span className="text-slate-800">
                    {sourceKindLabel(preview.file.sourceKind)}
                  </span>

                  <span className="text-slate-500">文件大小</span>
                  <span className="tabular-nums text-slate-800">
                    {formatBytes(preview.file.sizeBytes)}
                  </span>

                  <span className="text-slate-500">修改时间</span>
                  <span className="tabular-nums text-slate-800">
                    {formatDateTime(preview.file.mtimeMs)}
                  </span>

                  <span className="text-slate-500">创建时间</span>
                  <span className="tabular-nums text-slate-800">
                    {formatDateTime(preview.file.ctimeMs)}
                  </span>

                  <span className="text-slate-500">结构统计</span>
                  <span className="tabular-nums text-slate-800">
                    {preview.file.entityCount} 个节点 · {preview.file.penStrokeCount} 条笔迹 ·{" "}
                    {preview.file.attachmentCount} 个附件 · {preview.file.textCharCount} 字
                  </span>
                </div>

                <div className="pt-2">
                  <button
                    type="button"
                    onClick={() =>
                      onCopyDeepLink(preview.file.path, null, preview.file.docId)
                    }
                    className="inline-flex items-center gap-1 rounded border border-blue-200 bg-blue-50 px-2.5 py-1 text-xs text-blue-700 hover:bg-blue-100"
                  >
                    <Link2 className="size-3.5" />
                    复制 prg:// 深链接
                  </button>
                </div>
              </div>
            )}
          </div>
        )}

        {activeTab === "stats" && (
          <div className="h-full overflow-y-auto p-3 text-xs">
            {!preview || preview.occurrences.length === 0 ? (
              <div className="text-slate-400">暂无匹配分布统计</div>
            ) : (
              <div className="grid gap-4 md:grid-cols-2">
                <div>
                  <div className="mb-1.5 font-semibold text-slate-700">按节点类型分布</div>
                  <div className="space-y-1">
                    {preview.kindStats.map((s) => (
                      <button
                        key={s.kind}
                        type="button"
                        onClick={() => {
                          onJumpOcc(s.firstOccIndex);
                          onTabChange("matches");
                        }}
                        className="flex w-full items-center justify-between rounded border border-slate-100 px-2 py-1 hover:bg-blue-50"
                      >
                        <span
                          className={`rounded border px-1.5 text-[10px] font-medium ${blockKindBadgeClass(s.kind)}`}
                        >
                          {blockKindLabel(s.kind)}
                        </span>
                        <span className="tabular-nums font-medium text-slate-700">
                          {s.count} 处
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
                <div>
                  <div className="mb-1.5 font-semibold text-slate-700">按分组分布</div>
                  <div className="space-y-1">
                    {preview.sectionStats.map((s) => (
                      <button
                        key={s.sectionPath}
                        type="button"
                        onClick={() => {
                          onJumpOcc(s.firstOccIndex);
                          onTabChange("matches");
                        }}
                        className="flex w-full items-center justify-between gap-2 rounded border border-slate-100 px-2 py-1 text-left hover:bg-blue-50"
                      >
                        <span className="truncate text-slate-700">{s.sectionPath}</span>
                        <span className="tabular-nums shrink-0 font-medium text-slate-700">
                          {s.count} 处
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}
          </div>
        )}
      </div>

      {/* 底部标签切换条（类似 AnyTXT） */}
      <div className="flex h-7 shrink-0 items-center border-t border-slate-300 bg-slate-100 px-1">
        {[
          { id: "matches" as const, label: `搜索结果 (${occurrences.length})`, icon: ListOrdered },
          { id: "info" as const, label: "文件信息", icon: Info },
          { id: "stats" as const, label: "分布统计", icon: BarChart3 },
        ].map((t) => {
          const Icon = t.icon;
          const active = activeTab === t.id;
          return (
            <button
              key={t.id}
              type="button"
              onClick={() => onTabChange(t.id)}
              className={[
                "flex h-6 items-center gap-1 rounded px-2.5 text-xs transition-colors",
                active
                  ? "bg-blue-600 font-medium text-white shadow-xs"
                  : "text-slate-600 hover:bg-slate-200 hover:text-slate-900",
              ].join(" ")}
            >
              <Icon className="size-3.5" />
              <span>{t.label}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
