//! Developer tool: `cargo run --release --example dump -- <library dir> [query]`
//! Indexes a library, prints stats, and (optionally) runs a search.

use pinkpelican_lib::index::{BuildOptions, Index};
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("usage: dump <library dir> [query]");
    let query = args.collect::<Vec<_>>().join(" ");
    let idx = Index::build(&[PathBuf::from(&dir)], BuildOptions { fold: true, skip_empty: true });
    let info = idx.info();
    println!(
        "{} songs, {} slides, {} files scanned, {} failed, built in {:.0} ms",
        info.songs, info.slides, info.files_scanned, info.files_failed, info.build_ms
    );
    for c in &info.categories {
        println!("  {:<40} {}", c.name, c.count);
    }
    if query.is_empty() {
        if let Some(s) = idx.songs.iter().find(|s| s.slides.len() > 3) {
            println!("\nSample song: {} [{}] uuid={:?}", s.title, s.category, s.uuid);
            for (i, sl) in s.slides.iter().enumerate() {
                println!("--- slide {} ({}) ---\n{}", i + 1, sl.label, sl.text);
            }
        }
    } else {
        let r = idx.search(&query, None, 10, true);
        println!("\n'{}': {} results in {:.2} ms", query, r.total, r.elapsed_ms);
        for c in &r.corrections {
            println!("  (corrected '{}' -> '{}')", c.from, c.to);
        }
        for it in r.results {
            let sn = it.snippet.map(|s| format!("{}: {}", s.label, s.text)).unwrap_or_default();
            println!("  [{}] {}  |  {}", it.category, it.title, sn);
        }
    }
}
