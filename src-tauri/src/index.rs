//! In-memory song index and search.

use crate::{pro, rtf, text};
use rayon::prelude::*;
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy)]
pub struct BuildOptions {
    pub fold: bool,
    pub skip_empty: bool,
}

pub struct Slide {
    pub label: String,
    pub text: String,
    norm: String,
}

pub struct Song {
    pub id: usize,
    pub title: String,
    pub category: String,
    pub path: PathBuf,
    pub uuid: Option<String>,
    pub slides: Vec<Slide>,
    title_norm: String,
}

/// A distinct normalised word from the library, used to correct typos in queries.
struct VocabWord {
    s: String,
    chars: Vec<char>,
    freq: u32,
}

pub struct Index {
    pub songs: Vec<Song>,
    vocab: Vec<VocabWord>,
    /// Categories with their song counts, largest first.
    pub categories: Vec<(String, usize)>,
    pub folders: Vec<(String, usize)>,
    pub files_scanned: usize,
    pub files_failed: usize,
    pub build_ms: f64,
    pub built_at: u64,
    fold: bool,
}

// ---------- response types ----------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IndexInfo {
    pub songs: usize,
    pub slides: usize,
    pub files_scanned: usize,
    pub files_failed: usize,
    pub build_ms: f64,
    pub built_at: u64,
    pub folders: Vec<FolderInfo>,
    pub categories: Vec<CategoryCount>,
}

#[derive(Serialize, Clone)]
pub struct FolderInfo {
    pub path: String,
    pub files: usize,
}

#[derive(Serialize, Clone)]
pub struct CategoryCount {
    pub name: String,
    pub count: usize,
}

#[derive(Serialize)]
pub struct Snippet {
    pub label: String,
    pub text: String,
    pub ranges: Vec<(usize, usize)>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultItem {
    pub id: usize,
    pub title: String,
    pub category: String,
    pub path: String,
    pub snippet: Option<Snippet>,
    pub title_ranges: Vec<(usize, usize)>,
}

/// A query word that was replaced by a close match from the library.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Correction {
    pub from: String,
    pub to: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub corrections: Vec<Correction>,
    pub results: Vec<ResultItem>,
    pub counts: Vec<CategoryCount>,
    pub total: usize,
    pub shown: usize,
    pub elapsed_ms: f64,
}

#[derive(Serialize)]
pub struct SlideDetail {
    pub index: usize,
    pub label: String,
    pub text: String,
    pub ranges: Vec<(usize, usize)>,
    pub matched: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SongDetail {
    pub id: usize,
    pub title: String,
    pub category: String,
    pub uuid: Option<String>,
    pub path: String,
    pub slides: Vec<SlideDetail>,
}

// ---------- building ----------

struct Loaded {
    title: String,
    category: String,
    path: PathBuf,
    uuid: Option<String>,
    slides: Vec<(String, String)>,
}

fn load_file(path: &Path, root: &Path) -> Option<Loaded> {
    let bytes = std::fs::read(path).ok()?;
    let parsed = pro::parse(&bytes)?;
    let mut slides = Vec::new();
    for raw in parsed.slides {
        let mut parts: Vec<String> = Vec::new();
        for blob in &raw.rtfs {
            let t = rtf::to_text(blob);
            if !t.is_empty() && !parts.contains(&t) {
                parts.push(t);
            }
        }
        if !parts.is_empty() {
            slides.push((raw.label, parts.join("\n")));
        }
    }
    let title = parsed
        .name
        .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let category = path
        .strip_prefix(root)
        .ok()
        .filter(|rel| rel.components().count() > 1)
        .and_then(|rel| rel.components().next())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_else(|| "Uncategorised".to_string());
    Some(Loaded { title, category, path: path.to_path_buf(), uuid: parsed.uuid, slides })
}

fn is_pro_file(entry: &walkdir::DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    entry.file_type().is_file() && !name.starts_with("._") && name.to_lowercase().ends_with(".pro")
}

impl Index {
    pub fn build(folders: &[PathBuf], opts: BuildOptions) -> Index {
        let t = Instant::now();
        let mut jobs: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut folder_counts = Vec::new();
        for root in folders {
            let before = jobs.len();
            for e in WalkDir::new(root).into_iter().filter_map(|e| e.ok()).filter(is_pro_file) {
                jobs.push((root.clone(), e.path().to_path_buf()));
            }
            folder_counts.push((root.to_string_lossy().into_owned(), jobs.len() - before));
        }
        let files_scanned = jobs.len();
        let loaded: Vec<Option<Loaded>> = jobs.par_iter().map(|(root, p)| load_file(p, root)).collect();
        let files_failed = loaded.iter().filter(|l| l.is_none()).count();

        let mut items: Vec<Loaded> = loaded.into_iter().flatten().collect();
        if opts.skip_empty {
            items.retain(|l| !l.slides.is_empty());
        }
        items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));

        let songs: Vec<Song> = items
            .into_par_iter()
            .map(|l| Song {
                id: 0,
                title_norm: text::normalize(&l.title, opts.fold),
                title: l.title,
                category: l.category,
                path: l.path,
                uuid: l.uuid,
                slides: l
                    .slides
                    .into_iter()
                    .map(|(label, text_)| Slide { norm: text::normalize(&text_, opts.fold), label, text: text_ })
                    .collect(),
            })
            .collect();
        let songs: Vec<Song> = songs.into_iter().enumerate().map(|(i, mut s)| { s.id = i; s }).collect();

        let mut counts: HashMap<&str, usize> = HashMap::new();
        for s in &songs {
            *counts.entry(s.category.as_str()).or_default() += 1;
        }
        let mut categories: Vec<(String, usize)> = counts.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        categories.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let mut freq: HashMap<&str, u32> = HashMap::new();
        for s in &songs {
            for w in s.title_norm.split(' ').chain(s.slides.iter().flat_map(|sl| sl.norm.split(' '))) {
                if !w.is_empty() {
                    *freq.entry(w).or_default() += 1;
                }
            }
        }
        let vocab: Vec<VocabWord> = freq
            .into_iter()
            .map(|(w, f)| VocabWord { s: w.to_string(), chars: w.chars().collect(), freq: f })
            .collect();

        Index {
            songs,
            vocab,
            categories,
            folders: folder_counts,
            files_scanned,
            files_failed,
            build_ms: t.elapsed().as_secs_f64() * 1000.0,
            built_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            fold: opts.fold,
        }
    }

    pub fn info(&self) -> IndexInfo {
        IndexInfo {
            songs: self.songs.len(),
            slides: self.songs.iter().map(|s| s.slides.len()).sum(),
            files_scanned: self.files_scanned,
            files_failed: self.files_failed,
            build_ms: self.build_ms,
            built_at: self.built_at,
            folders: self.folders.iter().map(|(p, n)| FolderInfo { path: p.clone(), files: *n }).collect(),
            categories: self.categories.iter().map(|(n, c)| CategoryCount { name: n.clone(), count: *c }).collect(),
        }
    }

    fn plain_terms(&self, query: &str) -> Vec<String> {
        text::normalize(query, self.fold)
            .split(' ')
            .filter(|t| !t.is_empty())
            .map(String::from)
            .collect()
    }

    /// Normalised query terms, with typos replaced by close matches when `fuzzy` is on.
    /// Only words that appear nowhere in the library are corrected, so a correctly spelled
    /// word is never changed.
    pub fn resolve(&self, query: &str, fuzzy: bool) -> (Vec<String>, Vec<Correction>) {
        let mut terms = self.plain_terms(query);
        let mut corrections = Vec::new();
        if fuzzy {
            let last = terms.len().saturating_sub(1);
            for (i, t) in terms.iter_mut().enumerate() {
                if let Some(better) = self.correct(t, i == last) {
                    corrections.push(Correction { from: t.clone(), to: better.clone() });
                    *t = better;
                }
            }
        }
        (terms, corrections)
    }

    /// Best close match for `term`, or None if the term is fine as it is (or nothing is close).
    /// The last term is also matched as a prefix, because the user may still be typing it.
    fn correct(&self, term: &str, is_last: bool) -> Option<String> {
        let max = text::max_edits(term);
        if max == 0 || self.vocab.iter().any(|w| w.s.contains(term)) {
            return None;
        }
        let tc: Vec<char> = term.chars().collect();
        // Ranked by edit distance, then whole word over prefix, then how common the word is.
        let mut best: Option<((usize, bool, std::cmp::Reverse<u32>), String)> = None;
        let mut consider = |d: usize, prefix: bool, freq: u32, s: String| {
            let key = (d, prefix, std::cmp::Reverse(freq));
            if best.as_ref().map_or(true, |(k, _)| key < *k) {
                best = Some((key, s));
            }
        };
        for w in &self.vocab {
            if let Some(d) = text::edit_distance_bounded(&tc, &w.chars, max) {
                consider(d, false, w.freq, w.s.clone());
            }
            if is_last && w.chars.len() > tc.len() {
                for k in [tc.len().saturating_sub(1), tc.len(), tc.len() + 1] {
                    if k > 0 && k < w.chars.len() {
                        if let Some(d) = text::edit_distance_bounded(&tc, &w.chars[..k], max) {
                            consider(d, true, w.freq, w.chars[..k].iter().collect());
                        }
                    }
                }
            }
        }
        best.map(|(_, s)| s)
    }

    // ---------- searching ----------

    pub fn search(&self, query: &str, category: Option<&str>, limit: usize, fuzzy: bool) -> SearchResponse {
        let t = Instant::now();
        let (terms, corrections) = self.resolve(query, fuzzy);
        let phrase = terms.join(" ");

        let mut hits: Vec<(usize, i32, Option<usize>)> = self
            .songs
            .par_iter()
            .filter_map(|s| s.score(&terms, &phrase).map(|(sc, bs)| (s.id, sc, bs)))
            .collect();

        let mut count_map: HashMap<&str, usize> = HashMap::new();
        for (id, _, _) in &hits {
            *count_map.entry(self.songs[*id].category.as_str()).or_default() += 1;
        }
        let counts = self
            .categories
            .iter()
            .map(|(name, _)| CategoryCount { name: name.clone(), count: count_map.get(name.as_str()).copied().unwrap_or(0) })
            .collect();

        if let Some(cat) = category {
            hits.retain(|(id, _, _)| self.songs[*id].category == cat);
        }
        hits.sort_by(|a, b| {
            b.1.cmp(&a.1).then_with(|| self.songs[a.0].title_norm.cmp(&self.songs[b.0].title_norm))
        });
        let total = hits.len();
        hits.truncate(limit);

        let results = hits
            .into_iter()
            .map(|(id, _, best)| {
                let s = &self.songs[id];
                let slide = best.or(if s.slides.is_empty() { None } else { Some(0) });
                let snippet = slide.map(|i| {
                    let sl = &s.slides[i];
                    let flat: String = sl.text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
                    let ranges = if best.is_some() { text::highlight_ranges(&flat, &terms, self.fold) } else { Vec::new() };
                    let (text_, ranges) = crop(&flat, ranges, 120);
                    Snippet { label: sl.label.clone(), text: text_, ranges }
                });
                ResultItem {
                    id,
                    title: s.title.clone(),
                    category: s.category.clone(),
                    path: s.path.to_string_lossy().into_owned(),
                    snippet,
                    title_ranges: text::highlight_ranges(&s.title, &terms, self.fold),
                }
            })
            .collect::<Vec<_>>();

        SearchResponse {
            shown: results.len(),
            results,
            counts,
            total,
            corrections,
            elapsed_ms: t.elapsed().as_secs_f64() * 1000.0,
        }
    }

    pub fn detail(&self, id: usize, query: &str, fuzzy: bool) -> Option<SongDetail> {
        let s = self.songs.get(id)?;
        let (terms, _) = self.resolve(query, fuzzy);
        let phrase = terms.join(" ");
        let levels: Vec<u8> = s
            .slides
            .iter()
            .map(|sl| {
                if terms.is_empty() {
                    0
                } else if sl.norm.contains(&phrase) {
                    3
                } else if terms.iter().all(|t| sl.norm.contains(t.as_str())) {
                    2
                } else if terms.iter().any(|t| sl.norm.contains(t.as_str())) {
                    1
                } else {
                    0
                }
            })
            .collect();
        let max = levels.iter().copied().max().unwrap_or(0);
        let slides = s
            .slides
            .iter()
            .enumerate()
            .map(|(i, sl)| {
                let matched = max > 0 && levels[i] == max;
                SlideDetail {
                    index: i,
                    label: sl.label.clone(),
                    text: sl.text.clone(),
                    ranges: if matched { text::highlight_ranges(&sl.text, &terms, self.fold) } else { Vec::new() },
                    matched,
                }
            })
            .collect();
        Some(SongDetail {
            id,
            title: s.title.clone(),
            category: s.category.clone(),
            uuid: s.uuid.clone(),
            path: s.path.to_string_lossy().into_owned(),
            slides,
        })
    }
}

impl Song {
    /// Returns (score, best slide) if the song matches every term somewhere in its title or slides.
    fn score(&self, terms: &[String], phrase: &str) -> Option<(i32, Option<usize>)> {
        if terms.is_empty() {
            return Some((0, None));
        }
        let title_all = terms.iter().all(|t| self.title_norm.contains(t.as_str()));
        let title_phrase = phrase_hits(&self.title_norm, phrase);
        let mut covered = vec![false; terms.len()];
        let mut best: Option<(i32, usize)> = None;
        let mut slides_with_phrase = 0;
        for (i, sl) in self.slides.iter().enumerate() {
            let mut cnt = 0;
            for (k, t) in terms.iter().enumerate() {
                if sl.norm.contains(t.as_str()) {
                    cnt += 1;
                    covered[k] = true;
                }
            }
            if cnt == 0 {
                continue;
            }
            let hit = phrase_hits(&sl.norm, phrase);
            let sc = if hit.count > 0 {
                slides_with_phrase += 1;
                SLIDE_PHRASE + if hit.start_aligned { 300 } else { 0 } + if hit.end_aligned { 100 } else { 0 }
            } else if cnt == terms.len() {
                SLIDE_ALL + if in_order(&sl.norm, terms) { 200 } else { 0 }
            } else {
                cnt as i32 * 10
            };
            if best.map_or(true, |(b, _)| sc > b) {
                best = Some((sc, i));
            }
        }
        let all_covered = terms.iter().enumerate().all(|(k, t)| covered[k] || self.title_norm.contains(t.as_str()));
        if !all_covered {
            return None;
        }

        // Strict tiers, so that word order always outranks words merely being present:
        //   1. the phrase, in the order typed, in the title
        //   2. the phrase, in the order typed, in the lyrics
        //   3. every word in the title, in any order
        //   4. every word in one slide, in any order
        //   5. the words spread across the title and different slides
        let best_score = best.map_or(0, |(b, _)| b);
        let score = if title_phrase.count > 0 {
            10_000
                + if self.title_norm.starts_with(phrase) { 500 } else { 0 }
                + if title_phrase.start_aligned { 300 } else { 0 }
                + if title_phrase.end_aligned { 100 } else { 0 }
                + best_score / 100
        } else if best_score >= SLIDE_PHRASE {
            8_000 + (best_score - SLIDE_PHRASE) + slides_with_phrase.min(5) * 15
        } else if title_all {
            5_000 + if in_order(&self.title_norm, terms) { 300 } else { 0 }
        } else if best_score >= SLIDE_ALL {
            4_000 + (best_score - SLIDE_ALL)
        } else {
            1_000
        };
        Some((score, best.map(|(_, i)| i)))
    }
}

/// Per-slide score bases. Phrase hits always beat all-words-present hits.
const SLIDE_PHRASE: i32 = 2_000;
const SLIDE_ALL: i32 = 1_000;

struct PhraseHit {
    count: usize,
    /// Some occurrence begins at the start of a word (so "praise the fa" doesn't match "appraise the fa...").
    start_aligned: bool,
    /// Some occurrence ends at the end of a word.
    end_aligned: bool,
}

fn phrase_hits(norm: &str, phrase: &str) -> PhraseHit {
    let bytes = norm.as_bytes();
    let mut hit = PhraseHit { count: 0, start_aligned: false, end_aligned: false };
    for (i, _) in norm.match_indices(phrase) {
        hit.count += 1;
        hit.start_aligned |= i == 0 || bytes[i - 1] == b' ';
        let end = i + phrase.len();
        hit.end_aligned |= end == norm.len() || bytes[end] == b' ';
    }
    hit
}

/// True if the terms occur in `norm` in the order typed (not necessarily adjacent).
fn in_order(norm: &str, terms: &[String]) -> bool {
    let mut pos = 0;
    for t in terms {
        match norm[pos..].find(t.as_str()) {
            Some(i) => pos += i + t.len(),
            None => return false,
        }
    }
    true
}

/// Crop `text` to roughly `max` chars around the first highlight, adjusting ranges.
fn crop(text: &str, ranges: Vec<(usize, usize)>, max: usize) -> (String, Vec<(usize, usize)>) {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return (text.to_string(), ranges);
    }
    let first = ranges.first().map(|r| r.0).unwrap_or(0);
    let start = first.saturating_sub(30);
    let end = (start + max).min(chars.len());
    let prefix = usize::from(start > 0);
    let mut s = String::new();
    if start > 0 {
        s.push('…');
    }
    s.extend(&chars[start..end]);
    if end < chars.len() {
        s.push('…');
    }
    let shifted = ranges
        .into_iter()
        .filter(|r| r.1 > start && r.0 < end)
        .map(|r| (r.0.max(start) - start + prefix, r.1.min(end) - start + prefix))
        .collect();
    (s, shifted)
}
