//! Folder watching: calls back once per burst of relevant file changes.

use notify_debouncer_mini::{
    new_debouncer,
    notify::{RecommendedWatcher, RecursiveMode},
    DebounceEventResult, DebouncedEventBatch, Debouncer,
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::RecvTimeoutError,
    time::Duration,
};

/// Keep this value alive to keep watching; dropping it stops the watcher.
pub struct Watcher {
    _debouncer: Debouncer<RecommendedWatcher>,
    pub watched: usize,
}

/// A change matters if it touches a `.pro` file, or a folder (moved, renamed or deleted
/// directories change which songs exist). macOS metadata (`._*`, `.DS_Store`) is ignored.
fn is_relevant(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_lowercase()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    name.ends_with(".pro") || path.extension().is_none()
}

/// Watch `folders`. `on_change` runs on a worker thread once the folders have been quiet for
/// `quiet`, so a burst of changes (copying a library in, a sync client catching up) triggers a
/// single call, and calls never overlap.
pub fn start<F>(folders: &[PathBuf], quiet: Duration, on_change: F) -> Result<Watcher, String>
where
    F: Fn() + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        // Ends when the debouncer (and with it the sender) is dropped.
        while rx.recv().is_ok() {
            loop {
                match rx.recv_timeout(quiet) {
                    Ok(()) => continue,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            on_change();
        }
    });

    let mut debouncer = new_debouncer(quiet / 2, move |res: DebounceEventResult| match res {
        Ok(DebouncedEventBatch::Events(events)) => {
            if events.iter().any(|e| is_relevant(&e.path)) {
                let _ = tx.send(());
            }
        }
        // The OS dropped events, so we can't know what changed: reindex to be safe.
        Ok(DebouncedEventBatch::Rescan) => {
            let _ = tx.send(());
        }
        _ => {}
    })
    .map_err(|e| e.to_string())?;

    let mut watched = 0;
    for f in folders {
        if f.is_dir() && debouncer.watcher().watch(f, RecursiveMode::Recursive).is_ok() {
            watched += 1;
        }
    }
    Ok(Watcher { _debouncer: debouncer, watched })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use std::time::Instant;

    fn wait_for(counter: &AtomicUsize, at_least: usize, secs: u64) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if counter.load(Ordering::SeqCst) >= at_least {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    #[test]
    fn relevance_rules() {
        assert!(is_relevant(Path::new("/lib/Songs/Amazing Grace.pro")));
        assert!(is_relevant(Path::new("/lib/Songs/UPPER.PRO")));
        assert!(is_relevant(Path::new("/lib/Songs")));
        assert!(!is_relevant(Path::new("/lib/Songs/._Amazing Grace.pro")));
        assert!(!is_relevant(Path::new("/lib/.DS_Store")));
        assert!(!is_relevant(Path::new("/lib/Songs/notes.txt")));
    }

    #[test]
    fn fires_once_per_burst_and_ignores_junk() {
        let dir = tempfile::tempdir().unwrap();
        let songs = dir.path().join("Songs");
        std::fs::create_dir(&songs).unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        let w = start(&[dir.path().to_path_buf()], Duration::from_millis(300), move || {
            h.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();
        assert_eq!(w.watched, 1);

        // macOS (FSEvents) can report the just-created folder after the watcher starts, so let
        // that settle and count only what happens from here on.
        std::thread::sleep(Duration::from_millis(1500));
        let base = hits.load(Ordering::SeqCst);

        // Junk must not fire.
        std::fs::write(songs.join("._junk.pro"), b"x").unwrap();
        std::fs::write(dir.path().join(".DS_Store"), b"x").unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(hits.load(Ordering::SeqCst), base, "junk files must be ignored");

        // A burst of real files fires once.
        for i in 0..5 {
            std::fs::write(songs.join(format!("song{i}.pro")), b"x").unwrap();
        }
        assert!(wait_for(&hits, base + 1, 5), "adding .pro files should fire");
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(hits.load(Ordering::SeqCst), base + 1, "a burst should coalesce into one callback");

        // Deleting fires again.
        std::fs::remove_file(songs.join("song0.pro")).unwrap();
        assert!(wait_for(&hits, base + 2, 5), "deleting a .pro file should fire");
    }
}
