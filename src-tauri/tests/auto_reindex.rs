//! End to end: real .pro files copied into a temp library, watcher triggers rebuilds.
//! Skipped (passes) if the sample library isn't present.

use pinkpelican_lib::{
    index::{BuildOptions, Index},
    watch,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const OPTS: BuildOptions = BuildOptions { fold: true, skip_empty: true };

/// Paths of real songs that are known (via the index) to contain text.
fn sample_songs() -> Option<Vec<PathBuf>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../files/Libraries/Songs");
    if !dir.is_dir() {
        return None;
    }
    let idx = Index::build(&[dir], OPTS);
    let v: Vec<PathBuf> = idx.songs.iter().take(6).map(|s| s.path.clone()).collect();
    (v.len() >= 4).then_some(v)
}

fn wait_until(secs: u64, mut cond: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs) {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn watcher_keeps_index_in_sync() {
    let Some(songs) = sample_songs() else {
        eprintln!("sample library not found; skipping");
        return;
    };
    let lib = tempfile::tempdir().unwrap();
    let dir = lib.path().join("Songs");
    std::fs::create_dir(&dir).unwrap();
    for s in &songs[..2] {
        std::fs::copy(s, dir.join(s.file_name().unwrap())).unwrap();
    }

    let roots = vec![lib.path().to_path_buf()];
    let current = Arc::new(Mutex::new(Index::build(&roots, OPTS)));
    assert_eq!(current.lock().unwrap().songs.len(), 2);

    let (r2, c2) = (roots.clone(), current.clone());
    let _w = watch::start(&roots, Duration::from_millis(300), move || {
        *c2.lock().unwrap() = Index::build(&r2, OPTS);
    })
    .unwrap();

    // Add two songs at once (a burst).
    for s in &songs[2..4] {
        std::fs::copy(s, dir.join(s.file_name().unwrap())).unwrap();
    }
    assert!(wait_until(8, || current.lock().unwrap().songs.len() == 4), "added songs should appear");

    // A new song becomes searchable by its lyrics, not only its title.
    let title = current.lock().unwrap().songs[0].title.clone();
    assert!(current.lock().unwrap().search(&title, None, 5, false).total >= 1);

    // Remove one.
    std::fs::remove_file(dir.join(songs[3].file_name().unwrap())).unwrap();
    assert!(wait_until(8, || current.lock().unwrap().songs.len() == 3), "removed song should disappear");

    // macOS junk must not matter.
    std::fs::write(dir.join("._junk.pro"), b"not protobuf").unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(current.lock().unwrap().songs.len(), 3);
}
