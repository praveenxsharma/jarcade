# Engine comparison and maintenance

## Baseline and upstream

Reviewed 25 December 2026 against JArcade release commit
`62ea7247edf76851297e4bbcfff9d788a5b32f1b` and the official upstream
[FreeJ2ME-Plus v1.53 tag](https://github.com/TASEmulators/freej2me-plus/tree/1.53)
(`52b25f75824d247c23e352625be45157bfe87620`, 15 November 2026).

| Item | JArcade baseline | FreeJ2ME-Plus v1.53 |
| --- | --- | --- |
| Engine | Vendored historical FreeJ2ME (318 Java files) | 1,231 Java source files; actively extended J2ME core |
| Launcher | Tauri 2 + React on desktop; external Java/AWT window | Standalone Java/AWT app; separately compiled libretro core |
| Provenance | Original repo headers identify FreeJ2ME, but no upstream revision marker. Bundled binary manifest identifies a Java 8 build, not its exact revision. | Explicit tagged source and documented build artifacts |
| 3D | M3G Graphics3D is largely a stub | Substantially implemented M3G and MascotCapsule software rendering |
| Saves | Historical FreeJ2ME RMS/config | Different format; upstream explicitly warns against cross-compatibility |
| License | GPLv3-or-later source notices; ASM retains its own notice | GPLv3 core and additional dependency licenses |

See upstream [README](https://github.com/TASEmulators/freej2me-plus/blob/1.53/README.md), [release notes](https://github.com/TASEmulators/freej2me-plus/releases/tag/1.53), [build manifest](https://github.com/TASEmulators/freej2me-plus/blob/1.53/build.xml) and [license](https://github.com/TASEmulators/freej2me-plus/blob/1.53/LICENSE). JArcade's vendored FreeJ2ME license was restored from the [original project](https://github.com/hex007/freej2me/blob/master/LICENSE).

## Changes and rationale

- The old build script skipped compilation and could ship stale emulator bytes. JArcade now compiles tracked legacy Java sources with JDK 11+ targeting Java 8 and includes their license notices in the output.
- MIDP [GameCanvas input semantics](https://docs.oracle.com/javame/config/cldc/ref-impl/midp2.0/jsr118/javax/microedition/lcdui/game/GameCanvas.html) distinguish held keys from quick taps since the previous poll. The old implementation cleared all bits when polled and could lose taps. The new small synchronized tracker preserves both, handles overlapping vendor key codes and resets on display/focus changes.
- The AWT painter acquired multiple graphics contexts without disposal and rotated a separate drawing context. It now owns and disposes its frame context, with rotation isolated in a scoped child context. This removes unnecessary per-frame graphics acquisition; exact FPS/memory improvement must still be measured on real hardware.
- The serial callback queue removes a callback before executing it, so one callback exception cannot stall later callbacks.
- Manifest scanning unfolds continuation bytes before UTF-8 decoding, stops after the main attributes, accepts case-insensitive JAR extensions, and bounds manifest/icon sizes and PNG dimensions. Scan work runs off the UI thread. No archive is extracted.
- Favorite, preference and playtime updates are serialized with a write-through temporary file and atomic replacement on supported platforms. Unreadable metadata fails visibly instead of silently replacing it.
- Local JAR paths are validated and encoded as file URLs, not interpolated as shell commands. The launcher retains the default legacy working directory and starts the optional Plus engine in a separate app-data profile directory.
- The launcher retains three theme IDs and uses offline static palettes. No external fonts, background videos or automatic audio playback are required.

## Why Plus is separate

The legacy source revision is not precisely recoverable from the vendored tree. Upstream substantially changed rendering, audio, input, frontends and RMS. Wholesale replacement risks breaking games and saves, and mixing additional GPL/third-party code into the launcher without a clear distribution license would create ambiguity. No Plus code or binary has been copied into this branch. The optional adapter validates the official standalone manifest's main class and implementation title; it is not cryptographic verification.

When a new stable Plus release appears:

1. Inspect upstream release notes, license/dependency changes, runtime requirements and the standalone JAR manifest. Do not select nightly builds automatically.
2. Obtain the standalone release through its official maintainer and verify provided hashes/signatures if available.
3. Back up the existing Plus profile and legacy RMS/config independently. Do not copy one format into the other.
4. Configure the new JAR in Settings and run controls, rotation, suspend/resume, save/reopen, audio and representative legal homebrew gameplay checks.
5. Revert the configured JAR path and restore the backed-up profile if regressions occur. Keep the old engine available until compatibility and save behavior are verified.

A future bundled Plus distribution needs an explicit license compatibility review, corresponding source and notices, a pinned build recipe, a documented migration plan and real-platform regression testing.

## Validation and limits

The production frontend is tested with an invented library in Chromium at 1280, 800 and 380 pixels, including filters, favorite updates, keyboard movement, settings, both engine choices and session lifecycle. Native Java checks use synthetic keys and canvases, not downloaded games. Rust unit tests cover manifest parsing, bounded reads, legacy metadata and the optional Plus manifest contract. GitHub Actions compiles and tests the final branch on Linux/macOS without packaging, publishing or triggering releases.

These checks are not proof of universal J2ME compatibility or a full benchmark. Full native GUI gameplay, 3D graphics, sound, controller behavior, packaging/signing and physical-platform performance require platform-specific follow-up. Windows distribution is not part of the existing release CI and is not claimed here.
