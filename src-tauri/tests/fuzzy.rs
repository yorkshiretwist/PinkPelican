//! Typo-tolerant search against the real sample library. Skipped if it isn't present.

use pinkpelican_lib::index::{BuildOptions, Index};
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

#[test]
fn corrects_transposed_letters() {
    let idx = idx_or_skip!();
    assert_eq!(idx.search("hallelujha", None, 5, false).total, 0, "no match without typo tolerance");
    let r = idx.search("hallelujha", None, 5, true);
    assert!(r.total > 0, "should find hallelujah");
    assert_eq!(r.corrections.len(), 1);
    assert_eq!((r.corrections[0].from.as_str(), r.corrections[0].to.as_str()), ("hallelujha", "hallelujah"));
}

#[test]
fn finds_titles_with_typos() {
    let idx = idx_or_skip!();
    let r = idx.search("amzing grase", None, 10, true);
    assert!(r.results.iter().any(|x| x.title == "Amazing Grace"), "titles: {:?}", r.results.iter().map(|x| &x.title).collect::<Vec<_>>());
    // Both words were corrected.
    assert_eq!(r.corrections.len(), 2);
}

#[test]
fn correct_words_are_never_changed() {
    let idx = idx_or_skip!();
    for q in ["bless the lord", "amazing grace", "slow to anger", "lord"] {
        let r = idx.search(q, None, 5, true);
        assert!(r.corrections.is_empty(), "{q:?} was wrongly corrected: {:?}", r.corrections);
        assert_eq!(r.total, idx.search(q, None, 5, false).total, "{q:?} results changed");
    }
}

#[test]
fn partial_words_still_work_while_typing() {
    let idx = idx_or_skip!();
    let r = idx.search("amazing gra", None, 5, true);
    assert!(r.corrections.is_empty());
    assert!(r.total > 0);
    // A typo in the word still being typed.
    let r = idx.search("amazing grac", None, 5, true);
    assert!(r.corrections.is_empty());
    let r = idx.search("amzing gra", None, 5, true);
    assert!(r.results.iter().any(|x| x.title == "Amazing Grace"));
}

#[test]
fn short_words_numbers_and_nonsense_are_left_alone() {
    let idx = idx_or_skip!();
    assert!(idx.search("xqzvw", None, 5, true).corrections.is_empty());
    assert_eq!(idx.search("xqzvw", None, 5, true).total, 0);
    assert!(idx.search("zzz", None, 5, true).corrections.is_empty());
    assert!(idx.search("corinthians 99", None, 5, true).corrections.is_empty());
}

#[test]
fn preview_highlights_the_corrected_word() {
    let idx = idx_or_skip!();
    let r = idx.search("hallelujha", None, 1, true);
    let d = idx.detail(r.results[0].id, "hallelujha", true).unwrap();
    let slide = d.slides.iter().find(|s| s.matched).expect("a matched slide");
    let chars: Vec<char> = slide.text.chars().collect();
    let (a, b) = slide.ranges[0];
    let shown: String = chars[a..b].iter().collect();
    assert!(shown.to_lowercase().starts_with("hallelujah"), "highlighted {shown:?}");
}

#[test]
fn fuzzy_lookup_is_fast() {
    let idx = idx_or_skip!();
    let t = std::time::Instant::now();
    for _ in 0..20 {
        idx.search("hallelujha amzing grase", None, 50, true);
    }
    let per = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
    eprintln!("fuzzy search: {per:.2} ms per query");
    assert!(per < 50.0, "fuzzy search took {per} ms per query (debug build)");
}
