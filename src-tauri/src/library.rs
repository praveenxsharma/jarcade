use base64::{engine::general_purpose, Engine as _};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, io::{Read, Write}, path::Path};
use zip::ZipArchive;

pub(crate) const MANIFEST_LIMIT: u64 = 64 * 1024;
const MANIFEST_PATHS: [&str; 6] = ["META-INF/MANIFEST.MF", "meta-inf/MANIFEST.MF", "META-INF/manifest.fm", "meta-inf/manifest.fm", "META-INF/manifest.mf", "meta-inf/manifest.mf"];
const ICON_LIMIT: u64 = 256 * 1024;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct GamePersistentData {
    pub favorite: bool,
    pub playtime: u64,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Library {
    pub games: HashMap<String, GamePersistentData>,
    pub active_theme: Option<String>,
    pub games_directory: Option<String>,
    pub plus_jar: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct Game {
    pub name: String,
    pub path: String,
    pub icon: Option<String>,
    pub vendor: Option<String>,
    pub version: Option<String>,
    pub favorite: bool,
    pub playtime: u64,
}

pub fn read_library(path: &Path) -> Result<Library, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("Cannot read library metadata. Original file preserved: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Library::default()),
        Err(e) => Err(format!("Cannot open library metadata: {e}")),
    }
}

// All calls are serialized by AppState. A failed write leaves the old data intact.
pub fn write_library(path: &Path, data: &Library) -> Result<(), String> {
    let temp = path.with_extension("json.pending");
    let bytes = serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?;
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(&temp); }
    result.map_err(|e| format!("Cannot update library metadata: {e}"))
}

pub(crate) fn read_bounded(mut input: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    input.by_ref().take(limit + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit { return Err("Archive entry exceeds permitted size".into()); }
    Ok(bytes)
}

pub(crate) fn manifest_fields(bytes: &[u8]) -> HashMap<String, String> {
    // Unfold continuations as bytes: UTF-8 sequences may span physical lines.
    // Ignore per-entry attributes after the main section.
    let mut unfolded: Vec<Vec<u8>> = Vec::new();
    let mut start = 0;
    let mut cursor = 0;
    while cursor <= bytes.len() {
        if cursor == bytes.len() || bytes[cursor] == b'\n' || bytes[cursor] == b'\r' {
            let line = &bytes[start..cursor];
            if line.is_empty() { break; }
            if let Some(rest) = line.strip_prefix(b" ") {
                if let Some(last) = unfolded.last_mut() { last.extend_from_slice(rest); }
            } else {
                unfolded.push(line.to_vec());
            }
            if cursor < bytes.len() && bytes[cursor] == b'\r' && bytes.get(cursor + 1) == Some(&b'\n') { cursor += 1; }
            start = cursor + 1;
        }
        cursor += 1;
    }
    let mut fields = HashMap::new();
    for bytes in unfolded {
        if let Ok(line) = String::from_utf8(bytes) {
            if let Some((name, value)) = line.split_once(':') {
                fields.entry(name.to_ascii_lowercase()).or_insert_with(|| value.trim().to_owned());
            }
        }
    }
    fields
}

pub fn jar_extension(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("jar"))
}

fn game_manifest(archive: &mut ZipArchive<fs::File>) -> Result<HashMap<String, String>, String> {
    let name = MANIFEST_PATHS.iter().find(|name| archive.index_for_name(name).is_some())
        .ok_or("No supported JAR manifest")?;
    let entry = archive.by_name(name).map_err(|e| e.to_string())?;
    Ok(manifest_fields(&read_bounded(entry, MANIFEST_LIMIT)?))
}

pub fn manifest(path: &Path) -> Result<HashMap<String, String>, String> {
    let mut zip = ZipArchive::new(fs::File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    game_manifest(&mut zip)
}

pub(crate) fn entrypoint(fields: &HashMap<String, String>) -> Option<(&str, &str)> {
    let mut parts = fields.get("midlet-1")?.splitn(3, ',').map(str::trim);
    let title = parts.next()?;
    let _icon = parts.next()?;
    let class = parts.next()?;
    if title.is_empty() || class.is_empty() { return None; }
    Some((title, class))
}

pub(crate) fn has_midlet_entrypoint(path: &Path, fields: &HashMap<String, String>) -> bool {
    let Some((_, class)) = entrypoint(fields) else { return false };
    let Ok(file) = fs::File::open(path) else { return false };
    let Ok(archive) = ZipArchive::new(file) else { return false };
    archive.index_for_name(&format!("{}.class", class.replace('.', "/"))).is_some()
}

pub fn legacy_suite(path: &Path) -> Result<String, String> {
    let fields = manifest(path)?;
    let (name, _) = entrypoint(&fields).ok_or("Legacy FreeJ2ME requires a valid MIDlet-1 definition.")?;
    if !has_midlet_entrypoint(path, &fields) { return Err("The legacy MIDlet entrypoint class is missing.".into()); }
    let suite = name.replace(':', "");
    if suite.trim().is_empty() { return Err("Invalid legacy game save namespace.".into()); }
    Ok(suite)
}

pub fn validate_plus(path: &Path) -> Result<(), String> {
    if !path.is_file() || !jar_extension(path) { return Err("Choose an existing standalone FreeJ2ME-Plus JAR.".into()); }
    let fields = manifest(path)?;
    if fields.get("main-class").map(String::as_str) != Some("org.recompile.freej2me.FreeJ2ME")
        || fields.get("implementation-title").map(String::as_str) != Some("FreeJ2ME-Plus") {
        return Err("Select the standalone freej2me_plus.jar, not the libretro core or legacy engine.".into());
    }
    let mut archive = ZipArchive::new(fs::File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut class = archive.by_name("org/recompile/freej2me/FreeJ2ME.class").map_err(|_| "The standalone Plus entrypoint class is missing.")?;
    let mut signature = [0u8; 4];
    class.read_exact(&mut signature).map_err(|_| "The Plus entrypoint is incomplete.")?;
    if signature != [0xca, 0xfe, 0xba, 0xbe] { return Err("The Plus entrypoint is not a Java class.".into()); }
    Ok(())
}

pub fn game_from_jar(path: &Path, library: &Library) -> Result<Game, String> {
    let mut archive = ZipArchive::new(fs::File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let fields = game_manifest(&mut archive)?;
    let midlet = fields.get("midlet-1").map(|v| v.splitn(3, ',').map(str::trim).collect::<Vec<_>>());
    let name = fields.get("midlet-name").filter(|s| !s.is_empty()).cloned()
        .or_else(|| midlet.as_ref().and_then(|v| v.first()).filter(|v| !v.is_empty()).map(|v| (*v).to_string()))
        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    let icon_path = fields.get("midlet-icon").map(String::as_str)
        .filter(|s| !s.is_empty()).or_else(|| midlet.as_ref().and_then(|v| v.get(1)).copied());
    let icon = icon_path.filter(|s| !s.is_empty()).and_then(|p| {
        let entry = archive.by_name(p.trim_start_matches('/')).ok()?;
        let bytes = read_bounded(entry, ICON_LIMIT).ok()?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.len() < 24 { return None; }
        let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        if w == 0 || h == 0 || w > 1024 || h > 1024 { return None; }
        Some(format!("data:image/png;base64,{}", general_purpose::STANDARD.encode(bytes)))
    });
    let path = path.to_str().ok_or("Game path is not valid UTF-8")?.to_owned();
    let saved = library.games.get(&path).cloned().unwrap_or_default();
    Ok(Game {
        name, path, icon, vendor: fields.get("midlet-vendor").cloned(), version: fields.get("midlet-version").cloned(),
        favorite: saved.favorite, playtime: saved.playtime,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_unfolds_utf8_and_separates_main_attributes() {
        let bytes = b"Manifest-Version: 1.0\r\nmidlet-name: Caf\xc3\r\n \xa9 Quest\r\nMIDlet-1: Demo, /icon.png, Demo\r\n\r\nName: file\r\nMIDlet-Name: Wrong\r\n";
        let fields = manifest_fields(bytes);
        assert_eq!(fields.get("midlet-name").unwrap(), "Café Quest");
        assert_eq!(fields.get("midlet-1").unwrap(), "Demo, /icon.png, Demo");
    }
    #[test]
    fn bounded_read_rejects_overrun() {
        assert_eq!(read_bounded(&b"abc"[..], 3).unwrap(), b"abc");
        assert!(read_bounded(&b"abcd"[..], 3).is_err());
        assert!(jar_extension(Path::new("a.JAR")));
    }
    #[test]
    fn validates_only_standalone_plus_and_preserves_legacy_data() {
        use zip::{write::SimpleFileOptions, ZipWriter};
        let directory = std::env::temp_dir().join(format!("jarcade-library-unit-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let jar = directory.join("plus.jar");
        let mut writer = ZipWriter::new(fs::File::create(&jar).unwrap());
        writer.start_file("META-INF/MANIFEST.MF", SimpleFileOptions::default()).unwrap();
        writer.write_all(b"Manifest-Version: 1.0\r\nMain-Class: org.recompile.freej2me.FreeJ2ME\r\nImplementation-Title: FreeJ2ME-Plus\r\n").unwrap();
        writer.start_file("org/recompile/freej2me/FreeJ2ME.class", SimpleFileOptions::default()).unwrap();
        writer.write_all(&[0xca, 0xfe, 0xba, 0xbe]).unwrap();
        writer.finish().unwrap();
        assert!(validate_plus(&jar).is_ok());
        let other = directory.join("libretro.jar");
        let mut writer = ZipWriter::new(fs::File::create(&other).unwrap());
        writer.start_file("META-INF/MANIFEST.MF", SimpleFileOptions::default()).unwrap();
        writer.write_all(b"Manifest-Version: 1.0\nMain-Class: org.recompile.freej2me.Libretro\nImplementation-Title: FreeJ2ME-Plus\n").unwrap();
        writer.finish().unwrap();
        assert!(validate_plus(&other).is_err());
        let data_path = directory.join("library.json");
        let mut lib = Library::default();
        lib.games.insert("game".into(), GamePersistentData { favorite: true, playtime: 30 });
        write_library(&data_path, &lib).unwrap();
        lib.plus_jar = Some(jar.to_string_lossy().into_owned());
        write_library(&data_path, &lib).unwrap();
        let loaded = read_library(&data_path).unwrap();
        assert_eq!(loaded.games["game"].playtime, 30);
        assert!(loaded.games["game"].favorite);
        assert!(loaded.plus_jar.is_some());
        fs::write(&data_path, b"corrupt metadata").unwrap();
        assert!(read_library(&data_path).is_err());
        assert_eq!(fs::read(&data_path).unwrap(), b"corrupt metadata");
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn old_library_schema_preserved() {
        let library: Library = serde_json::from_str(r#"{"games":{"demo":{"favorite":true,"playtime":30}},"active_theme":"minimal"}"#).unwrap();
        assert_eq!(library.games["demo"].playtime, 30);
        assert!(library.games["demo"].favorite);
        assert_eq!(library.active_theme.as_deref(), Some("minimal"));
        assert!(library.plus_jar.is_none());
    }
}
