export type SourceKind = "active" | "history" | "backup";
export type FormatKind = "v3" | "v2" | "unknown";
export type BlockKind =
  | "section"
  | "text"
  | "details"
  | "edge"
  | "url"
  | "latex"
  | "table_cell"
  | "readme"
  | "tag";

export interface IndexedFileMeta {
  path: string;
  dirPath: string;
  title: string;
  docId: string | null;
  formatVersion: string;
  formatKind: FormatKind;
  sourceKind: SourceKind;
  sizeBytes: number;
  mtimeMs: number;
  ctimeMs: number;
  entityCount: number;
  penStrokeCount: number;
  attachmentCount: number;
  textCharCount: number;
}

export interface SearchQuery {
  query: string;
  searchTarget: "all" | "title" | "content";
  caseSensitive: boolean;
  useRegex: boolean;
  includeHistory: boolean;
  includeBackup: boolean;
  includeTableCells: boolean;
  rootFilter: string | null;
  formatFilter: "all" | "v3" | "v2";
}

export interface FileSearchHit extends IndexedFileMeta {
  matchCount: number;
  titleMatchRanges: [number, number][];
  firstSnippet: string;
  matchedKinds: string[];
}

export interface SearchFilesResponse {
  hits: FileSearchHit[];
  totalFiles: number;
  totalMatches: number;
  elapsedMs: number;
  regexError: string | null;
}

export interface MatchOccurrence {
  occIndex: number;
  blockIndex: number;
  entityUuid: string | null;
  kind: BlockKind;
  sectionPath: string;
  label: string;
  startChar: number;
  endChar: number;
  snippetBefore: string;
  snippetMatch: string;
  snippetAfter: string;
  normalizedPos: number;
}

export interface PreviewBlock {
  blockIndex: number;
  entityUuid: string | null;
  kind: BlockKind;
  sectionPath: string;
  label: string;
  content: string;
  matchIndices: number[];
}

export interface SectionStat {
  sectionPath: string;
  count: number;
  firstOccIndex: number;
}

export interface KindStat {
  kind: BlockKind;
  count: number;
  firstOccIndex: number;
}

export interface FilePreviewResponse {
  file: IndexedFileMeta;
  blocks: PreviewBlock[];
  occurrences: MatchOccurrence[];
  sectionStats: SectionStat[];
  kindStats: KindStat[];
  elapsedMs: number;
}

export interface IndexStatus {
  indexing: boolean;
  totalFiles: number;
  activeFiles: number;
  historyFiles: number;
  backupFiles: number;
  indexedRoots: string[];
  lastIndexedMs: number;
  dataDir: string;
}

export interface ColumnFilterState {
  title: string;
  dirPath: string;
  mtimeMs: string;
  sizeBytes: string;
  formatKind: string;
  sourceKind: string;
  matchCount: string;
}

export type BottomTabId = "matches" | "info" | "stats";

export interface SearchTabState {
  id: string;
  query: SearchQuery;
  columnFilters: ColumnFilterState;
  selectedPath: string | null;
  activeOccIndex: number;
  bottomTab: BottomTabId;
  totalFiles: number;
  totalMatches: number;
}

export const EMPTY_COLUMN_FILTERS: ColumnFilterState = {
  title: "",
  dirPath: "",
  mtimeMs: "",
  sizeBytes: "",
  formatKind: "",
  sourceKind: "",
  matchCount: "",
};

export function createDefaultTab(id: string, initialQuery = ""): SearchTabState {
  return {
    id,
    query: {
      query: initialQuery,
      searchTarget: "all",
      caseSensitive: false,
      useRegex: false,
      includeHistory: false,
      includeBackup: false,
      includeTableCells: true,
      rootFilter: null,
      formatFilter: "all",
    },
    columnFilters: { ...EMPTY_COLUMN_FILTERS },
    selectedPath: null,
    activeOccIndex: 0,
    bottomTab: "matches",
    totalFiles: 0,
    totalMatches: 0,
  };
}
