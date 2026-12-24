import { invoke } from "@tauri-apps/api/core";
import type {
  FilePreviewResponse,
  IndexStatus,
  SearchFilesResponse,
  SearchQuery,
} from "./types";

export const api = {
  getIndexStatus: () => invoke<IndexStatus>("get_index_status"),
  getRoots: () => invoke<string[]>("get_roots"),
  setRoots: (roots: string[]) => invoke<IndexStatus>("set_roots", { roots }),
  triggerReindex: (full: boolean) => invoke<IndexStatus>("trigger_reindex", { full }),
  checkLiveUpdates: () => invoke<boolean>("check_live_updates"),
  searchFiles: (query: SearchQuery) =>
    invoke<SearchFilesResponse>("search_files_cmd", { query }),
  getFilePreview: (path: string, query: SearchQuery) =>
    invoke<FilePreviewResponse>("get_file_preview", { path, query }),
  openNewWindow: (initialQuery?: string) =>
    invoke<string>("open_new_window", { initialQuery: initialQuery ?? null }),
  openInFluxGraph: (path: string, targetUuid?: string | null, docId?: string | null) =>
    invoke<string>("open_in_flux_graph", {
      path,
      targetUuid: targetUuid ?? null,
      docId: docId ?? null,
    }),
  buildFluxGraphLink: (path: string, targetUuid?: string | null, docId?: string | null) =>
    invoke<string>("build_flux_graph_link", {
      path,
      targetUuid: targetUuid ?? null,
      docId: docId ?? null,
    }),
  revealInExplorer: (path: string) => invoke<void>("reveal_in_explorer", { path }),
};
