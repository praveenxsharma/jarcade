use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use base64::{engine::general_purpose, Engine as _};
use log::{debug, error, info};
use tauri::{Emitter, Manager, State};
use zip::ZipArchive;

/// Cached result of parsing a JAR's manifest + icon, keyed by path and
/// invalidated when the file's mtime or size changes.
#[derive(Clone)]
struct CachedMetadata {
    modified: Option<SystemTime>,
    size: u64,
    name: String,
    icon: Option<String>,
}

struct AppState {
    running_games: Mutex<HashSet<String>>,
    /// Serializes every read-modify-write of library.json so concurrent
    /// updates (playtime from the exit thread, favorites, theme) don't clobber
    /// each other.
    library_lock: Mutex<()>,
    metadata_cache: Mutex<HashMap<PathBuf, CachedMetadata>>,
}

/// Lock a mutex, recovering the data if a previous holder panicked.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub struct GamePersistentData {
    pub favorite: bool,
    pub playtime: u64, // total seconds
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Library {
    pub games: HashMap<String, GamePersistentData>,
    pub active_theme: Option<String>,
}

#[derive(serde::Serialize)]
pub struct Game {
    name: String,
    path: String,
    icon: Option<String>,
    favorite: bool,
    playtime: u64,
}

#[derive(serde::Serialize, Clone)]
struct GameExitedPayload {
    path: String,
    playtime: u64,
}

fn get_app_data_dir(app_handle: &tauri::AppHandle) -> Result<PathBuf, String> {
    let path = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data dir: {}", e))?;
    fs::create_dir_all(&path).map_err(|e| format!("Failed to create {:?}: {}", path, e))?;
    Ok(path)
}

fn get_library_path(app_handle: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(get_app_data_dir(app_handle)?.join("library.json"))
}

fn get_emulator_path(app_handle: &tauri::AppHandle) -> PathBuf {
    if let Ok(res_dir) = app_handle.path().resource_dir() {
        let resource_path = res_dir.join("resources/freej2me.jar");
        if resource_path.exists() {
            return resource_path;
        }
    }
    PathBuf::from("../freej2me.jar")
}

fn read_library(path: &Path) -> Library {
    match fs::read_to_string(path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_else(|e| {
            error!("library.json is corrupt ({}), starting with an empty library", e);
            Library::default()
        }),
        Err(_) => Library::default(),
    }
}

/// Write via a temp file + rename so a crash mid-write can't truncate the
/// library (which would silently reset every favorite and playtime).
fn write_library(path: &Path, data: &Library) -> Result<(), String> {
    let json = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        file.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Atomically load, mutate and save the library under the library lock.
fn update_library<R>(
    app_handle: &tauri::AppHandle,
    f: impl FnOnce(&mut Library) -> R,
) -> Result<R, String> {
    let state = app_handle.state::<AppState>();
    let _guard = lock(&state.library_lock);
    let path = get_library_path(app_handle)?;
    let mut library = read_library(&path);
    let result = f(&mut library);
    write_library(&path, &library)?;
    Ok(result)
}

fn load_library(app_handle: &tauri::AppHandle) -> Result<Library, String> {
    let state = app_handle.state::<AppState>();
    let _guard = lock(&state.library_lock);
    Ok(read_library(&get_library_path(app_handle)?))
}

#[tauri::command]
fn get_library_data(app_handle: tauri::AppHandle) -> Result<Library, String> {
    load_library(&app_handle)
}

#[tauri::command]
fn save_library_data(app_handle: tauri::AppHandle, data: Library) -> Result<(), String> {
    update_library(&app_handle, |lib| *lib = data)
}

#[tauri::command]
fn set_active_theme(app_handle: tauri::AppHandle, theme_id: String) -> Result<(), String> {
    update_library(&app_handle, |lib| lib.active_theme = Some(theme_id))
}

fn image_data_url(bytes: &[u8]) -> String {
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.starts_with(b"\xFF\xD8") {
        "image/jpeg"
    } else if bytes.starts_with(b"BM") {
        "image/bmp"
    } else {
        "image/png"
    };
    format!("data:{};base64,{}", mime, general_purpose::STANDARD.encode(bytes))
}

/// Parse a JAR manifest into key/value pairs, joining continuation lines
/// (a line starting with exactly one space continues the previous value).
fn parse_manifest(content: &str) -> HashMap<String, String> {
    let mut logical: Vec<String> = Vec::new();
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix(' ') {
            if let Some(last) = logical.last_mut() {
                last.push_str(rest);
            }
        } else if !line.is_empty() {
            logical.push(line.to_string());
        }
    }
    logical
        .into_iter()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

fn read_game_metadata(jar_path: &Path) -> (String, Option<String>) {
    let fallback_name = jar_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let Ok(file) = fs::File::open(jar_path) else {
        return (fallback_name, None);
    };
    let Ok(mut archive) = ZipArchive::new(file) else {
        return (fallback_name, None);
    };

    let mut manifest_content = String::new();
    if let Ok(mut manifest_file) = archive.by_name("META-INF/MANIFEST.MF") {
        let _ = manifest_file.read_to_string(&mut manifest_content);
    }
    let manifest = parse_manifest(&manifest_content);

    let midlet1: Vec<&str> = manifest
        .get("MIDlet-1")
        .map(|v| v.split(',').map(str::trim).collect())
        .unwrap_or_default();

    let name = manifest
        .get("MIDlet-Name")
        .map(String::as_str)
        .or_else(|| midlet1.first().copied())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback_name);

    // Prefer the suite icon, fall back to the first MIDlet's icon.
    let icon_path = manifest
        .get("MIDlet-Icon")
        .map(String::as_str)
        .or_else(|| midlet1.get(1).copied())
        .filter(|s| !s.is_empty());

    let icon = icon_path.and_then(|p| {
        let mut icon_file = archive.by_name(p.trim_start_matches('/')).ok()?;
        let mut buffer = Vec::new();
        icon_file.read_to_end(&mut buffer).ok()?;
        Some(image_data_url(&buffer))
    });

    (name, icon)
}

fn get_game_metadata(state: &AppState, jar_path: &Path) -> (String, Option<String>) {
    let (modified, size) = fs::metadata(jar_path)
        .map(|m| (m.modified().ok(), m.len()))
        .unwrap_or((None, 0));

    if let Some(c) = lock(&state.metadata_cache).get(jar_path) {
        if c.modified == modified && c.size == size {
            return (c.name.clone(), c.icon.clone());
        }
    }

    let (name, icon) = read_game_metadata(jar_path);
    lock(&state.metadata_cache).insert(
        jar_path.to_path_buf(),
        CachedMetadata { modified, size, name: name.clone(), icon: icon.clone() },
    );
    (name, icon)
}

// `async` so the scan (which opens every JAR) runs off the main thread and
// doesn't freeze the UI.
#[tauri::command]
async fn scan_directory(app_handle: tauri::AppHandle, path: String) -> Result<Vec<Game>, String> {
    // Portable path resolution
    let target_path = if path == "../games" {
        let doc_dir = app_handle.path().document_dir().unwrap_or_else(|_| PathBuf::from("."));
        let portable_games = doc_dir.join("JArcade/games");
        if portable_games.exists() { portable_games } else { PathBuf::from(&path) }
    } else {
        PathBuf::from(&path)
    };

    info!("Scanning directory: {:?}", target_path);

    let absolute_path = fs::canonicalize(&target_path).unwrap_or_else(|_| target_path.clone());

    if !absolute_path.exists() {
        let err_msg = format!("Directory does not exist: {:?}", absolute_path);
        error!("{}", err_msg);
        return Err(err_msg);
    }

    let library = load_library(&app_handle)?;
    let state = app_handle.state::<AppState>();

    let dir = fs::read_dir(&absolute_path).map_err(|e| {
        let err_msg = format!("Failed to read directory {:?}: {} (OS Error: {:?})", absolute_path, e, e.raw_os_error());
        error!("{}", err_msg);
        err_msg
    })?;

    let mut games = Vec::new();
    // Skip unreadable entries instead of aborting the whole scan.
    for entry in dir.flatten() {
        let path_buf = entry.path();
        let is_jar = path_buf
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("jar"));

        if is_jar && path_buf.is_file() {
            let (name, icon) = get_game_metadata(&state, &path_buf);
            let p_str = path_buf.to_string_lossy().to_string();
            let p_data = library.games.get(&p_str).cloned().unwrap_or_default();

            debug!("Found game: {} at {:?}", name, path_buf);

            games.push(Game {
                name,
                path: p_str,
                icon,
                favorite: p_data.favorite,
                playtime: p_data.playtime,
            });
        }
    }

    // read_dir order is unspecified; sort so the list (and the selected
    // index) stays stable between scans.
    games.sort_by_cached_key(|g| (g.name.to_lowercase(), g.path.clone()));

    info!("Successfully found {} games", games.len());
    Ok(games)
}

/// Adds playtime and returns the new total.
fn add_playtime(app_handle: &tauri::AppHandle, game_path: String, seconds: u64) -> Result<u64, String> {
    update_library(app_handle, |lib| {
        let entry = lib.games.entry(game_path).or_default();
        entry.playtime += seconds;
        entry.playtime
    })
}

#[tauri::command]
fn launch_game(app_handle: tauri::AppHandle, state: State<'_, AppState>, game_path: String) -> Result<(), String> {
    info!("Attempting to launch game: {}", game_path);

    let jar_path = get_emulator_path(&app_handle);
    if !jar_path.exists() {
        return Err(format!("Emulator not found at {:?}", jar_path));
    }

    // Percent-encode the path so names containing '#', '%', '?' etc. survive
    // Java's URL parsing.
    let game_url = url::Url::from_file_path(&game_path)
        .map_err(|_| format!("Invalid game path: {}", game_path))?
        .to_string();

    // FreeJ2ME writes config/ and rms/ (game saves) relative to its working
    // directory, so give it a stable, writable one instead of inheriting ours.
    let emu_data_dir = get_app_data_dir(&app_handle)?.join("emulator");
    fs::create_dir_all(&emu_data_dir).map_err(|e| e.to_string())?;

    // Check-and-reserve under one lock so two rapid launches can't both pass.
    if !lock(&state.running_games).insert(game_path.clone()) {
        return Err("This game is already running.".to_string());
    }

    info!("Executing command: java -jar {:?} {} (cwd {:?})", jar_path, game_url, emu_data_dir);

    let mut child = match Command::new("java")
        .arg("-jar")
        .arg(&jar_path)
        .arg(&game_url)
        .current_dir(&emu_data_dir)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            lock(&state.running_games).remove(&game_path);
            let err_msg = format!("Failed to spawn java process: {} (OS Error: {:?})", e, e.raw_os_error());
            error!("{}", err_msg);
            return Err(err_msg);
        }
    };

    let _ = app_handle.emit("game-started", &game_path);

    // Watch the process on a background thread. Playtime is checkpointed
    // periodically so closing the launcher mid-game (the emulator keeps
    // running) loses at most one interval instead of the whole session.
    std::thread::spawn(move || {
        const POLL: Duration = Duration::from_millis(500);
        const CHECKPOINT: Duration = Duration::from_secs(60);

        let start_time = Instant::now();
        let mut recorded = 0u64; // seconds already written to the library
        let mut total: Option<u64> = None;

        let mut record = |elapsed: u64| {
            if elapsed > recorded {
                match add_playtime(&app_handle, game_path.clone(), elapsed - recorded) {
                    Ok(t) => {
                        recorded = elapsed;
                        total = Some(t);
                    }
                    Err(e) => error!("Failed to record playtime: {}", e),
                }
            }
        };

        let mut last_checkpoint = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    info!("Game process exited with status: {:?}. Played for {} seconds.", status, start_time.elapsed().as_secs());
                    break;
                }
                Ok(None) => {
                    std::thread::sleep(POLL);
                    if last_checkpoint.elapsed() >= CHECKPOINT {
                        record(start_time.elapsed().as_secs());
                        last_checkpoint = Instant::now();
                    }
                }
                Err(e) => {
                    error!("Error waiting for game process: {}", e);
                    break;
                }
            }
        }
        record(start_time.elapsed().as_secs());

        lock(&app_handle.state::<AppState>().running_games).remove(&game_path);

        let _ = app_handle.emit(
            "game-exited",
            GameExitedPayload { path: game_path, playtime: total.unwrap_or(0) },
        );
    });

    Ok(())
}

#[tauri::command]
fn toggle_favorite(app_handle: tauri::AppHandle, game_path: String) -> Result<bool, String> {
    update_library(&app_handle, |lib| {
        let entry = lib.games.entry(game_path).or_default();
        entry.favorite = !entry.favorite;
        entry.favorite
    })
}

#[tauri::command]
fn get_running_games(state: State<'_, AppState>) -> HashSet<String> {
    lock(&state.running_games).clone()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::init();
    info!("Initializing JArcade Backend...");

    tauri::Builder::default()
        .manage(AppState {
            running_games: Mutex::new(HashSet::new()),
            library_lock: Mutex::new(()),
            metadata_cache: Mutex::new(HashMap::new()),
        })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            scan_directory,
            launch_game,
            get_library_data,
            save_library_data,
            set_active_theme,
            toggle_favorite,
            get_running_games
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_continuation_lines_are_joined() {
        let m = parse_manifest("MIDlet-Name: Super Long\r\n  Name\r\nMIDlet-1: Game, /icon.png, com.Main\r\n");
        assert_eq!(m.get("MIDlet-Name").unwrap(), "Super Long Name");
        assert_eq!(m.get("MIDlet-1").unwrap(), "Game, /icon.png, com.Main");
    }

    #[test]
    fn file_url_escapes_special_chars() {
        let u = url::Url::from_file_path("/tmp/My Game #1.jar").unwrap();
        assert_eq!(u.as_str(), "file:///tmp/My%20Game%20%231.jar");
    }
}
