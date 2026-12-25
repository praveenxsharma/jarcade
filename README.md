# JArcade

An offline desktop launcher for your legally obtained Java ME applications. It uses a Tauri 2 shell, React interface, and native JVM emulator windows.

## Getting started

- Install a supported JDK (17 recommended), Node.js 22+, and stable Rust.
- Install your platform's [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).
- Run `npm ci`, then `npm run tauri dev`. The build step compiles the legacy engine from source and runs its synthetic input checks.
- Add JAR files to Documents/JArcade/games, or set an existing absolute directory in Settings. An existing relative `../games` directory is still recognized when the Documents location does not exist.
- Search, sort, favorite, and launch titles from your local library. No registration or network service is needed.

## Choose your engine

**Legacy FreeJ2ME** is included and remains the default. It continues to use the process's existing working directory for its original RMS saves and per-game config.

For improved compatibility, obtain the official standalone [FreeJ2ME-Plus release](https://github.com/TASEmulators/freej2me-plus/releases/tag/1.53) from its maintainers. Point Settings to your trusted `freej2me_plus.jar` (not its libretro JAR); then select **FreeJ2ME-Plus** from a game's launch-engine menu. Confirm the origin of any binary before running it. A matching manifest is a compatibility check, not a signature or safety attestation.

Plus uses its own directory under JArcade's app data: `engines/freej2me-plus/`. Legacy RMS/config formats and Plus formats are not interchangeable. Nothing is migrated or overwritten by choosing Plus.

Java ME apps run as JVM processes under your account. The launcher is not a sandbox. Use trusted application JARs only.

## Build and validation

```sh
npm ci
bash build.sh
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run tauri build -- --no-bundle
```

For the browser-only smoke test, install Python Playwright 1.62.0 and its Chromium browser, build the frontend, and run `python3 tests/browser_smoke.py`. It uses invented game metadata and a mock native bridge, not real game files.

The Codex branch has a build-only CI workflow; it does not create releases, publish binaries or merge the release branch. See [engine research and maintenance notes](docs/ENGINE_RESEARCH.md).

The vendored FreeJ2ME source is distributed under GPLv3 or later where specified in its source headers; the associated original license and ASM third-party notices are in [emulator/LICENSE](emulator/LICENSE). This does not assert a license for the separately authored launcher. FreeJ2ME-Plus remains a separately obtained component.
