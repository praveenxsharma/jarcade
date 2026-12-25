package org.recompile.mobile;

import java.io.InputStream;
import java.nio.file.*;
import java.util.jar.*;
import java.nio.charset.StandardCharsets;
import javax.microedition.midlet.MIDlet;
import javax.microedition.midlet.MIDletStateChangeException;

/** Metadata and application fixtures authored solely for this test. */
public final class LegacyStartupTest {
    public static final class SyntheticMidlet extends MIDlet {
        protected void startApp() { }
        protected void destroyApp(boolean unconditional) { }
        protected void pauseApp() { }
    }
    public static final class FailingMidlet extends MIDlet {
        protected void startApp() { throw new IllegalStateException("synthetic failure"); }
        protected void destroyApp(boolean unconditional) { }
        protected void pauseApp() { }
    }
    static Path fixture(Path root, String file, String manifestEntry,
                                String field, Class<?> entry, boolean classPresent) throws Exception {
        Path jar = root.resolve(file);
        try (JarOutputStream out = new JarOutputStream(Files.newOutputStream(jar))) {
            out.putNextEntry(new JarEntry(manifestEntry));
            out.write(("Manifest-Version: 1.0\r\n" + field + ": Café Demo,," +
                entry.getName() + "\r\n\r\n").getBytes(StandardCharsets.UTF_8));
            out.closeEntry();
            out.putNextEntry(new JarEntry("synthetic-resource.txt"));
            out.write("demo".getBytes(StandardCharsets.UTF_8));
            out.closeEntry();
            if (classPresent) {
                String className = entry.getName().replace('.', '/') + ".class";
                out.putNextEntry(new JarEntry(className));
                try (InputStream input = entry.getClassLoader().getResourceAsStream(className)) {
                    byte[] buffer = new byte[4096]; int count;
                    while ((count = input.read(buffer)) != -1) out.write(buffer, 0, count);
                }
                out.closeEntry();
            }
        }
        return jar;
    }
    private static void check(boolean result) {
        if (!result) throw new AssertionError("Legacy startup contract");
    }
    public static void main(String[] args) {
        Path dir = null;
        int status = 0;
        try {
            dir = Files.createTempDirectory("jarcade-startup-test");
            Path marker = dir.resolve("ready");
            System.setProperty("jarcade.readyFile", marker.toString());
            try (MIDletLoader loader = new MIDletLoader(new java.net.URL[] {
                fixture(dir, "ok.jar", "meta-inf/MANIFEST.MF", "midlet-1", SyntheticMidlet.class, true).toUri().toURL()
            })) {
                check("Café Demo".equals(loader.name));
                check("demo".equals(new String(loader.getMIDletResourceAsByteArray("synthetic-resource.txt"), StandardCharsets.UTF_8)));
                class TestStream extends java.io.ByteArrayInputStream {
                    boolean closed;
                    TestStream() { super(new byte[]{7, 8}); }
                    public void close() { closed = true; }
                }
                TestStream test = new TestStream();
                check(java.util.Arrays.equals(MIDletLoader.readResourceBytes(test), new byte[]{7,8}) && test.closed);
                loader.start();
                check(Files.isRegularFile(marker));
            }
            Files.delete(marker);
            try (MIDletLoader loader = new MIDletLoader(new java.net.URL[] {
                fixture(dir, "fail.jar", "META-INF/MANIFEST.MF", "MIDlet-1", FailingMidlet.class, true).toUri().toURL()
            })) {
                try { loader.start(); throw new AssertionError("Expected failure"); }
                catch (MIDletStateChangeException expected) {
                    check(!Files.exists(marker));
                    StartupSignal.failed(expected);
                    String diagnostic = new String(Files.readAllBytes(dir.resolve("error.txt")), StandardCharsets.UTF_8);
                    check(diagnostic.contains("synthetic failure"));
                    StartupSignal.failed(new RuntimeException("later error"));
                    check(diagnostic.equals(new String(Files.readAllBytes(dir.resolve("error.txt")), StandardCharsets.UTF_8)));
                }
            }
            try {
                new MIDletLoader(new java.net.URL[] {
                    fixture(dir, "missing.jar", "META-INF/MANIFEST.MF", "MIDlet-1", SyntheticMidlet.class, false).toUri().toURL()
                });
                throw new AssertionError("Missing entrypoint accepted");
            } catch (java.io.IOException expected) { }
            // Transport only: emulate the documented single URLDecoder step of
            // upstream Plus; no upstream games/assets or runtime are required.
            String escaped = "file:///games/Space%2520Name%2BTest%2523%2525%25C3%25A9.jar";
            String restored = java.net.URLDecoder.decode(escaped, "UTF-8");
            check(new java.net.URL(restored).toURI().getPath().equals("/games/Space Name+Test#%é.jar"));
            System.out.println("Legacy manifest, readiness, startup diagnostics and Plus URI transport checks passed");
        } catch (Throwable error) {
            error.printStackTrace();
            status = 1;
        } finally {
            System.clearProperty("jarcade.readyFile");
            if (dir != null) {
                try (DirectoryStream<Path> files = Files.newDirectoryStream(dir)) {
                    for (Path path : files) Files.deleteIfExists(path);
                    Files.delete(dir);
                } catch (Exception ignored) { }
            }
        }
        System.exit(status); // MIDlet Display has a non-daemon timer.
    }
}
