//! Ranking: matches with the words in the order typed must come first.
//! Runs against the real sample library; skipped if it isn't present.

use pinkpelican_lib::{
    index::{BuildOptions, Index},
    text::normalize,
};
use std::path::Path;
use std::sync::OnceLock;

fn index() -> Option<&'static Index> {
    static IDX: OnceLock<Option<Index>> = OnceLock::new();
    IDX.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../files/Libraries");
        dir.is_dir().then(|| Index::build(&[dir], BuildOptions { fold: true, skip_empty: true }))
    })
    .as_ref()
}

macro_rules! idx_or_skip {
    () => {
        match index() {
            Some(i) => i,
            None => {
                eprintln!("sample library not found; skipping");
                return;
            }
        }
    };
}

const QUERIES: &[&str] = &[
    "praise the fa",
    "praise the father",
    "bless the lord",
    "amazing grace",
    "the father",
    "holy holy",
    "lord have mercy",
    "love of god",
    "king of kings",
];

/// Where the exact phrase (in the order typed) occurs for a result.
#[derive(Debug, PartialEq, PartialOrd, Clone, Copy)]
enum Where {
    Title,      // best
    Lyrics,
    Nowhere,    // words present, but not as the typed phrase
}

fn where_phrase(idx: &Index, id: usize, phrase: &str) -> Where {
    let s = &idx.songs[id];
    if normalize(&s.title, true).contains(phrase) {
        Where::Title
    } else if s.slides.iter().any(|sl| normalize(&sl.text, true).contains(phrase)) {
        Where::Lyrics
    } else {
        Where::Nowhere
    }
}

fn rank(w: Where) -> u8 {
    match w {
        Where::Title => 0,
        Where::Lyrics => 1,
        Where::Nowhere => 2,
    }
}

#[test]
fn the_reported_case_praise_the_fa_puts_king_of_kings_first() {
    let idx = idx_or_skip!();
    let r = idx.search("praise the fa", None, 20, false);
    assert_eq!(r.results[0].title, "King Of Kings", "got {:?}", r.results.iter().take(5).map(|x| &x.title).collect::<Vec<_>>());
    // It is the only song with those words in that order.
    let in_order = r.results.iter().filter(|x| where_phrase(idx, x.id, "praise the fa") != Where::Nowhere).count();
    assert_eq!(in_order, 1);
}

#[test]
fn phrase_in_order_always_ranks_above_words_in_any_order() {
    let idx = idx_or_skip!();
    for q in QUERIES {
        let phrase = normalize(q, true);
        let r = idx.search(q, None, 2000, false);
        assert!(!r.results.is_empty(), "{q:?} found nothing");
        let ranks: Vec<u8> = r.results.iter().map(|x| rank(where_phrase(idx, x.id, &phrase))).collect();
        let mut sorted = ranks.clone();
        sorted.sort();
        assert_eq!(ranks, sorted, "{q:?}: results are not ordered title phrase, then lyric phrase, then the rest");
    }
}

#[test]
fn word_start_beats_mid_word_match() {
    let idx = idx_or_skip!();
    // "grace" at a word start should not be outranked by e.g. "disgrace" inside a word.
    let r = idx.search("grace", None, 300, false);
    let first_mid_word = r.results.iter().position(|x| {
        let s = &idx.songs[x.id];
        let t = normalize(&s.title, true);
        !t.split(' ').any(|w| w.starts_with("grace")) && !s.slides.iter().any(|sl| normalize(&sl.text, true).split(' ').any(|w| w.starts_with("grace")))
    });
    if let Some(p) = first_mid_word {
        let any_word_start_after = r.results[p..].iter().any(|x| normalize(&idx.songs[x.id].title, true).split(' ').any(|w| w.starts_with("grace")));
        assert!(!any_word_start_after, "a title with a word starting 'grace' ranked below a mid-word match");
    }
}

#[test]
fn single_word_and_empty_queries_still_work() {
    let idx = idx_or_skip!();
    assert!(idx.search("hallelujah", None, 5, false).total > 0);
    let all = idx.search("", None, 5, false);
    assert_eq!(all.total, idx.songs.len());
}
