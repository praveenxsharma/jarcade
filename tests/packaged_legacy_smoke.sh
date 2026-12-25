#!/usr/bin/env bash
# Exercise the exact packaged JVM resource with a synthetic, silent AWT MIDlet.
set -euo pipefail
cd "$(dirname "$0")/.."
package="$(find src-tauri/target/release/bundle/deb -type f -name '*.deb' -print -quit)"
test -n "$package"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
dpkg-deb -x "$package" "$work/package"
engine="$(find "$work/package" -type f -name 'freej2me.jar' -print -quit)"
test -n "$engine"
jar tf "$engine" > "$work/entries"
grep -qx 'META-INF/LICENSE-FreeJ2ME.txt' "$work/entries"
mkdir "$work/classes"
javac --release 8 -encoding UTF-8 -cp "$engine" -d "$work/classes" emulator/tests/org/recompile/fixture/PackagedSmokeMidlet.java
printf 'Manifest-Version: 1.0\r\nMIDlet-1: JArcade Synthetic Smoke,,org.recompile.fixture.PackagedSmokeMidlet\r\n\r\n' > "$work/manifest"
jar cfm "$work/smoke.jar" "$work/manifest" -C "$work/classes" .
(
  cd "$work"
  timeout 30 xvfb-run -a java "-Djarcade.readyFile=$work/ready" -jar "$engine" "file://$work/smoke.jar"
)
test -s "$work/ready"
test -s "$work/rms/JArcade Synthetic Smoke/fixture"
echo "Packaged legacy JAR launched AWT, reached readiness and saved/reopened a synthetic record"
