import {
  ChevronDown,
  ChevronUp,
  ExternalLink,
  FileText,
  LocateFixed,
} from "lucide-react";
import { useEffect, useMemo, useRef } from "react";
import type { FilePreviewResponse, MatchOccurrence, PreviewBlock } from "../types";
import { blockKindBadgeClass, blockKindLabel, sourceKindBadgeClass, sourceKindLabel } from "../utils";
import { OverviewRuler } from "./OverviewRuler";

interface PreviewPaneProps {
  preview: FilePreviewResponse | null;
  loading: boolean;
  activeOccIndex: number;
  jumpSeq: number;
  onJumpOcc: (occIndex: number) => void;
  onOpenFileInFluxGraph: (path: string, docId: string | null) => void;
  onOpenNodeInFluxGraph: (path: string, entityUuid: string, docId: string | null) => void;
}

function renderBlockContent(
  block: PreviewBlock,
  occsByBlock: MatchOccurrence[],
  activeOccIndex: number,
  activeMarkRef: React.RefObject<HTMLElement | null>,
) {
  if (occsByBlock.length === 0) return block.content;
  const parts: React.ReactNode[] = [];
  let cursor = 0;
  for (const occ of occsByBlock) {
    if (occ.startChar > cursor) {
      parts.push(block.content.slice(cursor, occ.startChar));
    }
    const isActive = occ.occIndex === activeOccIndex;
    parts.push(
      <mark
        key={occ.occIndex}
        ref={isActive ? activeMarkRef : undefined}
        data-occ-index={occ.occIndex}
        className={isActive ? "fg-hit-active" : "fg-hit"}
      >
        {block.content.slice(occ.startChar, occ.endChar)}
      </mark>,
    );
    cursor = Math.max(cursor, occ.endChar);
  }
  if (cursor < block.content.length) {
    parts.push(block.content.slice(cursor));
  }
  return parts;
}

export function PreviewPane({
  preview,
  loading,
  activeOccIndex,
  jumpSeq,
  onJumpOcc,
  onOpenFileInFluxGraph,
  onOpenNodeInFluxGraph,
}: PreviewPaneProps) {
  const activeMarkRef = useRef<HTMLElement | null>(null);
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);

  const occsGrouped = useMemo(() => {
    const map = new Map<number, MatchOccurrence[]>();
    if (!preview) return map;
    for (const occ of preview.occurrences) {
      const list = map.get(occ.blockIndex);
      if (list) list.push(occ);
      else map.set(occ.blockIndex, [occ]);
    }
    return map;
  }, [preview]);

  useEffect(() => {
    if (!preview || preview.occurrences.length === 0) return;
    const raf = requestAnimationFrame(() => {
      activeMarkRef.current?.scrollIntoView({
        block: "center",
        behavior: "smooth",
      });
    });
    return () => cancelAnimationFrame(raf);
  }, [preview?.file.path, activeOccIndex, jumpSeq]);

  const totalOcc = preview?.occurrences.length ?? 0;
  const activeOcc = totalOcc > 0 ? preview!.occurrences[Math.min(activeOccIndex, totalOcc - 1)] : null;

  if (!preview) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 bg-white text-xs text-slate-400">
        <FileText className="size-8 stroke-[1.2] text-slate-300" />
        <span>{loading ? "正在加载 .prg 预览…" : "在左侧选择一个 .prg 文件以预览清洗后的正文"}</span>
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col bg-white">
      {/* 预览顶部工具栏 */}
      <div className="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-slate-200 bg-slate-50 px-2.5">
        <div className="flex min-w-0 items-center gap-1.5">
          <FileText className="size-4 shrink-0 text-blue-600" />
          <span className="truncate text-xs font-semibold text-slate-900" title={preview.file.path}>
            {preview.file.title}.prg
          </span>
          <span className="shrink-0 rounded border border-slate-200 bg-white px-1 text-[10px] font-medium text-slate-600 uppercase">
            {preview.file.formatKind}
          </span>
          <span
            className={`shrink-0 rounded border px-1 text-[10px] font-medium ${sourceKindBadgeClass(preview.file.sourceKind)}`}
          >
            {sourceKindLabel(preview.file.sourceKind)}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          {totalOcc > 0 && (
            <div className="flex items-center gap-1 rounded border border-slate-200 bg-white px-1 py-0.5 text-[11px]">
              <button
                type="button"
                onClick={() => onJumpOcc((activeOccIndex - 1 + totalOcc) % totalOcc)}
                title="上一个匹配 (Shift+F3)"
                className="flex items-center gap-0.5 rounded px-1 py-0.5 text-slate-700 hover:bg-slate-100"
              >
                <ChevronUp className="size-3.5" />
                <span className="hidden lg:inline">上一个</span>
              </button>
              <span className="tabular-nums min-w-10 text-center font-medium text-slate-700">
                {Math.min(activeOccIndex + 1, totalOcc)}/{totalOcc}
              </span>
              <button
                type="button"
                onClick={() => onJumpOcc((activeOccIndex + 1) % totalOcc)}
                title="下一个匹配 (F3)"
                className="flex items-center gap-0.5 rounded px-1 py-0.5 text-slate-700 hover:bg-slate-100"
              >
                <span className="hidden lg:inline">下一个</span>
                <ChevronDown className="size-3.5" />
              </button>
            </div>
          )}

          {activeOcc?.entityUuid && (
            <button
              type="button"
              onClick={() =>
                onOpenNodeInFluxGraph(
                  preview.file.path,
                  activeOcc.entityUuid!,
                  preview.file.docId,
                )
              }
              title="通过 prg:// 协议在 Flux Graph 中打开并定位到当前高亮节点"
              className="flex h-6 items-center gap-1 rounded border border-orange-300 bg-orange-50 px-2 text-[11px] font-medium text-orange-700 hover:bg-orange-100"
            >
              <LocateFixed className="size-3.5" />
              <span>定位节点</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => onOpenFileInFluxGraph(preview.file.path, preview.file.docId)}
            title="在 Flux Graph 中打开此文件"
            className="flex h-6 items-center gap-1 rounded border border-blue-200 bg-blue-50 px-2 text-[11px] font-medium text-blue-700 hover:bg-blue-100"
          >
            <ExternalLink className="size-3.5" />
            <span>打开</span>
          </button>
        </div>
      </div>

      {/* 文档主体 + 右侧刻度尺 */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div
          ref={scrollContainerRef}
          className="min-h-0 flex-1 overflow-y-auto px-3 py-2.5"
        >
          {preview.blocks.length === 0 ? (
            <div className="flex h-32 items-center justify-center text-xs text-slate-400">
              此 .prg 文件中没有可显示的文本内容（可能仅包含手写笔迹或图片）
            </div>
          ) : (
            <div className="space-y-2">
              {preview.blocks.map((block) => {
                const occs = occsGrouped.get(block.blockIndex) ?? [];
                const hasActive = occs.some((o) => o.occIndex === activeOccIndex);
                const isSection = block.kind === "section";
                return (
                  <div
                    key={block.blockIndex}
                    className={[
                      "group rounded-md border px-2.5 py-1.5 transition-colors",
                      hasActive
                        ? "border-orange-300 bg-orange-50/40"
                        : occs.length > 0
                          ? "border-blue-200 bg-blue-50/20"
                          : isSection
                            ? "border-slate-200 bg-slate-50/80"
                            : "border-slate-150 border-slate-100 bg-white hover:border-slate-200",
                    ].join(" ")}
                  >
                    <div className="mb-0.5 flex items-center justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <span
                          className={`shrink-0 rounded border px-1 py-0 text-[10px] font-medium ${blockKindBadgeClass(block.kind)}`}
                        >
                          {blockKindLabel(block.kind)}
                        </span>
                        {block.label !== blockKindLabel(block.kind) &&
                          block.label !== "文本节点" &&
                          block.label !== "分组标题" && (
                            <span className="shrink-0 text-[10px] text-slate-500">
                              {block.label}
                            </span>
                          )}
                        {block.sectionPath && (
                          <span
                            className="truncate text-[10px] text-slate-400"
                            title={block.sectionPath}
                          >
                            {block.sectionPath}
                          </span>
                        )}
                      </div>

                      {block.entityUuid && (
                        <button
                          type="button"
                          onClick={() =>
                            onOpenNodeInFluxGraph(
                              preview.file.path,
                              block.entityUuid!,
                              preview.file.docId,
                            )
                          }
                          title="在 Flux Graph 中定位此节点"
                          className="flex shrink-0 items-center gap-0.5 rounded px-1 py-0.5 text-[10px] text-blue-600 opacity-0 transition-opacity hover:bg-blue-100 group-hover:opacity-100"
                        >
                          <LocateFixed className="size-3" />
                          <span>跳转</span>
                        </button>
                      )}
                    </div>

                    <div
                      className={[
                        "break-words whitespace-pre-wrap select-text",
                        isSection
                          ? "text-[13.5px] font-semibold text-slate-900"
                          : "text-[13px] leading-relaxed text-slate-800",
                      ].join(" ")}
                    >
                      {renderBlockContent(block, occs, activeOccIndex, activeMarkRef)}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <OverviewRuler
          occurrences={preview.occurrences}
          activeOccIndex={activeOccIndex}
          onJump={onJumpOcc}
        />
      </div>
    </div>
  );
}
