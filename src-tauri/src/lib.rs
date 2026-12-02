pub mod index;
pub mod pro;
pub mod rtf;
pub mod text;
pub mod watch;

use index::{BuildOptions, Index, IndexInfo, SearchResponse, SongDetail};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};

/// How long the library folders must be quiet before an automatic reindex starts.
const AUTO_REINDEX_QUIET: Duration = Duration::from_millis(800);

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub folders: Vec<String>,
    pub ignore_accents: bool,
    pub skip_empty: bool,
    pub allow_typos: bool,
    pub auto_update: bool,
    pub theme: String,
    pub text_size: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            folders: Vec::new(),
            ignore_accents: true,
            skip_empty: true,
            allow_typos: true,
            auto_update: true,
            theme: "dark".into(),
            text_size: 16,
        }
    }
}

#[derive(Default)]
struct AppState {
    settings: Mutex<Settings>,
    config_path: Mutex<Option<PathBuf>>,
    index: RwLock<Option<Arc<Index>>>,
    /// Serialises index builds so a manual rebuild and an automatic one never race.
    build_lock: Mutex<()>,
    watcher: Mutex<Option<watch::Watcher>>,
}

#[derive(Serialize)]
struct InitInfo {
    settings: Settings,
    info: Option<IndexInfo>,
}

/// Where to look for a library when nothing has been configured yet (handy during development).
fn discover_library() -> Option<String> {
    if let Ok(p) = std::env::var("PINKPELICAN_LIBRARY") {
        if PathBuf::from(&p).is_dir() {
            return Some(p);
        }
    }
    let cwd = std::env::current_dir().ok()?;
    ["files/Libraries", "../files/Libraries", "../../files/Libraries"]
        .iter()
        .map(|rel| cwd.join(rel))
        .find(|p| p.is_dir())
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string())
}

/// The folder that holds the app's portable settings: beside the executable.
/// A macOS `.app` is code-signed, so we use the folder that contains the bundle instead of
/// writing inside it, and an AppImage runs from a temporary mount, so we use the folder that
/// holds the `.AppImage` file.
fn portable_dir(exe: &Path, appimage: Option<&Path>) -> PathBuf {
    if let Some(dir) = appimage.and_then(|a| a.parent()) {
        return dir.to_path_buf();
    }
    for ancestor in exe.ancestors() {
        if ancestor.extension().is_some_and(|e| e == "app") {
            if let Some(dir) = ancestor.parent() {
                return dir.to_path_buf();
            }
        }
    }
    exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

/// `settings.json` next to the app.
fn settings_path() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
    portable_dir(&exe, appimage.as_deref()).join("settings.json")
}

fn write_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| {
        format!("Couldn't save settings to {}: {e}. Move the app to a folder you can write to.", path.display())
    })
}

fn load_settings(path: &PathBuf) -> Settings {
    let mut s: Settings = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if s.folders.is_empty() {
        if let Some(p) = discover_library() {
            s.folders.push(p);
        }
    }
    s
}

/// Build the index from the current settings and publish it. Blocking: call from a worker thread.
fn rebuild_blocking(app: &AppHandle) -> IndexInfo {
    let state = app.state::<AppState>();
    let _guard = state.build_lock.lock().unwrap();
    let settings = state.settings.lock().unwrap().clone();
    let folders: Vec<PathBuf> = settings.folders.iter().map(PathBuf::from).collect();
    let idx = Index::build(&folders, BuildOptions { fold: settings.ignore_accents, skip_empty: settings.skip_empty });
    let info = idx.info();
    *state.index.write().unwrap() = Some(Arc::new(idx));
    info
}

async fn rebuild_async(app: &AppHandle) -> Result<IndexInfo, String> {
    let a = app.clone();
    tauri::async_runtime::spawn_blocking(move || rebuild_blocking(&a))
        .await
        .map_err(|e| e.to_string())
}

/// (Re)start the folder watcher to match the current settings.
fn restart_watcher(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.settings.lock().unwrap().clone();
    let mut slot = state.watcher.lock().unwrap();
    *slot = None; // dropping the old watcher stops it
    if !settings.auto_update || settings.folders.is_empty() {
        return;
    }
    let folders: Vec<PathBuf> = settings.folders.iter().map(PathBuf::from).collect();
    let a = app.clone();
    match watch::start(&folders, AUTO_REINDEX_QUIET, move || {
        let info = rebuild_blocking(&a);
        let _ = a.emit("index-updated", info);
    }) {
        Ok(w) => *slot = Some(w),
        Err(e) => eprintln!("could not watch library folders: {e}"),
    }
}

#[tauri::command]
async fn init(app: AppHandle) -> Result<InitInfo, String> {
    let settings = app.state::<AppState>().settings.lock().unwrap().clone();
    let info = if settings.folders.is_empty() { None } else { Some(rebuild_async(&app).await?) };
    restart_watcher(&app);
    Ok(InitInfo { settings, info })
}

#[tauri::command]
async fn save_settings(app: AppHandle, settings: Settings) -> Result<IndexInfo, String> {
    {
        let state = app.state::<AppState>();
        if let Some(path) = state.config_path.lock().unwrap().clone() {
            write_settings(&path, &settings)?;
        }
        *state.settings.lock().unwrap() = settings;
    }
    let info = rebuild_async(&app).await?;
    restart_watcher(&app);
    Ok(info)
}

#[tauri::command]
async fn rebuild(app: AppHandle) -> Result<IndexInfo, String> {
    rebuild_async(&app).await
}

#[tauri::command]
async fn search(state: State<'_, AppState>, query: String, category: Option<String>) -> Result<SearchResponse, String> {
    let idx = state.index.read().unwrap().clone().ok_or("Index not ready")?;
    let fuzzy = state.settings.lock().unwrap().allow_typos;
    Ok(idx.search(&query, category.as_deref(), 300, fuzzy))
}

#[tauri::command]
async fn song_detail(state: State<'_, AppState>, id: usize, query: String) -> Result<Option<SongDetail>, String> {
    let idx = state.index.read().unwrap().clone().ok_or("Index not ready")?;
    let fuzzy = state.settings.lock().unwrap().allow_typos;
    Ok(idx.detail(id, &query, fuzzy))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .setup(|app| {
            let path = settings_path();
            let state = app.state::<AppState>();
            let settings = load_settings(&path);
            if !path.exists() {
                // First run: create the file beside the app. Ignore failure (read-only
                // location); the user is told if they later try to save.
                let _ = write_settings(&path, &settings);
            }
            *state.settings.lock().unwrap() = settings;
            *state.config_path.lock().unwrap() = Some(path);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![init, save_settings, rebuild, search, song_detail])
        .run(tauri::generate_context!())
        .expect("error while running PinkPelican");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_live_beside_the_exe() {
        let exe = Path::new("/tools/pinkpelican/PinkPelican.exe");
        assert_eq!(portable_dir(exe, None), Path::new("/tools/pinkpelican"));
    }

    #[test]
    fn macos_bundle_uses_the_folder_containing_the_app() {
        let exe = Path::new("/Applications/Tools/PinkPelican.app/Contents/MacOS/pinkpelican");
        assert_eq!(portable_dir(exe, None), Path::new("/Applications/Tools"));
    }

    #[test]
    fn appimage_uses_the_folder_holding_the_appimage() {
        let exe = Path::new("/tmp/.mount_abc123/usr/bin/pinkpelican");
        let img = Path::new("/home/me/apps/PinkPelican.AppImage");
        assert_eq!(portable_dir(exe, Some(img)), Path::new("/home/me/apps"));
    }

    #[test]
    fn unwritable_location_gives_a_helpful_error() {
        let bad = Path::new("Z:/definitely/not/here/settings.json");
        let err = write_settings(bad, &Settings::default()).unwrap_err();
        assert!(err.contains("Couldn't save settings"), "{err}");
    }
}
