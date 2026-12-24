use crate::models::{
    BlockKind, FilePreviewResponse, FileSearchHit, FormatKind, IndexedFileMeta, KindStat,
    MatchOccurrence, PreviewBlock, SearchFilesResponse, SearchQuery, SectionStat, SourceKind,
};
use rayon::prelude::*;
use regex::{Regex, RegexBuilder};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct CachedBlock {
    #[allow(dead_code)]
    pub block_order: i64,
    pub entity_uuid: Option<String>,
    pub kind: BlockKind,
    pub section_path: String,
    pub label: String,
    pub content: String,
    pub content_lower: String,
}

#[derive(Debug, Clone)]
pub struct IndexedFileEntry {
    pub meta: IndexedFileMeta,
    pub title_lower: String,
    pub dir_lower: String,
    pub blocks: Vec<CachedBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TermScope {
    Default,
    Title,
    Path,
    Content,
}

#[derive(Debug, Clone)]
struct QueryTerm {
    raw: String,
    lower: String,
    negated: bool,
    scope: TermScope,
}

#[derive(Debug, Clone)]
enum CompiledQuery {
    Empty,
    Regex(Regex),
    Structured { branches: Vec<Vec<QueryTerm>> },
}

fn tokenize_branch(input: &str) -> Vec<QueryTerm> {
    let mut terms = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let mut negated = false;
        if chars[i] == '-' && i + 1 < chars.len() && !chars[i + 1].is_whitespace() {
            negated = true;
            i += 1;
        }
        let mut token = String::new();
        if i < chars.len() && chars[i] == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                token.push(chars[i]);
                i += 1;
            }
            if i < chars.len() && chars[i] == '"' {
                i += 1;
            }
        } else {
            while i < chars.len() && !chars[i].is_whitespace() {
                token.push(chars[i]);
                i += 1;
            }
        }
        if token.is_empty() {
            continue;
        }
        let mut scope = TermScope::Default;
        let mut value = token.as_str();
        let lower_tok = token.to_lowercase();
        if lower_tok.starts_with("title:") && token.len() > 6 {
            scope = TermScope::Title;
            value = &token[6..];
        } else if lower_tok.starts_with("path:") && token.len() > 5 {
            scope = TermScope::Path;
            value = &token[5..];
        } else if lower_tok.starts_with("content:") && token.len() > 8 {
            scope = TermScope::Content;
            value = &token[8..];
        }
        let value = value.trim_matches('"');
        if !value.is_empty() {
            terms.push(QueryTerm {
                raw: value.to_string(),
                lower: value.to_lowercase(),
                negated,
                scope,
            });
        }
    }
    terms
}

fn split_or_branches(input: &str) -> Vec<&str> {
    let mut branches = Vec::new();
    let mut in_quotes = false;
    let mut start = 0;
    for (idx, ch) in input.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == '|' && !in_quotes {
            let part = input[start..idx].trim();
            if !part.is_empty() {
                branches.push(part);
            }
            start = idx + 1;
        }
    }
    let tail = input[start..].trim();
    if !tail.is_empty() {
        branches.push(tail);
    }
    branches
}

fn compile_query(query: &SearchQuery) -> Result<CompiledQuery, String> {
    let trimmed = query.query.trim();
    if trimmed.is_empty() {
        return Ok(CompiledQuery::Empty);
    }
    if query.use_regex {
        let re = RegexBuilder::new(trimmed)
            .case_insensitive(!query.case_sensitive)
            .build()
            .map_err(|e| e.to_string())?;
        return Ok(CompiledQuery::Regex(re));
    }
    let branches: Vec<Vec<QueryTerm>> = split_or_branches(trimmed)
        .into_iter()
        .map(tokenize_branch)
        .filter(|t| !t.is_empty())
        .collect();
    if branches.is_empty() {
        return Ok(CompiledQuery::Empty);
    }
    Ok(CompiledQuery::Structured { branches })
}

fn byte_to_utf16_offset(s: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(s.len());
    s[..clamped].encode_utf16().count()
}

/// 在原文本与预小写文本中查找所有匹配区间（返回原文本字节区间 `[start, end)`）。
fn find_literal_byte_ranges(
    text: &str,
    text_lower: &str,
    needle_raw: &str,
    needle_lower: &str,
    case_sensitive: bool,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if needle_raw.is_empty() {
        return out;
    }
    if case_sensitive {
        let mut from = 0;
        while let Some(pos) = text[from..].find(needle_raw) {
            let start = from + pos;
            let end = start + needle_raw.len();
            out.push((start, end));
            from = end;
        }
        return out;
    }

    // 快速路径：若原文本与小写文本等长（绝大部分中文/英文），可直接映射字节偏移；否则逐字符安全匹配。
    if text.len() == text_lower.len() {
        let mut from = 0;
        while let Some(pos) = text_lower[from..].find(needle_lower) {
            let start = from + pos;
            let end = start + needle_lower.len();
            if text.is_char_boundary(start) && text.is_char_boundary(end) {
                out.push((start, end));
                from = end;
            } else {
                break;
            }
        }
        return out;
    }

    // 兜底：处理土耳其语 I / ẞ 等大小写变长 Unicode 字符
    let needle_chars: Vec<char> = needle_lower.chars().collect();
    let text_chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < text_chars.len() {
        let mut matched = true;
        let mut j = 0;
        let mut cur = i;
        while j < needle_chars.len() {
            if cur >= text_chars.len() {
                matched = false;
                break;
            }
            let lc: Vec<char> = text_chars[cur].1.to_lowercase().collect();
            if lc.len() == 1 && lc[0] == needle_chars[j] {
                j += 1;
                cur += 1;
            } else {
                matched = false;
                break;
            }
        }
        if matched && cur > i {
            let start = text_chars[i].0;
            let end = if cur < text_chars.len() {
                text_chars[cur].0
            } else {
                text.len()
            };
            out.push((start, end));
            i = cur;
        } else {
            i += 1;
        }
    }
    out
}

fn find_regex_byte_ranges(text: &str, re: &Regex) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for m in re.find_iter(text) {
        if m.start() < m.end() {
            out.push((m.start(), m.end()));
        }
    }
    out
}

fn merge_byte_ranges(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    if ranges.len() <= 1 {
        return ranges;
    }
    ranges.sort_by_key(|r| (r.0, r.1));
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (s, e) in ranges {
        if let Some(last) = merged.last_mut() {
            if s <= last.1 {
                if e > last.1 {
                    last.1 = e;
                }
                continue;
            }
        }
        merged.push((s, e));
    }
    merged
}

fn contains_term(
    text: &str,
    text_lower: &str,
    term: &QueryTerm,
    case_sensitive: bool,
) -> bool {
    if case_sensitive {
        text.contains(&term.raw)
    } else if text.len() == text_lower.len() {
        text_lower.contains(&term.lower)
    } else {
        !find_literal_byte_ranges(text, text_lower, &term.raw, &term.lower, false).is_empty()
    }
}

fn file_passes_basic_filters(entry: &IndexedFileEntry, query: &SearchQuery) -> bool {
    match entry.meta.source_kind {
        SourceKind::History if !query.include_history => return false,
        SourceKind::Backup if !query.include_backup => return false,
        _ => {}
    }
    match query.format_filter.as_str() {
        "v3" if entry.meta.format_kind != FormatKind::V3 => return false,
        "v2" if entry.meta.format_kind != FormatKind::V2 => return false,
        _ => {}
    }
    if let Some(root) = query.root_filter.as_deref() {
        let root_trim = root.trim();
        if !root_trim.is_empty() {
            let norm_root = root_trim.replace('/', "\\").to_lowercase();
            let norm_path = entry.meta.path.replace('/', "\\").to_lowercase();
            if !norm_path.starts_with(&norm_root) {
                return false;
            }
        }
    }
    true
}

fn block_allowed(block: &CachedBlock, query: &SearchQuery) -> bool {
    if !query.include_table_cells && block.kind == BlockKind::TableCell {
        return false;
    }
    true
}

fn collect_title_ranges(
    entry: &IndexedFileEntry,
    compiled: &CompiledQuery,
    query: &SearchQuery,
) -> Vec<[usize; 2]> {
    if query.search_target == "content" {
        return Vec::new();
    }
    let byte_ranges = match compiled {
        CompiledQuery::Empty => return Vec::new(),
        CompiledQuery::Regex(re) => find_regex_byte_ranges(&entry.meta.title, re),
        CompiledQuery::Structured { branches } => {
            let mut all = Vec::new();
            for branch in branches {
                for term in branch {
                    if term.negated {
                        continue;
                    }
                    if matches!(term.scope, TermScope::Default | TermScope::Title) {
                        all.extend(find_literal_byte_ranges(
                            &entry.meta.title,
                            &entry.title_lower,
                            &term.raw,
                            &term.lower,
                            query.case_sensitive,
                        ));
                    }
                }
            }
            merge_byte_ranges(all)
        }
    };
    byte_ranges
        .into_iter()
        .map(|(s, e)| {
            [
                byte_to_utf16_offset(&entry.meta.title, s),
                byte_to_utf16_offset(&entry.meta.title, e),
            ]
        })
        .collect()
}

fn collect_block_byte_ranges(
    block: &CachedBlock,
    compiled: &CompiledQuery,
    query: &SearchQuery,
) -> Vec<(usize, usize)> {
    if query.search_target == "title" {
        return Vec::new();
    }
    match compiled {
        CompiledQuery::Empty => Vec::new(),
        CompiledQuery::Regex(re) => find_regex_byte_ranges(&block.content, re),
        CompiledQuery::Structured { branches } => {
            let mut all = Vec::new();
            for branch in branches {
                for term in branch {
                    if term.negated {
                        continue;
                    }
                    if matches!(term.scope, TermScope::Default | TermScope::Content) {
                        all.extend(find_literal_byte_ranges(
                            &block.content,
                            &block.content_lower,
                            &term.raw,
                            &term.lower,
                            query.case_sensitive,
                        ));
                    }
                }
            }
            merge_byte_ranges(all)
        }
    }
}

fn entry_matches_structured_branch(
    entry: &IndexedFileEntry,
    branch: &[QueryTerm],
    query: &SearchQuery,
) -> bool {
    let target = query.search_target.as_str();
    for term in branch {
        let hit = match term.scope {
            TermScope::Title => {
                contains_term(&entry.meta.title, &entry.title_lower, term, query.case_sensitive)
            }
            TermScope::Path => {
                contains_term(&entry.meta.dir_path, &entry.dir_lower, term, query.case_sensitive)
                    || contains_term(&entry.meta.title, &entry.title_lower, term, query.case_sensitive)
            }
            TermScope::Content => entry.blocks.iter().any(|b| {
                block_allowed(b, query)
                    && contains_term(&b.content, &b.content_lower, term, query.case_sensitive)
            }),
            TermScope::Default => {
                let in_title = target != "content"
                    && contains_term(&entry.meta.title, &entry.title_lower, term, query.case_sensitive);
                let in_content = !in_title
                    && target != "title"
                    && entry.blocks.iter().any(|b| {
                        block_allowed(b, query)
                            && contains_term(&b.content, &b.content_lower, term, query.case_sensitive)
                    });
                in_title || in_content
            }
        };
        if term.negated {
            if hit {
                return false;
            }
        } else if !hit {
            return false;
        }
    }
    true
}

fn build_snippet_parts(text: &str, start_byte: usize, end_byte: usize, radius_chars: usize) -> (String, String, String) {
    let before_slice = &text[..start_byte];
    let match_slice = &text[start_byte..end_byte];
    let after_slice = &text[end_byte..];

    let before_chars: Vec<char> = before_slice.chars().collect();
    let before = if before_chars.len() > radius_chars {
        let tail: String = before_chars[before_chars.len() - radius_chars..].iter().collect();
        format!("…{}", tail.replace('\n', " "))
    } else {
        before_slice.replace('\n', " ")
    };

    let after_chars: Vec<char> = after_slice.chars().collect();
    let after = if after_chars.len() > radius_chars {
        let head: String = after_chars[..radius_chars].iter().collect();
        format!("{}…", head.replace('\n', " "))
    } else {
        after_slice.replace('\n', " ")
    };

    (before, match_slice.replace('\n', " "), after)
}

pub fn search_files(entries: &[IndexedFileEntry], query: &SearchQuery) -> SearchFilesResponse {
    let start = Instant::now();
    let compiled = match compile_query(query) {
        Ok(c) => c,
        Err(err) => {
            return SearchFilesResponse {
                hits: Vec::new(),
                total_files: 0,
                total_matches: 0,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                regex_error: Some(err),
            };
        }
    };

    let mut hits: Vec<FileSearchHit> = entries
        .par_iter()
        .filter(|e| file_passes_basic_filters(e, query))
        .filter_map(|e| match &compiled {
            CompiledQuery::Empty => Some(FileSearchHit {
                file: e.meta.clone(),
                match_count: 0,
                title_match_ranges: Vec::new(),
                first_snippet: e
                    .blocks
                    .iter()
                    .find(|b| block_allowed(b, query))
                    .map(|b| b.content.chars().take(60).collect::<String>().replace('\n', " "))
                    .unwrap_or_default(),
                matched_kinds: Vec::new(),
            }),
            CompiledQuery::Structured { branches } => {
                if !branches
                    .iter()
                    .any(|branch| entry_matches_structured_branch(e, branch, query))
                {
                    return None;
                }
                let title_ranges = collect_title_ranges(e, &compiled, query);
                let mut content_matches = 0usize;
                let mut first_snippet = String::new();
                let mut kind_set: HashSet<&'static str> = HashSet::new();
                if !title_ranges.is_empty() {
                    kind_set.insert("title");
                }
                if query.search_target != "title" {
                    for b in &e.blocks {
                        if !block_allowed(b, query) {
                            continue;
                        }
                        let br = collect_block_byte_ranges(b, &compiled, query);
                        if !br.is_empty() {
                            content_matches += br.len();
                            kind_set.insert(b.kind.as_str());
                            if first_snippet.is_empty() {
                                let (bef, m, aft) = build_snippet_parts(&b.content, br[0].0, br[0].1, 24);
                                first_snippet = format!("{bef}{m}{aft}");
                            }
                        }
                    }
                }
                let total = title_ranges.len() + content_matches;
                if total == 0 && !branches.iter().any(|br| br.iter().all(|t| t.negated || t.scope == TermScope::Path)) {
                    // 纯 path: 或纯否定分支可能没有标题/正文高亮区间，依然放行
                    return Some(FileSearchHit {
                        file: e.meta.clone(),
                        match_count: 0,
                        title_match_ranges: title_ranges,
                        first_snippet,
                        matched_kinds: kind_set.into_iter().map(|s| s.to_string()).collect(),
                    });
                }
                Some(FileSearchHit {
                    file: e.meta.clone(),
                    match_count: total,
                    title_match_ranges: title_ranges,
                    first_snippet,
                    matched_kinds: kind_set.into_iter().map(|s| s.to_string()).collect(),
                })
            }
            CompiledQuery::Regex(re) => {
                let title_ranges = if query.search_target != "content" {
                    find_regex_byte_ranges(&e.meta.title, re)
                        .into_iter()
                        .map(|(s, en)| {
                            [
                                byte_to_utf16_offset(&e.meta.title, s),
                                byte_to_utf16_offset(&e.meta.title, en),
                            ]
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let mut content_matches = 0usize;
                let mut first_snippet = String::new();
                let mut kind_set: HashSet<&'static str> = HashSet::new();
                if !title_ranges.is_empty() {
                    kind_set.insert("title");
                }
                if query.search_target != "title" {
                    for b in &e.blocks {
                        if !block_allowed(b, query) {
                            continue;
                        }
                        let br = find_regex_byte_ranges(&b.content, re);
                        if !br.is_empty() {
                            content_matches += br.len();
                            kind_set.insert(b.kind.as_str());
                            if first_snippet.is_empty() {
                                let (bef, m, aft) = build_snippet_parts(&b.content, br[0].0, br[0].1, 24);
                                first_snippet = format!("{bef}{m}{aft}");
                            }
                        }
                    }
                }
                let total = title_ranges.len() + content_matches;
                if total == 0 {
                    return None;
                }
                Some(FileSearchHit {
                    file: e.meta.clone(),
                    match_count: total,
                    title_match_ranges: title_ranges,
                    first_snippet,
                    matched_kinds: kind_set.into_iter().map(|s| s.to_string()).collect(),
                })
            }
        })
        .collect();

    if matches!(compiled, CompiledQuery::Empty) {
        hits.sort_by(|a, b| b.file.mtime_ms.cmp(&a.file.mtime_ms));
    } else {
        hits.sort_by(|a, b| {
            b.match_count
                .cmp(&a.match_count)
                .then_with(|| b.file.mtime_ms.cmp(&a.file.mtime_ms))
        });
    }

    let total_files = hits.len();
    let total_matches = hits.iter().map(|h| h.match_count).sum();

    SearchFilesResponse {
        hits,
        total_files,
        total_matches,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        regex_error: None,
    }
}

pub fn build_file_preview(entry: &IndexedFileEntry, query: &SearchQuery) -> Result<FilePreviewResponse, String> {
    let start = Instant::now();
    let compiled = compile_query(query)?;

    let visible_blocks: Vec<&CachedBlock> = entry
        .blocks
        .iter()
        .filter(|b| block_allowed(b, query))
        .collect();

    // 预计算每个块在全文中的字符权重，用于右侧刻度尺归一化定位
    let total_chars: usize = visible_blocks
        .iter()
        .map(|b| b.content.encode_utf16().count() + 24)
        .sum::<usize>()
        .max(1);

    let mut preview_blocks: Vec<PreviewBlock> = Vec::with_capacity(visible_blocks.len());
    let mut occurrences: Vec<MatchOccurrence> = Vec::new();
    let mut section_stats_map: HashMap<String, (usize, usize)> = HashMap::new();
    let mut section_order: Vec<String> = Vec::new();
    let mut kind_stats_map: HashMap<BlockKind, (usize, usize)> = HashMap::new();
    let mut kind_order: Vec<BlockKind> = Vec::new();

    let mut cursor_chars: usize = 0;

    for (block_idx, b) in visible_blocks.iter().enumerate() {
        let byte_ranges = if matches!(compiled, CompiledQuery::Empty) {
            Vec::new()
        } else {
            collect_block_byte_ranges(b, &compiled, query)
        };

        let mut match_indices = Vec::with_capacity(byte_ranges.len());
        for (sb, eb) in byte_ranges {
            let start_u16 = byte_to_utf16_offset(&b.content, sb);
            let end_u16 = byte_to_utf16_offset(&b.content, eb);
            let (snippet_before, snippet_match, snippet_after) =
                build_snippet_parts(&b.content, sb, eb, 34);
            let occ_index = occurrences.len();
            let normalized_pos = ((cursor_chars + start_u16) as f64 / total_chars as f64).clamp(0.0, 1.0);

            let sec_key = if b.section_path.is_empty() {
                "顶层画布".to_string()
            } else {
                b.section_path.clone()
            };
            if let Some(stat) = section_stats_map.get_mut(&sec_key) {
                stat.0 += 1;
            } else {
                section_order.push(sec_key.clone());
                section_stats_map.insert(sec_key, (1, occ_index));
            }

            if let Some(stat) = kind_stats_map.get_mut(&b.kind) {
                stat.0 += 1;
            } else {
                kind_order.push(b.kind);
                kind_stats_map.insert(b.kind, (1, occ_index));
            }

            occurrences.push(MatchOccurrence {
                occ_index,
                block_index: block_idx,
                entity_uuid: b.entity_uuid.clone(),
                kind: b.kind,
                section_path: b.section_path.clone(),
                label: b.label.clone(),
                start_char: start_u16,
                end_char: end_u16,
                snippet_before,
                snippet_match,
                snippet_after,
                normalized_pos,
            });
            match_indices.push(occ_index);
        }

        cursor_chars += b.content.encode_utf16().count() + 24;

        preview_blocks.push(PreviewBlock {
            block_index: block_idx,
            entity_uuid: b.entity_uuid.clone(),
            kind: b.kind,
            section_path: b.section_path.clone(),
            label: b.label.clone(),
            content: b.content.clone(),
            match_indices,
        });
    }

    let section_stats: Vec<SectionStat> = section_order
        .into_iter()
        .filter_map(|k| {
            section_stats_map.get(&k).map(|&(count, first_occ_index)| SectionStat {
                section_path: k,
                count,
                first_occ_index,
            })
        })
        .collect();

    let kind_stats: Vec<KindStat> = kind_order
        .into_iter()
        .filter_map(|k| {
            kind_stats_map.get(&k).map(|&(count, first_occ_index)| KindStat {
                kind: k,
                count,
                first_occ_index,
            })
        })
        .collect();

    Ok(FilePreviewResponse {
        file: entry.meta.clone(),
        blocks: preview_blocks,
        occurrences,
        section_stats,
        kind_stats,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}
