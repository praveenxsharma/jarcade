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

## Review follow-up: concrete fixes

- **Keyboard activation:** Tab focus and arrow navigation select the focused title; Enter launches its exact path. Regression uses two invented titles so a mismatch is observable.
- **Legacy startup:** the scanner and JVM recognize the historical manifest entry names, handle folded attributes and case consistently, verify the declared MIDlet class, and reject failed startup with a nonzero process status. A launcher-private readiness marker is written only after successful `startApp`; the first bounded diagnostic is retained on failure. Legacy playtime starts at readiness, not merely Java process creation.
- **Plus path/sidecars:** the official v1.53 standalone code removes one URL-encoding layer on its argument, so JArcade preserves each existing percent escape and literal plus through that decode. A matching JAD/MSD is used without editing source files. Case-mismatched or plus-containing descriptor paths may require private ephemeral copies under normalized paired names; an explicit resolvable MIDlet identity is required to avoid a new filename-derived save namespace. Multiple matching descriptors fail clearly. No Plus binary or copyrighted application is downloaded or bundled. Runtime manifest title/class presence checks are compatibility checks, not security attestations.
- **Save durability:** the bundled AWT JVM holds an OS lock for the entire lifetime of its historical configuration/RMS suite namespace, even if the launcher closes. In-app duplicate canonical paths and matching legacy suite namespaces are refused. The Plus profile is exclusively held by the live managed launcher process. Legacy RMS retains the original big-endian unsigned-16-bit header and record layout, original paths and original filenames for valid stores. Record/config replacements use synced sibling temporary files and atomic rename; invalid, truncated, over-limit or escaping record paths fail rather than overwriting the original. Open handles for the same RMS store share their state. Older broken records, deliberately escaping paths, or filesystems without atomic replacement are not automatically converted. Back up data before installing new builds.
- **Input and frame pacing:** Canvas callbacks and GameCanvas polling now share one vendor-aware action map; the AWT host tracker separates physical aliases and releases game keys at focus/menu changes. Worker-thread FPS pacing uses monotonic deadlines rather than sleeping in AWT repaint; archive streams are closed after their historical in-memory reads. The unit pacing probe checks a 30-FPS interval and no EDT sleep; it is not a native FPS, audio or RAM benchmark.
- **Large library:** bounded metadata scans no longer embed icon data. A viewport requests at most 12 PNG icons per call; the native cache caps encoded artwork at 8 MiB and 128 entries, invalidates entries by file size/time, and limits each archive to 256 MiB and 20,000 entries. The launcher renders at most 36 cards per page. A normal game exit refreshes metadata only; overlapping full scans are coalesced. The synthetic Rust test scans 150 invented jars; the browser test exercises 1,500 invented titles. Actual large game collections can vary in disk/ZIP complexity.
- **Distribution hygiene:** obsolete tracked SDL/libretro executables and object files were removed; their source and Makefiles remain available for separately validated frontend builds. The desktop AWT JAR still compiles from sources with the supplied GPL and ASM notices. The launcher does not register unused native filesystem/opener plugins or grant opener access, and unused frontend packages were removed. The native lockfile retains some build dependencies for a separate, lock-aware supply-chain review. No top-level launcher license is inferred; an owner-approved license and a full dependency/third-party notices audit remain prerequisites before broader redistribution.
- **Build gate:** Codex CI produces a local Linux deb only inside the validation runner, checks the actual bundled JAR and license, then runs a purpose-written silent AWT MIDlet under Xvfb that verifies readiness and writes/reopens synthetic RMS. The macOS build remains mandatory; a hosted-runner cancellation is a CI infrastructure failure, not proof of a passed or failed Mac build. The publishing workflow explicitly requires the release branch even when manually dispatched.

## Validation and limits

The production frontend smoke test uses invented libraries in Chromium at 1280, 800 and 380 pixels, including filters, favorite updates, focused keyboard activation, settings, both engine choices, a 1,500-title collection and session error persistence. Native Java checks use synthetic keys, canvases, startup and record fixtures, not downloaded games. Rust unit tests cover standard/alternate manifests, descriptor-only entries, bounded metadata and artwork, legacy library schema, optional Plus manifest/URI contracts and profile locking. CI runs actual JDK compilation, locked Rust tests and native Tauri builds; only the Linux validation job creates a local package to examine and smoke-test, never a release.

These checks are not proof of universal J2ME compatibility or a full benchmark. Synthetic packaged AWT startup does not prove full native Tauri interaction or commercial-game compatibility. Real-game testing, 3D graphics, sound, controller behavior, signing, platform GUI interaction, and physical-device performance require legal representative user-owned test materials and platform-specific follow-up. The optional external Plus engine is not executed by our tests. The profile lock protects concurrent managed sessions, but cannot police external launches of the upstream engine or guarantee a lock persists if the launcher itself is forcibly killed. Windows distribution is not part of the existing release CI and is not claimed here.
