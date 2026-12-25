// Engine-specific command arguments, safe temporary sidecar staging and launch locks.
use crate::library::{has_midlet_entrypoint, manifest, manifest_fields, read_bounded, MANIFEST_LIMIT};
use std::{fs::{self, File, OpenOptions}, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};

static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

pub struct ScopedDirectory { path: PathBuf }
impl ScopedDirectory {
    pub fn create(root: &Path, purpose: &str) -> Result<Self, String> {
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        for _ in 0..100 {
            let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("jarcade-{purpose}-{}-{id}", std::process::id()));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("Unable to allocate a private session directory".into())
    }
    pub fn path(&self) -> &Path { &self.path }
}
impl Drop for ScopedDirectory {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.path); }
}

// The upstream v1.53 standalone launcher calls Java URLDecoder once before
// passing the result to URL/URI. Escape the URI's existing percent escapes
// and literal '+' for that one decoding step. Legacy needs a direct URL.
pub fn plus_cli_arg(file_uri: &str) -> String {
    file_uri.replace('%', "%25").replace('+', "%2B")
}

pub fn java_version_supported(version: &str) -> bool {
    // Oracle/OpenJDK use quoted 1.8.x or modern major versions in -version.
    let Some(token) = version.lines().find(|line| line.starts_with("java version ") || line.starts_with("openjdk version "))
        .and_then(|line| line.split('"').nth(1)) else { return false };
    let parts: Vec<_> = token.split(['.', '-', '+', '_']).collect();
    let number = if parts.first() == Some(&"1") { parts.get(1) } else { parts.first() };
    number.and_then(|part| part.parse::<u16>().ok()).is_some_and(|major| major >= 8)
}

pub struct PlusInput {
    pub jar: PathBuf,
    _staging: Option<ScopedDirectory>,
}

pub(crate) fn matching_descriptor(game: &Path) -> Result<Option<PathBuf>, String> {
    let parent = game.parent().ok_or("Game directory missing")?;
    let stem = game.file_stem().and_then(|s| s.to_str()).ok_or("Unsupported game filename")?;
    let mut descriptors = Vec::new();
    for entry in fs::read_dir(parent).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let Some(extension) = path.extension().and_then(|s| s.to_str()) else { continue };
        if !extension.eq_ignore_ascii_case("jad") && !extension.eq_ignore_ascii_case("msd") { continue; }
        if !path.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case(stem)) { continue; }
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if !kind.is_file() || kind.is_symlink() {
            return Err("The matching sidecar must be an ordinary local file.".into());
        }
        descriptors.push(path);
    }
    if descriptors.len() > 1 { return Err("Multiple matching JAD/MSD descriptors. Keep only the intended sidecar before launching Plus.".into()); }
    Ok(descriptors.pop())
}

pub fn prepare_plus_input(game: &Path, temp_root: &Path) -> Result<PlusInput, String> {
    let Some(descriptor) = matching_descriptor(game)? else {
        return Ok(PlusInput { jar: game.to_path_buf(), _staging: None });
    };
    let descriptor_bytes = read_bounded(File::open(&descriptor).map_err(|e| e.to_string())?, MANIFEST_LIMIT)?;
    // Upstream derives a lower-case .jar path from the descriptor's actual
    // spelling and uses a second URLDecoder internally for the sidecar path.
    // Only repair cases that would otherwise resolve to the wrong file.
    let native_path_ok = game.extension().and_then(|s| s.to_str()) == Some("jar")
        && descriptor.file_stem() == game.file_stem()
        && !descriptor.to_string_lossy().contains('+');
    if native_path_ok {
        return Ok(PlusInput { jar: game.to_path_buf(), _staging: None });
    }
    // A staged basename must not become a different save identity. Require an
    // explicit resolvable MIDlet title/class from either original metadata source.
    let jar_has_identity = manifest(game).map(|fields| has_midlet_entrypoint(game, &fields)).unwrap_or(false);
    let descriptor_has_identity = has_midlet_entrypoint(game, &manifest_fields(&descriptor_bytes));
    if !jar_has_identity && !descriptor_has_identity {
        return Err("Cannot safely normalize this descriptor without a known MIDlet save identity. Rename the matching JAR and sidecar in a backup copy.".into());
    }
    let extension = descriptor.extension().unwrap().to_string_lossy().to_ascii_lowercase();
    let staging = ScopedDirectory::create(temp_root, "plus-input")?;
    if staging.path().to_string_lossy().contains('+') {
        return Err("The temporary directory itself contains '+', which this Plus descriptor loader cannot decode reliably.".into());
    }
    let jar = staging.path().join("game.jar");
    fs::copy(game, &jar).map_err(|e| format!("Could not stage local game: {e}"))?;
    fs::write(staging.path().join(format!("game.{extension}")), descriptor_bytes).map_err(|e| e.to_string())?;
    Ok(PlusInput { jar, _staging: Some(staging) })
}

// A shared Plus profile may have different save identity semantics depending
// on upstream version/descriptor. Conservatively allow one process per profile
// across live launcher instances. OS releases the lock when its holder exits.
pub fn lock_plus_profile(profile: &Path) -> Result<File, String> {
    fs::create_dir_all(profile).map_err(|e| e.to_string())?;
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(profile.join(".jarcade-profile.lock")).map_err(|e| e.to_string())?;
    file.try_lock().map_err(|_| "The FreeJ2ME-Plus profile is in use. Close the other Plus session before launching.".to_string())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn demo_jar(path: &Path) {
        use std::io::Write;
        use zip::{write::SimpleFileOptions, ZipWriter};
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        zip.start_file("META-INF/MANIFEST.MF", SimpleFileOptions::default()).unwrap();
        zip.write_all(b"Manifest-Version: 1.0\r\nMIDlet-1: Synthetic demo,,example.Demo\r\n").unwrap();
        zip.start_file("example/Demo.class", SimpleFileOptions::default()).unwrap();
        zip.write_all(&[0xca, 0xfe, 0xba, 0xbe]).unwrap(); // metadata-only fixture, never executable
        zip.finish().unwrap();
    }

    #[test]
    fn plus_preserves_file_uri_through_upstream_decode() {
        assert_eq!(plus_cli_arg("file:///games/Space%20Name+Test%23%25%C3%A9.jar"),
                   "file:///games/Space%2520Name%2BTest%2523%2525%25C3%25A9.jar");
    }

    #[test]
    fn requires_java_8_or_newer() {
        assert!(java_version_supported("openjdk version \"17.0.21\""));
        assert!(java_version_supported("java version \"1.8.0_341\""));
        assert!(!java_version_supported("java version \"1.7.0_99\""));
        assert!(!java_version_supported("not Java"));
    }

    #[test]
    fn descriptor_pair_normalizes_only_when_needed_and_keeps_originals() {
        let root = ScopedDirectory::create(&std::env::temp_dir(), "test").unwrap();
        let ordinary = root.path().join("My Game.jar");
        let ordinary_jad = root.path().join("My Game.jad");
        demo_jar(&ordinary);
        fs::write(&ordinary_jad, b"MIDlet-1: Synthetic demo,,example.Demo\n").unwrap();
        let normal = prepare_plus_input(&ordinary, root.path()).unwrap();
        assert_eq!(normal.jar, ordinary);
        let unusual = root.path().join("Plus+Test.JAR");
        let sidecar = root.path().join("plus+test.JAD");
        demo_jar(&unusual);
        let jad = b"MIDlet-1: Synthetic demo,,example.Demo\r\n";
        fs::write(&sidecar, jad).unwrap();
        let before = fs::read(&unusual).unwrap();
        let staged = prepare_plus_input(&unusual, root.path()).unwrap();
        assert_eq!(staged.jar.file_name().unwrap(), "game.jar");
        assert_eq!(fs::read(&staged.jar).unwrap(), before);
        assert_eq!(fs::read(staged.jar.with_extension("jad")).unwrap(), jad);
        let directory = staged.jar.parent().unwrap().to_path_buf();
        drop(staged);
        assert!(!directory.exists());
        assert_eq!(fs::read(&unusual).unwrap(), before);
        assert_eq!(fs::read(&sidecar).unwrap(), jad);
        fs::write(root.path().join("Plus+Test.msd"), jad).unwrap();
        assert!(prepare_plus_input(&unusual, root.path()).is_err());
    }

    #[test]
    fn profile_lock_excludes_another_live_launcher() {
        let root = ScopedDirectory::create(&std::env::temp_dir(), "lock-test").unwrap();
        let first = lock_plus_profile(root.path()).unwrap();
        assert!(lock_plus_profile(root.path()).is_err());
        drop(first);
        assert!(lock_plus_profile(root.path()).is_ok());
    }
}
