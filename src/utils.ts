import type { BlockKind, ColumnFilterState, FileSearchHit, SourceKind } from "./types";

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(kb >= 100 ? 0 : 1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(mb >= 100 ? 0 : 2)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function formatDateTime(ms: number): string {
  if (!ms) return "-";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}/${pad(d.getMonth() + 1)}/${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function formatDateKey(ms: number): string {
  if (!ms) return "";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function blockKindLabel(kind: BlockKind): string {
  switch (kind) {
    case "section":
      return "分组";
    case "text":
      return "文本";
    case "details":
      return "详情";
    case "edge":
      return "连线";
    case "url":
      return "链接";
    case "latex":
      return "公式";
    case "table_cell":
      return "表格";
    case "readme":
      return "说明";
    case "tag":
      return "标签";
    default:
      return kind;
  }
}

export function blockKindBadgeClass(kind: BlockKind): string {
  switch (kind) {
    case "section":
      return "bg-blue-50 text-blue-700 border-blue-200";
    case "text":
      return "bg-slate-100 text-slate-700 border-slate-200";
    case "details":
      return "bg-emerald-50 text-emerald-700 border-emerald-200";
    case "edge":
      return "bg-purple-50 text-purple-700 border-purple-200";
    case "table_cell":
      return "bg-amber-50 text-amber-800 border-amber-200";
    case "url":
      return "bg-cyan-50 text-cyan-700 border-cyan-200";
    case "latex":
      return "bg-pink-50 text-pink-700 border-pink-200";
    case "readme":
    case "tag":
      return "bg-indigo-50 text-indigo-700 border-indigo-200";
    default:
      return "bg-slate-100 text-slate-700 border-slate-200";
  }
}

export function sourceKindLabel(kind: SourceKind): string {
  switch (kind) {
    case "active":
      return "正式";
    case "history":
      return "历史";
    case "backup":
      return "备份";
  }
}

export function sourceKindBadgeClass(kind: SourceKind): string {
  switch (kind) {
    case "active":
      return "bg-emerald-50 text-emerald-700 border-emerald-200";
    case "history":
      return "bg-amber-50 text-amber-700 border-amber-200";
    case "backup":
      return "bg-slate-100 text-slate-600 border-slate-300";
  }
}

function parseSizeBytes(expr: string): number | null {
  const m = expr.trim().match(/^(\d+(?:\.\d+)?)\s*(b|kb|k|mb|m|gb|g)?$/i);
  if (!m) return null;
  const num = parseFloat(m[1]);
  const unit = (m[2] || "b").toLowerCase();
  if (unit === "gb" || unit === "g") return num * 1024 ** 3;
  if (unit === "mb" || unit === "m") return num * 1024 ** 2;
  if (unit === "kb" || unit === "k") return num * 1024;
  return num;
}

function matchSizeFilter(sizeBytes: number, filter: string): boolean {
  const raw = filter.trim();
  if (!raw) return true;
  if (raw.includes("~")) {
    const [a, b] = raw.split("~").map((s) => s.trim());
    const min = a ? parseSizeBytes(a) : 0;
    const max = b ? parseSizeBytes(b) : Infinity;
    if (min !== null && sizeBytes < min) return false;
    if (max !== null && sizeBytes > max) return false;
    return true;
  }
  const cmp = raw.match(/^(>=|<=|>|<)\s*(.+)$/);
  if (cmp) {
    const val = parseSizeBytes(cmp[2]);
    if (val === null) return true;
    switch (cmp[1]) {
      case ">":
        return sizeBytes > val;
      case ">=":
        return sizeBytes >= val;
      case "<":
        return sizeBytes < val;
      case "<=":
        return sizeBytes <= val;
    }
  }
  return formatBytes(sizeBytes).toLowerCase().includes(raw.toLowerCase());
}

function matchDateFilter(mtimeMs: number, filter: string): boolean {
  const raw = filter.trim();
  if (!raw) return true;
  if (raw.includes("~")) {
    const [startRaw, endRaw] = raw.split("~").map((s) => s.trim().replace(/\//g, "-"));
    const key = formatDateKey(mtimeMs);
    if (startRaw && key < startRaw) return false;
    if (endRaw && key > (endRaw.length === 7 ? `${endRaw}-31` : endRaw.length === 4 ? `${endRaw}-12-31` : endRaw)) {
      return false;
    }
    return true;
  }
  const display = formatDateTime(mtimeMs);
  return (
    display.includes(raw) ||
    display.replace(/\//g, "-").includes(raw.replace(/\//g, "-"))
  );
}

function matchCountFilter(count: number, filter: string): boolean {
  const raw = filter.trim();
  if (!raw) return true;
  const cmp = raw.match(/^(>=|<=|>|<|=)?\s*(\d+)$/);
  if (!cmp) return String(count).includes(raw);
  const val = parseInt(cmp[2], 10);
  switch (cmp[1]) {
    case ">":
      return count > val;
    case ">=":
      return count >= val;
    case "<":
      return count < val;
    case "<=":
      return count <= val;
    default:
      return count === val;
  }
}

export function applyColumnFilters(
  hits: FileSearchHit[],
  filters: ColumnFilterState,
): FileSearchHit[] {
  const t = filters.title.trim().toLowerCase();
  const d = filters.dirPath.trim().toLowerCase();
  const m = filters.mtimeMs.trim();
  const s = filters.sizeBytes.trim();
  const f = filters.formatKind.trim().toLowerCase();
  const src = filters.sourceKind.trim().toLowerCase();
  const mc = filters.matchCount.trim();

  if (!t && !d && !m && !s && !f && !src && !mc) return hits;

  return hits.filter((h) => {
    if (t && !h.title.toLowerCase().includes(t)) return false;
    if (d && !h.dirPath.toLowerCase().includes(d)) return false;
    if (m && !matchDateFilter(h.mtimeMs, m)) return false;
    if (s && !matchSizeFilter(h.sizeBytes, s)) return false;
    if (f && !h.formatKind.toLowerCase().includes(f) && !h.formatVersion.toLowerCase().includes(f)) {
      return false;
    }
    if (src) {
      const label = sourceKindLabel(h.sourceKind);
      if (!label.includes(src) && !h.sourceKind.toLowerCase().includes(src)) {
        return false;
      }
    }
    if (mc && !matchCountFilter(h.matchCount, mc)) return false;
    return true;
  });
}

export function middleTruncatePath(path: string, maxLen = 42): string {
  if (path.length <= maxLen) return path;
  const head = Math.floor((maxLen - 1) * 0.42);
  const tail = maxLen - 1 - head;
  return `${path.slice(0, head)}…${path.slice(path.length - tail)}`;
}
