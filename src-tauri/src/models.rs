use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Active,
    History,
    Backup,
}

impl SourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SourceKind::Active => "active",
            SourceKind::History => "history",
            SourceKind::Backup => "backup",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "history" => SourceKind::History,
            "backup" => SourceKind::Backup,
            _ => SourceKind::Active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatKind {
    V3,
    V2,
    Unknown,
}

impl FormatKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            FormatKind::V3 => "v3",
            FormatKind::V2 => "v2",
            FormatKind::Unknown => "unknown",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "v3" => FormatKind::V3,
            "v2" => FormatKind::V2,
            _ => FormatKind::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Section,
    Text,
    Details,
    Edge,
    Url,
    Latex,
    TableCell,
    Readme,
    Tag,
}

impl BlockKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            BlockKind::Section => "section",
            BlockKind::Text => "text",
            BlockKind::Details => "details",
            BlockKind::Edge => "edge",
            BlockKind::Url => "url",
            BlockKind::Latex => "latex",
            BlockKind::TableCell => "table_cell",
            BlockKind::Readme => "readme",
            BlockKind::Tag => "tag",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "section" => BlockKind::Section,
            "details" => BlockKind::Details,
            "edge" => BlockKind::Edge,
            "url" => BlockKind::Url,
            "latex" => BlockKind::Latex,
            "table_cell" => BlockKind::TableCell,
            "readme" => BlockKind::Readme,
            "tag" => BlockKind::Tag,
            _ => BlockKind::Text,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedBlock {
    pub block_order: i64,
    pub entity_uuid: Option<String>,
    pub kind: BlockKind,
    pub section_path: String,
    pub label: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedFileMeta {
    pub path: String,
    pub dir_path: String,
    pub title: String,
    pub doc_id: Option<String>,
    pub format_version: String,
    pub format_kind: FormatKind,
    pub source_kind: SourceKind,
    pub size_bytes: u64,
    pub mtime_ms: i64,
    pub ctime_ms: i64,
    pub entity_count: i64,
    pub pen_stroke_count: i64,
    pub attachment_count: i64,
    pub text_char_count: i64,
}

#[derive(Debug, Clone)]
pub struct ParsedPrgFile {
    pub meta: IndexedFileMeta,
    pub blocks: Vec<ParsedBlock>,
}

fn default_search_target() -> String {
    "all".to_string()
}

fn default_format_filter() -> String {
    "all".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_search_target")]
    pub search_target: String,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub use_regex: bool,
    #[serde(default)]
    pub include_history: bool,
    #[serde(default)]
    pub include_backup: bool,
    #[serde(default = "default_true")]
    pub include_table_cells: bool,
    #[serde(default)]
    pub root_filter: Option<String>,
    #[serde(default = "default_format_filter")]
    pub format_filter: String,
}

fn default_true() -> bool {
    true
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            query: String::new(),
            search_target: "all".to_string(),
            case_sensitive: false,
            use_regex: false,
            include_history: false,
            include_backup: false,
            include_table_cells: true,
            root_filter: None,
            format_filter: "all".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSearchHit {
    #[serde(flatten)]
    pub file: IndexedFileMeta,
    pub match_count: usize,
    pub title_match_ranges: Vec<[usize; 2]>,
    pub first_snippet: String,
    pub matched_kinds: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchFilesResponse {
    pub hits: Vec<FileSearchHit>,
    pub total_files: usize,
    pub total_matches: usize,
    pub elapsed_ms: f64,
    pub regex_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchOccurrence {
    pub occ_index: usize,
    pub block_index: usize,
    pub entity_uuid: Option<String>,
    pub kind: BlockKind,
    pub section_path: String,
    pub label: String,
    pub start_char: usize,
    pub end_char: usize,
    pub snippet_before: String,
    pub snippet_match: String,
    pub snippet_after: String,
    pub normalized_pos: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewBlock {
    pub block_index: usize,
    pub entity_uuid: Option<String>,
    pub kind: BlockKind,
    pub section_path: String,
    pub label: String,
    pub content: String,
    pub match_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionStat {
    pub section_path: String,
    pub count: usize,
    pub first_occ_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KindStat {
    pub kind: BlockKind,
    pub count: usize,
    pub first_occ_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreviewResponse {
    pub file: IndexedFileMeta,
    pub blocks: Vec<PreviewBlock>,
    pub occurrences: Vec<MatchOccurrence>,
    pub section_stats: Vec<SectionStat>,
    pub kind_stats: Vec<KindStat>,
    pub elapsed_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    pub indexing: bool,
    pub total_files: usize,
    pub active_files: usize,
    pub history_files: usize,
    pub backup_files: usize,
    pub indexed_roots: Vec<String>,
    pub last_indexed_ms: i64,
    pub data_dir: String,
}
