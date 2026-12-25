use base64::{engine::general_purpose, Engine as _};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, sync::atomic::{AtomicU64, Ordering}, io::{Read, Write}, path::{Path, PathBuf}, time::SystemTime};
use zip::ZipArchive;

pub(crate) const MANIFEST_LIMIT: u64 = 64 * 1024;
const MANIFEST_PATHS: [&str; 6] = ["META-INF/MANIFEST.MF", "meta-inf/MANIFEST.MF", "META-INF/manifest.fm", "meta-inf/manifest.fm", "META-INF/manifest.mf", "meta-inf/manifest.mf"];
const ICON_LIMIT: u64 = 256 * 1024;
const ARCHIVE_LIMIT: u64 = 256 * 1024 * 1024;
const ARCHIVE_ENTRIES: usize = 20_000;
pub(crate) const ICON_BATCH_LIMIT: usize = 12;
static NEXT_PENDING: AtomicU64 = AtomicU64::new(0);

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

// Same-directory replacement with exclusive temporary files. The caller
// holds an OS metadata lock in addition to its in-process mutex.
pub fn write_library(path: &Path, data: &Library) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?;
    let mut allocated = None;
    for _ in 0..100 {
        let id = NEXT_PENDING.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_extension(format!("pending-{}-{id}", std::process::id()));
        match fs::OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => { allocated = Some((temp, file)); break; }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    let (temp, mut file) = allocated.ok_or("Cannot allocate temporary metadata file")?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(&temp); }
    result.map_err(|e| format!("Cannot update library metadata: {e}"))
}

pub(crate) fn lock_library(path: &Path) -> Result<fs::File, String> {
    let file = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(path.with_extension("json.lock")).map_err(|e| e.to_string())?;
    file.lock().map_err(|e| format!("Cannot lock library metadata: {e}"))?;
    Ok(file)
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
                fields.insert(name.to_ascii_lowercase(), value.trim().to_owned());
            }
        }
    }
    fields
}

pub fn jar_extension(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("jar"))
}

fn open_archive(path: &Path) -> Result<ZipArchive<fs::File>, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > ARCHIVE_LIMIT {
        return Err("Archive exceeds the 256 MiB library scan limit".into());
    }
    let archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
    if archive.len() > ARCHIVE_ENTRIES { return Err("Archive has too many entries".into()); }
    Ok(archive)
}

fn game_manifest(archive: &mut ZipArchive<fs::File>) -> Result<HashMap<String, String>, String> {
    let name = MANIFEST_PATHS.iter().find(|name| archive.index_for_name(name).is_some())
        .ok_or("No supported JAR manifest")?;
    let entry = archive.by_name(name).map_err(|e| e.to_string())?;
    Ok(manifest_fields(&read_bounded(entry, MANIFEST_LIMIT)?))
}

pub fn manifest(path: &Path) -> Result<HashMap<String, String>, String> {
    let mut zip = open_archive(path)?;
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
    let Ok(archive) = open_archive(path) else { return false };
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
    let mut archive = open_archive(path)?;
    let mut class = archive.by_name("org/recompile/freej2me/FreeJ2ME.class").map_err(|_| "The standalone Plus entrypoint class is missing.")?;
    let mut signature = [0u8; 4];
    class.read_exact(&mut signature).map_err(|_| "The Plus entrypoint is incomplete.")?;
    if signature != [0xca, 0xfe, 0xba, 0xbe] { return Err("The Plus entrypoint is not a Java class.".into()); }
    Ok(())
}

fn game_fields(path: &Path, archive: &mut ZipArchive<fs::File>) -> Result<HashMap<String, String>, String> {
    let mut fields = match game_manifest(archive) {
        Ok(fields) => fields,
        Err(error) if error == "No supported JAR manifest" => HashMap::new(),
        Err(error) => return Err(error),
    };
    // Some JAD-distributed games supply their application entrypoint and
    // metadata in a matching local descriptor. Expose them to Plus, while
    // legacy_suite() still strictly requires its own JAR manifest and class.
    if entrypoint(&fields).is_none() {
        if let Some(descriptor) = crate::launch::matching_descriptor(path)? {
            let descriptor = manifest_fields(&read_bounded(fs::File::open(descriptor).map_err(|e| e.to_string())?, MANIFEST_LIMIT)?);
            for (name, value) in descriptor {
                fields.entry(name).or_insert(value);
            }
        }
        if fields.is_empty() { return Err("No JAR or descriptor metadata".into()); }
    }
    Ok(fields)
}

pub fn game_from_jar(path: &Path, library: &Library) -> Result<Game, String> {
    let mut archive = open_archive(path)?;
    let fields = game_fields(path, &mut archive)?;
    let midlet = fields.get("midlet-1").map(|v| v.splitn(3, ',').map(str::trim).collect::<Vec<_>>());
    let name = fields.get("midlet-name").filter(|s| !s.is_empty()).cloned()
        .or_else(|| midlet.as_ref().and_then(|v| v.first()).filter(|v| !v.is_empty()).map(|v| (*v).to_string()))
        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    let path = path.to_str().ok_or("Game path is not valid UTF-8")?.to_owned();
    let saved = library.games.get(&path).cloned().unwrap_or_default();
    fn display_text(value: &str) -> String { value.chars().take(512).collect() }
    Ok(Game {
        name: display_text(&name), path, icon: None, vendor: fields.get("midlet-vendor").map(|v| display_text(v)), version: fields.get("midlet-version").map(|v| display_text(v)),
        favorite: saved.favorite, playtime: saved.playtime,
    })
}

// Artwork is deliberately excluded from full scans. A bounded viewport request
// resolves individual icons; cached results are invalidated by file metadata.
fn game_icon(path: &Path) -> Option<String> {
    let mut archive = open_archive(path).ok()?;
    let fields = game_fields(path, &mut archive).ok()?;
    let midlet = fields.get("midlet-1").map(|v| v.splitn(3, ',').map(str::trim).collect::<Vec<_>>());
    let icon_path = fields.get("midlet-icon").map(String::as_str)
        .filter(|s| !s.is_empty()).or_else(|| midlet.as_ref().and_then(|v| v.get(1)).copied());
    icon_path.filter(|s| !s.is_empty()).and_then(|p| {
        let entry = archive.by_name(p.trim_start_matches('/')).ok()?;
        let bytes = read_bounded(entry, ICON_LIMIT).ok()?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.len() < 24 { return None; }
        let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        if w == 0 || h == 0 || w > 1024 || h > 1024 { return None; }
        Some(format!("data:image/png;base64,{}", general_purpose::STANDARD.encode(bytes)))
    })

}

#[derive(Clone, PartialEq, Eq)]
struct Stamp { len: u64, modified: SystemTime }
impl Stamp {
    fn read(path: &Path) -> Option<Self> {
        let metadata = fs::metadata(path).ok()?;
        Some(Self { len: metadata.len(), modified: metadata.modified().ok()? })
    }
}
struct CachedIcon { stamp: Stamp, icon: Option<String>, touched: u64 }

pub(crate) struct IconCache {
    entries: HashMap<PathBuf, CachedIcon>,
    bytes: usize,
    generation: u64,
    max_bytes: usize,
    max_entries: usize,
}
impl Default for IconCache {
    fn default() -> Self { Self::new(8 * 1024 * 1024, 128) }
}
impl IconCache {
    fn new(max_bytes: usize, max_entries: usize) -> Self {
        Self { entries: HashMap::new(), bytes: 0, generation: 0, max_bytes, max_entries }
    }
    // Metadata scans also invalidate descriptor-derived artwork. A sibling
    // JAD/MSD may change, appear or disappear without touching the game JAR,
    // including when the cached result was a missing icon. Keep thumbnail
    // requests cheap between scans instead of rescanning sidecars per icon.
    pub(crate) fn invalidate_for_scan(&mut self) {
        self.entries.clear();
        self.bytes = 0;
        self.generation = 0;
    }

    fn remove(&mut self, key: &Path) {
        if let Some(old) = self.entries.remove(key) {
            self.bytes -= old.icon.as_ref().map(String::len).unwrap_or(0);
        }
    }
    pub fn get(&mut self, path: &Path) -> Option<String> {
        let stamp = Stamp::read(path)?;
        self.generation = self.generation.wrapping_add(1);
        if let Some(existing) = self.entries.get_mut(path) {
            if existing.stamp == stamp {
                existing.touched = self.generation;
                return existing.icon.clone();
            }
        }
        self.remove(path);
        let icon = game_icon(path);
        let bytes = icon.as_ref().map(String::len).unwrap_or(0);
        if bytes > self.max_bytes || self.max_entries == 0 || Stamp::read(path) != Some(stamp.clone()) {
            return icon;
        }
        while self.bytes + bytes > self.max_bytes || self.entries.len() >= self.max_entries {
            if let Some(key) = self.entries.iter().min_by_key(|(_, item)| item.touched).map(|(key, _)| key.clone()) {
                self.remove(&key);
            } else { break; }
        }
        self.bytes += bytes;
        self.entries.insert(path.to_path_buf(), CachedIcon { stamp, icon: icon.clone(), touched: self.generation });
        icon
    }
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
    fn metadata_scans_do_not_transfer_icons_and_cache_is_bounded() {
        use zip::{write::SimpleFileOptions, ZipWriter};
        // A metadata fixture with a PNG header and controlled size, never rendered.
        fn fixture(path: &Path, extra: usize) {
            let mut writer = ZipWriter::new(fs::File::create(path).unwrap());
            writer.start_file("meta-inf/MANIFEST.MF", SimpleFileOptions::default()).unwrap();
            writer.write_all(b"Manifest-Version: 1.0\rMIDlet-1: Synthetic game, /icon.png, demo.Main\r\r").unwrap();
            writer.start_file("demo/Main.class", SimpleFileOptions::default()).unwrap();
            writer.write_all(&[0xca, 0xfe, 0xba, 0xbe]).unwrap();
            writer.start_file("icon.png", SimpleFileOptions::default()).unwrap();
            let mut png = vec![0; 24 + extra];
            png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
            png[16..20].copy_from_slice(&16u32.to_be_bytes());
            png[20..24].copy_from_slice(&16u32.to_be_bytes());
            writer.write_all(&png).unwrap();
            writer.finish().unwrap();
        }
        let root = crate::launch::ScopedDirectory::create(&std::env::temp_dir(), "icons-test").unwrap();
        let original = root.path().join("game.jar");
        fixture(&original, 12000);
        assert_eq!(legacy_suite(&original).unwrap(), "Synthetic game");
        let mut games = Vec::new();
        for i in 0..150 {
            let path = root.path().join(format!("game-{i}.jar"));
            fs::copy(&original, &path).unwrap();
            games.push(game_from_jar(&path, &Library::default()).unwrap());
        }
        assert!(games.iter().all(|g| g.icon.is_none()));
        assert!(serde_json::to_vec(&games).unwrap().len() < 80_000);
        let mut cache = IconCache::new(40_000, 3);
        for game in &games[..10] {
            assert!(cache.get(Path::new(&game.path)).unwrap().starts_with("data:image/png;base64,"));
        }
        assert!(cache.bytes <= 40_000);
        assert!(cache.entries.len() <= 3);
        let old = cache.get(&original).unwrap();
        fixture(&original, 14000);
        assert_ne!(cache.get(&original).unwrap(), old);
        assert!(cache.bytes <= 40_000);
    }
    #[test]
    fn descriptor_only_titles_are_visible_but_legacy_requires_a_manifest() {
        use zip::{write::SimpleFileOptions, ZipWriter};
        let root = crate::launch::ScopedDirectory::create(&std::env::temp_dir(), "descriptor-library").unwrap();
        let jar = root.path().join("Pair.JAR");
        let mut writer = ZipWriter::new(fs::File::create(&jar).unwrap());
        writer.start_file("demo/Main.class", SimpleFileOptions::default()).unwrap();
        writer.write_all(&[0xca, 0xfe, 0xba, 0xbe]).unwrap();
        writer.finish().unwrap();
        fs::write(root.path().join("pair.JAD"), b"MIDlet-1: Invented descriptor title,,demo.Main\n").unwrap();
        let game = game_from_jar(&jar, &Library::default()).unwrap();
        assert_eq!(game.name, "Invented descriptor title");
        assert!(legacy_suite(&jar).is_err());
        let input = crate::launch::prepare_plus_input(&jar, root.path()).unwrap();
        assert!(input.jar.with_extension("jad").is_file());
    }
    #[test]
    fn refreshing_artwork_observes_descriptor_edits_and_cached_absences() {
        use zip::{write::SimpleFileOptions, ZipWriter};
        let root = crate::launch::ScopedDirectory::create(&std::env::temp_dir(), "descriptor-icons").unwrap();
        let jar = root.path().join("demo.jar");
        let jad = root.path().join("demo.jad");
        let msd = root.path().join("demo.msd");
        let mut archive = ZipWriter::new(fs::File::create(&jar).unwrap());
        archive.start_file("META-INF/MANIFEST.MF", SimpleFileOptions::default()).unwrap();
        archive.write_all(b"Manifest-Version: 1.0\r\nMIDlet-Name: Synthetic package\r\n").unwrap();
        archive.start_file("demo/Main.class", SimpleFileOptions::default()).unwrap();
        archive.write_all(&[0xca, 0xfe, 0xba, 0xbe]).unwrap();
        // PNG metadata-only fixtures: different dimensions, no real artwork.
        for (name, width) in [("a.png",16u32), ("b.png",24u32)] {
            archive.start_file(name, SimpleFileOptions::default()).unwrap();
            let mut bytes = [0u8;24];
            bytes[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
            bytes[16..20].copy_from_slice(&width.to_be_bytes());
            bytes[20..24].copy_from_slice(&16u32.to_be_bytes());
            archive.write_all(&bytes).unwrap();
        }
        archive.finish().unwrap();
        let unchanged_jar = Stamp::read(&jar).unwrap();

        let mut cache = IconCache::default();
        assert!(cache.get(&jar).is_none());
        assert_eq!(cache.entries.len(), 1);
        fs::write(&jad, b"MIDlet-1: Synthetic title,/a.png,demo.Main\n").unwrap();
        cache.invalidate_for_scan();
        let first = cache.get(&jar).unwrap();
        assert!(cache.bytes > 0);

        // Same-length descriptor edit, with the JAR's stamp unchanged.
        fs::write(&jad, b"MIDlet-1: Synthetic title,/b.png,demo.Main\n").unwrap();
        assert!(Stamp::read(&jar) == Some(unchanged_jar.clone()));
        cache.invalidate_for_scan();
        assert!(cache.entries.is_empty());
        assert_eq!(cache.bytes, 0);
        let second = cache.get(&jar).unwrap();
        assert_ne!(first, second);

        // Ambiguous sidecars are rejected; resolving ambiguity and removing
        // or re-adding a descriptor must not retain that cached error/absence.
        fs::write(&msd, b"MIDlet-1: Synthetic title,/a.png,demo.Main\n").unwrap();
        cache.invalidate_for_scan();
        assert!(cache.get(&jar).is_none());
        fs::remove_file(&msd).unwrap();
        cache.invalidate_for_scan();
        assert_eq!(cache.get(&jar).unwrap(), second);
        fs::remove_file(&jad).unwrap();
        cache.invalidate_for_scan();
        assert!(cache.get(&jar).is_none());
        fs::write(&jad, b"MIDlet-1: Synthetic title,/a.png,demo.Main\n").unwrap();
        cache.invalidate_for_scan();
        assert_eq!(cache.get(&jar).unwrap(), first);
        assert!(Stamp::read(&jar) == Some(unchanged_jar));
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
