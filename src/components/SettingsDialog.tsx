import { open } from "@tauri-apps/plugin-dialog";
import { FolderPlus, RefreshCw, Trash2, X } from "lucide-react";
import { useState } from "react";
import type { IndexStatus } from "../types";

interface SettingsDialogProps {
  roots: string[];
  indexStatus: IndexStatus | null;
  onClose: () => void;
  onSaveRoots: (roots: string[]) => Promise<void>;
  onFullReindex: () => Promise<void>;
}

export function SettingsDialog({
  roots,
  indexStatus,
  onClose,
  onSaveRoots,
  onFullReindex,
}: SettingsDialogProps) {
  const [draft, setDraft] = useState<string[]>(roots);
  const [manualPath, setManualPath] = useState("");
  const [saving, setSaving] = useState(false);

  const handlePickFolder = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "选择包含 .prg 文件的索引目录",
    });
    if (typeof selected === "string" && selected.trim()) {
      const next = selected.trim();
      if (!draft.some((r) => r.toLowerCase() === next.toLowerCase())) {
        setDraft((prev) => [...prev, next]);
      }
    }
  };

  const handleAddManual = () => {
    const next = manualPath.trim();
    if (!next) return;
    if (!draft.some((r) => r.toLowerCase() === next.toLowerCase())) {
      setDraft((prev) => [...prev, next]);
    }
    setManualPath("");
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      await onSaveRoots(draft);
      onClose();
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/35 p-4 backdrop-blur-[1px]"
      onClick={onClose}
    >
      <div
        className="w-full max-w-xl rounded-lg border border-slate-300 bg-white shadow-xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-slate-200 px-4 py-3">
          <h2 className="text-sm font-semibold text-slate-900">索引目录与设置</h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
          >
            <X className="size-4" />
          </button>
        </div>

        <div className="space-y-4 p-4 text-xs">
          <div>
            <div className="mb-1.5 flex items-center justify-between">
              <span className="font-semibold text-slate-700">监视的 .prg 目录</span>
              <button
                type="button"
                onClick={handlePickFolder}
                className="flex items-center gap-1 rounded border border-blue-200 bg-blue-50 px-2 py-1 text-xs font-medium text-blue-700 hover:bg-blue-100"
              >
                <FolderPlus className="size-3.5" />
                添加文件夹
              </button>
            </div>

            <div className="max-h-44 space-y-1.5 overflow-y-auto rounded-md border border-slate-200 bg-slate-50 p-2">
              {draft.length === 0 ? (
                <div className="py-4 text-center text-slate-400">
                  暂未添加任何索引目录，请点击右上角「添加文件夹」
                </div>
              ) : (
                draft.map((dir) => (
                  <div
                    key={dir}
                    className="flex items-center justify-between gap-2 rounded border border-slate-200 bg-white px-2.5 py-1.5"
                  >
                    <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-slate-800">
                      {dir}
                    </span>
                    <button
                      type="button"
                      onClick={() => setDraft((prev) => prev.filter((x) => x !== dir))}
                      title="移除此目录"
                      className="rounded p-1 text-slate-400 hover:bg-red-50 hover:text-red-600"
                    >
                      <Trash2 className="size-3.5" />
                    </button>
                  </div>
                ))
              )}
            </div>

            <div className="mt-2 flex gap-1.5">
              <input
                type="text"
                value={manualPath}
                onChange={(e) => setManualPath(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") handleAddManual();
                }}
                placeholder="或手动粘贴目录路径后按 Enter 添加"
                className="h-7 flex-1 rounded border border-slate-300 px-2 text-xs outline-none focus:border-blue-500"
              />
              <button
                type="button"
                onClick={handleAddManual}
                className="h-7 rounded border border-slate-300 bg-white px-2.5 text-slate-700 hover:bg-slate-50"
              >
                添加
              </button>
            </div>
          </div>

          <div className="rounded-md border border-slate-200 bg-slate-50 p-3 text-[11px] text-slate-600">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="space-y-0.5">
                <div>
                  索引数据目录：<code className="text-slate-800">{indexStatus?.dataDir ?? "-"}</code>
                </div>
                <div className="tabular-nums">
                  已索引：正式 {indexStatus?.activeFiles ?? 0} · 历史{" "}
                  {indexStatus?.historyFiles ?? 0} · 备份 {indexStatus?.backupFiles ?? 0}
                </div>
              </div>
              <button
                type="button"
                onClick={onFullReindex}
                disabled={indexStatus?.indexing}
                className="flex items-center gap-1 rounded border border-slate-300 bg-white px-2.5 py-1 text-xs text-slate-700 hover:bg-slate-100 disabled:opacity-50"
              >
                <RefreshCw className={`size-3.5 ${indexStatus?.indexing ? "animate-spin" : ""}`} />
                全量重建索引
              </button>
            </div>
          </div>
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-slate-200 bg-slate-50 px-4 py-2.5">
          <button
            type="button"
            onClick={onClose}
            className="h-7 rounded border border-slate-300 bg-white px-3 text-xs text-slate-700 hover:bg-slate-100"
          >
            取消
          </button>
          <button
            type="button"
            onClick={handleSave}
            disabled={saving}
            className="h-7 rounded bg-blue-600 px-3 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
          >
            {saving ? "保存并索引中…" : "保存并同步"}
          </button>
        </div>
      </div>
    </div>
  );
}
