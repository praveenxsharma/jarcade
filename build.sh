#!/usr/bin/env bash
# Compile the bundled legacy AWT engine, instead of silently shipping a stale jar.
set -euo pipefail
cd "$(dirname "$0")"
command -v javac >/dev/null || { echo "Install JDK 11+ (javac is required)." >&2; exit 1; }
command -v jar >/dev/null || { echo "Install JDK 11+ (jar is required)." >&2; exit 1; }
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/classes" src-tauri/resources
find emulator/src/freej2me -type f -name '*.java' | LC_ALL=C sort > "$work/sources"
javac --release 8 -encoding UTF-8 -d "$work/classes" @"$work/sources"
find emulator/tests -type f -name '*.java' | LC_ALL=C sort > "$work/tests"
mkdir -p "$work/tests-classes"
javac --release 8 -encoding UTF-8 -cp "$work/classes" -d "$work/tests-classes" @"$work/tests"
java -Djava.awt.headless=true -cp "$work/classes:$work/tests-classes" org.recompile.mobile.KeyStateTest
java -Djava.awt.headless=true -cp "$work/classes:$work/tests-classes" org.recompile.mobile.LegacyStartupTest
java -Djava.awt.headless=true -cp "$work/classes:$work/tests-classes" org.recompile.mobile.LegacySaveTest
java -Djava.awt.headless=true -cp "$work/classes:$work/tests-classes" org.recompile.freej2me.FramePacerTest
mkdir -p "$work/classes/META-INF"
cp emulator/LICENSE "$work/classes/META-INF/LICENSE-FreeJ2ME.txt"
jar cfe "$work/freej2me.jar" org.recompile.freej2me.FreeJ2ME -C "$work/classes" .
mv "$work/freej2me.jar" src-tauri/resources/freej2me.jar
echo "Built src-tauri/resources/freej2me.jar from the tracked sources."
