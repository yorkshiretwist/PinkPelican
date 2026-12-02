//! Text normalisation and match highlighting.

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

fn push_norm(c: char, ci: usize, out: &mut Vec<char>, map: &mut Vec<usize>) {
    for l in c.to_lowercase() {
        if l.is_alphanumeric() {
            out.push(l);
            map.push(ci);
        } else if out.last().is_some_and(|&p| p != ' ') {
            out.push(' ');
            map.push(ci);
        }
    }
}

/// Lowercase, optionally strip accents, drop apostrophes, and collapse everything that is not a
/// letter or digit into single spaces. `map[k]` is the char index in `s` that produced `out[k]`.
pub fn normalize_map(s: &str, fold: bool) -> (Vec<char>, Vec<usize>) {
    let mut out = Vec::with_capacity(s.len());
    let mut map = Vec::with_capacity(s.len());
    for (ci, ch) in s.chars().enumerate() {
        if matches!(ch, '\'' | '’' | '‘' | 'ʼ' | '`') {
            continue;
        }
        if fold {
            for d in std::iter::once(ch).nfd() {
                if !is_combining_mark(d) {
                    push_norm(d, ci, &mut out, &mut map);
                }
            }
        } else {
            push_norm(ch, ci, &mut out, &mut map);
        }
    }
    while out.last() == Some(&' ') {
        out.pop();
        map.pop();
    }
    (out, map)
}

pub fn normalize(s: &str, fold: bool) -> String {
    normalize_map(s, fold).0.into_iter().collect()
}

fn find_all(hay: &[char], needle: &[char]) -> Vec<usize> {
    let mut v = Vec::new();
    if needle.is_empty() || needle.len() > hay.len() {
        return v;
    }
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()] == *needle {
            v.push(i);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    v
}

/// How many edits a query word of `len` chars may be off by: none for very short words and
/// anything containing a digit (so "John 3" never matches "John 4"), one for medium, two for long.
pub fn max_edits(term: &str) -> usize {
    let len = term.chars().count();
    if len < 4 || term.chars().any(|c| c.is_ascii_digit()) {
        0
    } else if len < 8 {
        1
    } else {
        2
    }
}

/// Damerau-Levenshtein distance (optimal string alignment: insert, delete, substitute, and swap
/// two adjacent chars each cost 1). Returns None as soon as the distance must exceed `max`.
pub fn edit_distance_bounded(a: &[char], b: &[char], max: usize) -> Option<usize> {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > max {
        return None;
    }
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            row_min = row_min.min(v);
        }
        if row_min > max {
            return None;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    (prev[m] <= max).then_some(prev[m])
}

/// Char ranges (start, end exclusive) in `text` to highlight: the whole phrase if present,
/// otherwise each individual term.
pub fn highlight_ranges(text: &str, terms: &[String], fold: bool) -> Vec<(usize, usize)> {
    if terms.is_empty() {
        return Vec::new();
    }
    let (norm, map) = normalize_map(text, fold);
    let phrase: Vec<char> = terms.join(" ").chars().collect();
    let mut hits: Vec<(usize, usize)> = find_all(&norm, &phrase).into_iter().map(|s| (s, s + phrase.len())).collect();
    if hits.is_empty() {
        for t in terms {
            let tc: Vec<char> = t.chars().collect();
            hits.extend(find_all(&norm, &tc).into_iter().map(|s| (s, s + tc.len())));
        }
    }
    hits.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (s, e) in hits {
        let (os, oe) = (map[s], map[e - 1] + 1);
        match out.last_mut() {
            Some(last) if os <= last.1 => last.1 = last.1.max(oe),
            _ => out.push((os, oe)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_case_accents_and_punctuation() {
        assert_eq!(normalize("You're  Rich—in Café!", true), "youre rich in cafe");
        assert_eq!(normalize("Café", false), "café");
    }

    fn dist(a: &str, b: &str, max: usize) -> Option<usize> {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        edit_distance_bounded(&a, &b, max)
    }

    #[test]
    fn edit_distance_counts_swaps_as_one() {
        assert_eq!(dist("hallelujha", "hallelujah", 2), Some(1)); // swap
        assert_eq!(dist("amzing", "amazing", 2), Some(1)); // missing letter
        assert_eq!(dist("grase", "grace", 2), Some(1)); // substitution
        assert_eq!(dist("grace", "grace", 2), Some(0));
        assert_eq!(dist("lord", "lore", 1), Some(1));
        assert_eq!(dist("lord", "praise", 1), None);
        assert_eq!(dist("abcdefgh", "abcdef", 1), None); // too far apart
    }

    #[test]
    fn edit_budget_by_length() {
        assert_eq!(max_edits("the"), 0);
        assert_eq!(max_edits("lord"), 1);
        assert_eq!(max_edits("hallelujah"), 2);
        assert_eq!(max_edits("john3"), 0);
    }

    #[test]
    fn highlights_phrase_in_original_text() {
        let t = "You're rich in love and You're slow\nto anger";
        let r = highlight_ranges(t, &["slow".into(), "to".into(), "anger".into()], true);
        let chars: Vec<char> = t.chars().collect();
        assert_eq!(r.len(), 1);
        let s: String = chars[r[0].0..r[0].1].iter().collect();
        assert_eq!(s, "slow\nto anger");
    }
}
