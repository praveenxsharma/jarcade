mod library;
mod launch;

use library::{Game, Library, game_from_jar, jar_extension, legacy_suite, read_library, validate_plus, write_library};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, process::Command, sync::Mutex};
use tauri::{Emitter, Manager, State, Url};

#[derive(Default)]
struct AppState {
    running_games: Mutex<HashMap<PathBuf, RunningGame>>,
    icons: Mutex<library::IconCache>,
    metadata: Mutex<()>,
}

struct RunningGame {
    display_path: String,
    legacy_namespace: Option<String>,
}

fn library_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("library.json"))
}

fn update_library<T>(app: &tauri::AppHandle, update: impl FnOnce(&mut Library) -> T) -> Result<T, String> {
    let state = app.state::<AppState>();
    let _guard = state.metadata.lock().map_err(|_| "Library lock unavailable")?;
    let path = library_path(app)?;
    let _file_lock = library::lock_library(&path)?;
    let mut library = read_library(&path)?;
    let result = update(&mut library);
    write_library(&path, &library)?;
    Ok(result)
}

#[tauri::command]
fn get_library_data(app: tauri::AppHandle) -> Result<Library, String> {
    let state = app.state::<AppState>();
    let _guard = state.metadata.lock().map_err(|_| "Library lock unavailable")?;
    let path = library_path(&app)?;
    let _file_lock = library::lock_library(&path)?;
    read_library(&path)
}

#[tauri::command]
fn set_theme(app: tauri::AppHandle, id: String) -> Result<(), String> {
    if !["xmb", "xmb_wave", "minimal"].contains(&id.as_str()) {
        return Err("Unknown theme.".into());
    }
    update_library(&app, |lib| lib.active_theme = Some(id))
}

#[tauri::command]
fn save_preferences(app: tauri::AppHandle, games_directory: Option<String>, plus_jar: Option<String>) -> Result<(), String> {
    if let Some(directory) = &games_directory {
        if !Path::new(directory).is_absolute() || !Path::new(directory).is_dir() {
            return Err("Enter an existing absolute games folder path.".into());
        }
    }
    if let Some(jar) = &plus_jar {
        if !Path::new(jar).is_absolute() { return Err("Enter an absolute JAR path.".into()); }
        validate_plus(Path::new(jar))?;
    }
    update_library(&app, |lib| {
        lib.games_directory = games_directory;
        lib.plus_jar = plus_jar;
    })
}

fn bundled_emulator(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    if let Ok(dir) = app.path().resource_dir() {
        let path = dir.join("resources/freej2me.jar");
        if path.is_file() { return fs::canonicalize(path).map_err(|e| e.to_string()); }
    }
    #[cfg(debug_assertions)]
    {
        let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/freej2me.jar");
        if dev.is_file() { return fs::canonicalize(dev).map_err(|e| e.to_string()); }
    }
    Err("Bundled engine missing. Build or reinstall JArcade.".into())
}

fn games_root(app: &tauri::AppHandle, library: &Library) -> Result<PathBuf, String> {
    if let Some(path) = &library.games_directory { return Ok(PathBuf::from(path)); }
    let documents = app.path().document_dir().map_err(|e| e.to_string())?.join("JArcade/games");
    if documents.is_dir() { return Ok(documents); }
    let previous = PathBuf::from("../games");
    if previous.is_dir() { return Ok(previous); }
    // Keep the historical location preference, with an actual actionable folder.
    fs::create_dir_all(&documents).map_err(|e| format!("Create a games folder or set a custom path: {e}"))?;
    Ok(documents)
}

#[derive(Serialize)]
struct ScanResult {
    games: Vec<Game>,
    folder: String,
    skipped: usize,
}

#[tauri::command]
async fn scan_directory(app: tauri::AppHandle) -> Result<ScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = get_library_data(app.clone())?;
        let root = fs::canonicalize(games_root(&app, &library)?).map_err(|e| format!("Cannot open games folder: {e}"))?;
        let mut games = Vec::new();
        let mut skipped = 0;
        for entry in fs::read_dir(&root).map_err(|e| e.to_string())? {
            let Ok(entry) = entry else { skipped += 1; continue };
            let path = entry.path();
            if !path.is_file() || !jar_extension(&path) { continue; }
            match game_from_jar(&path, &library) {
                Ok(game) => games.push(game),
                Err(e) => { skipped += 1; log::warn!("Skipping invalid game archive {:?}: {e}", path); }
            }
        }
        games.sort_by(|a,b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.path.cmp(&b.path)));
        // A user refresh observes JAD/MSD changes even if the corresponding
        // JAR has not changed. Invalidate after scanning and before returning
        // the new metadata so the frontend's next thumbnail batch sees it.
        app.state::<AppState>().icons.lock().map_err(|_| "Artwork cache unavailable")?.invalidate_for_scan();
        Ok(ScanResult { games, folder: root.to_string_lossy().into_owned(), skipped })
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_game_icons(app: tauri::AppHandle, paths: Vec<String>) -> Result<HashMap<String, Option<String>>, String> {
    if paths.len() > library::ICON_BATCH_LIMIT { return Err("Too many thumbnail paths requested.".into()); }
    tauri::async_runtime::spawn_blocking(move || {
        let library = get_library_data(app.clone())?;
        let root = fs::canonicalize(games_root(&app, &library)?).map_err(|e| e.to_string())?;
        let state = app.state::<AppState>();
        let mut icons = state.icons.lock().map_err(|_| "Artwork cache unavailable")?;
        let mut result = HashMap::new();
        for path in paths {
            let icon = fs::canonicalize(&path).ok()
                .filter(|file| file.starts_with(&root) && file.is_file() && jar_extension(file))
                .and_then(|file| icons.get(&file));
            result.insert(path, icon);
        }
        Ok(result)
    }).await.map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Engine { Legacy, Plus }

#[derive(Serialize)]
struct RuntimeStatus { java_available: bool, legacy_available: bool, plus_available: bool }

#[tauri::command]
async fn get_runtime_status(app: tauri::AppHandle) -> Result<RuntimeStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let lib = get_library_data(app.clone())?;
        let java_available = Command::new("java").arg("-version").output().map(|output| {
            output.status.success() && (launch::java_version_supported(&String::from_utf8_lossy(&output.stderr)) || launch::java_version_supported(&String::from_utf8_lossy(&output.stdout)))
        }).unwrap_or(false);
        Ok(RuntimeStatus {
            java_available,
            legacy_available: bundled_emulator(&app).is_ok(),
            plus_available: lib.plus_jar.as_ref().is_some_and(|p| validate_plus(Path::new(p)).is_ok()),
        })
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn launch_game(app: tauri::AppHandle, game_path: String, engine: Engine) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || launch_game_inner(app, game_path, engine))
        .await.map_err(|e| e.to_string())?
}

fn launch_game_inner(app: tauri::AppHandle, game_path: String, engine: Engine) -> Result<(), String> {
    let state = app.state::<AppState>();
    let library = get_library_data(app.clone())?;
    let game = PathBuf::from(&game_path);
    if !game.is_absolute() || !game.is_file() || !jar_extension(&game) {
        return Err("The selected game is no longer available. Refresh your library.".into());
    }
    let canonical = fs::canonicalize(&game).map_err(|e| e.to_string())?;
    let root = fs::canonicalize(games_root(&app, &library)?).map_err(|e| e.to_string())?;
    if !canonical.starts_with(&root) {
        return Err("Selected game is outside the configured library folder.".into());
    }
    let mut launch_target = canonical.clone();
    let mut plus_input = None;
    let mut plus_lock = None;
    let mut cmd = Command::new("java");
    let mut legacy_namespace = None;
    let mut readiness = None;
    let jar = match engine {
        Engine::Legacy => {
            let namespace = legacy_suite(&canonical)?;
            legacy_namespace = Some(namespace.to_lowercase());
            let root = app.path().app_data_dir().map_err(|e| e.to_string())?.join("engines/legacy-sessions");
            let session = launch::ScopedDirectory::create(&root, "ready")?;
            let marker = session.path().join("ready");
            cmd.arg(format!("-Djarcade.readyFile={}", marker.to_str().ok_or("Invalid readiness directory")?));
            readiness = Some(session);
            bundled_emulator(&app)?
        },
        Engine::Plus => {
            let path = library.plus_jar.as_ref().ok_or("Configure the standalone FreeJ2ME-Plus JAR in Settings first.")?;
            let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
            validate_plus(&path)?;
            // Plus and legacy RMS/config formats are not interchangeable.
            let profile = app.path().app_data_dir().map_err(|e| e.to_string())?.join("engines/freej2me-plus");
            plus_lock = Some(launch::lock_plus_profile(&profile)?);
            let input = launch::prepare_plus_input(&canonical, &std::env::temp_dir())?;
            launch_target = input.jar.clone();
            plus_input = Some(input);
            cmd.current_dir(profile);
            path
        }
    };
    let mut running = state.running_games.lock().map_err(|_| "Game state unavailable")?;
    if running.contains_key(&canonical) { return Err("This game is already running.".into()); }
    if let Some(namespace) = &legacy_namespace {
        if running.values().any(|item| item.legacy_namespace.as_ref() == Some(namespace)) {
            return Err("A legacy game sharing this RMS/config namespace is already running. Close it before starting another copy.".into());
        }
    }
    let uri = Url::from_file_path(&launch_target).map_err(|_| "Invalid local game file URL")?;
    let arg = if plus_input.is_some() { launch::plus_cli_arg(uri.as_str()) } else { uri.as_str().to_owned() };
    let mut child = cmd.arg("-jar").arg(jar).arg(arg).spawn().map_err(|e| {
        format!("Could not start Java. Install a compatible runtime and check PATH: {e}")
    })?;
    running.insert(canonical.clone(), RunningGame { display_path: game_path.clone(), legacy_namespace });
    drop(running);
    drop(state);
    let _ = app.emit("game-started", &game_path);
    std::thread::spawn(move || {
        let staging = plus_input;
        let profile = plus_lock;
        let start = std::time::Instant::now();
        let marker = readiness.as_ref().map(|session| session.path().join("ready"));
        let mut ready_at = None;
        let result = loop {
            if ready_at.is_none() && marker.as_ref().is_some_and(|path| path.is_file()) {
                ready_at = Some(std::time::Instant::now());
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
                Err(e) => break Err(e),
            }
        };
        // A short-lived valid game might write its marker just before exiting.
        if ready_at.is_none() && marker.as_ref().is_some_and(|path| path.is_file()) {
            ready_at = Some(std::time::Instant::now());
        }
        match result {
            Ok(status) => {
                let played_from = if marker.is_some() { ready_at }
                    else if status.success() { Some(start) } else { None };
                if let Some(ready) = played_from {
                    let duration = ready.elapsed().as_secs();
                    if let Err(error) = update_library(&app, |lib| {
                        let entry = lib.games.entry(game_path.clone()).or_default();
                        entry.playtime = entry.playtime.saturating_add(duration);
                    }) { let _ = app.emit("game-error", error); }
                }
                if !status.success() {
                    let diagnostic = readiness.as_ref().and_then(|session| {
                        let file = fs::File::open(session.path().join("error.txt")).ok()?;
                        let bytes = library::read_bounded(file, 4096).ok()?;
                        String::from_utf8(bytes).ok()
                    });
                    let _ = app.emit("game-error", diagnostic.unwrap_or_else(|| format!("Emulator exited with {status}")));
                } else if marker.is_some() && ready_at.is_none() {
                    let _ = app.emit("game-error", "Legacy emulator exited before the MIDlet finished starting.");
                }
            }
            Err(error) => { let _ = app.emit("game-error", format!("Could not wait for emulator: {error}")); }
        }
        drop(staging);
        drop(profile);
        if let Ok(mut running) = app.state::<AppState>().running_games.lock() { running.remove(&canonical); }
        let _ = app.emit("game-exited", &game_path);
    });
    Ok(())
}

#[tauri::command]
fn toggle_favorite(app: tauri::AppHandle, game_path: String) -> Result<bool, String> {
    update_library(&app, |lib| {
        let entry = lib.games.entry(game_path).or_default();
        entry.favorite = !entry.favorite;
        entry.favorite
    })
}

#[tauri::command]
fn get_running_games(state: State<'_, AppState>) -> Result<HashSet<String>, String> {
    state.running_games.lock().map(|r| r.values().map(|game| game.display_path.clone()).collect()).map_err(|_| "Game state unavailable".into())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::init();
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            scan_directory, get_game_icons, launch_game, get_library_data, set_theme, save_preferences,
            toggle_favorite, get_running_games, get_runtime_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tauri application");
}
