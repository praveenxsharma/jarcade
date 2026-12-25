package org.recompile.mobile;

import java.io.*;
import java.nio.file.*;
import java.util.Arrays;
import java.util.Comparator;
import java.util.concurrent.TimeUnit;
import javax.microedition.rms.RecordStore;
import javax.microedition.rms.RecordStoreException;

public final class LegacySaveTest {
    static final String SUITE = "Café Demo";
    static void check(boolean okay) { if (!okay) throw new AssertionError("Save regression"); }
    private static MobilePlatform platform(Path dir) {
        MobilePlatform platform = new MobilePlatform(16, 16);
        Mobile.setPlatform(platform);
        platform.dataPath = dir.toString() + File.separator;
        return platform;
    }

    public static void main(String[] args) throws Exception {
        if (args.length > 0) {
            platform(Paths.get(args[0]));
            try (SaveFiles.SuiteLock lock = SaveFiles.SuiteLock.acquire(SUITE)) {
                System.exit(2); // unexpectedly obtained a held lock
            } catch (IOException expected) { System.exit(0); }
        }
        Path dir = Files.createTempDirectory("jarcade-legacy-save-test");
        try {
            MobilePlatform platform = platform(dir);
            Path jar = LegacyStartupTest.fixture(dir, "synthetic.jar", "META-INF/MANIFEST.MF",
                "MIDlet-1", LegacyStartupTest.SyntheticMidlet.class, true);
            platform.loader = new MIDletLoader(new java.net.URL[]{jar.toUri().toURL()});

            try (SaveFiles.SuiteLock lock = SaveFiles.SuiteLock.acquire(SUITE)) {
                String executable = Paths.get(System.getProperty("java.home"), "bin",
                    System.getProperty("os.name").startsWith("Windows") ? "java.exe" : "java").toString();
                Process child = new ProcessBuilder(executable, "-Djava.awt.headless=true", "-cp",
                    System.getProperty("java.class.path"), LegacySaveTest.class.getName(), dir.toString())
                    .inheritIO().start();
                if (!child.waitFor(20, TimeUnit.SECONDS)) { child.destroyForcibly(); throw new AssertionError("Lock probe timed out"); }
                check(child.exitValue() == 0);
            }
            try (SaveFiles.SuiteLock lock = SaveFiles.SuiteLock.acquire(SUITE)) { }

            // A byte-for-byte legacy format fixture: version/next/count/length/payload.
            Path target = SaveFiles.recordPath(SUITE, "demo");
            byte[] original = {0, 1, 0, 2, 0, 1, 0, 3, 9, 8, 7};
            Files.write(target, original);
            try {
                SaveFiles.atomicWrite(target, out -> { out.write(99); throw new IOException("synthetic write failure"); });
                throw new AssertionError("Injected failure was swallowed");
            } catch (IOException expected) { check(Arrays.equals(Files.readAllBytes(target), original)); }

            RecordStore a = RecordStore.openRecordStore("demo", false);
            RecordStore b = RecordStore.openRecordStore("demo", false);
            check(a == b && Arrays.equals(a.getRecord(1), new byte[]{9, 8, 7}));
            a.setRecord(1, new byte[]{4, 5}, 0, 2);
            a.closeRecordStore();
            check(b.addRecord(new byte[]{6}, 0, 1) == 2);
            try { RecordStore.deleteRecordStore("demo"); throw new AssertionError("Deleted open store"); }
            catch (RecordStoreException expected) { }
            b.closeRecordStore();
            try { a.setRecord(1, new byte[]{1}, 0, 1); throw new AssertionError("Closed stale handle wrote data"); }
            catch (RecordStoreException expected) { }

            RecordStore reopened = RecordStore.openRecordStore("demo", false);
            check(Arrays.equals(reopened.getRecord(1), new byte[]{4,5}));
            check(Arrays.equals(reopened.getRecord(2), new byte[]{6}));
            check(reopened.getNextRecordID() == 3);
            reopened.closeRecordStore();

            Path corrupt = SaveFiles.recordPath(SUITE, "corrupt");
            byte[] incomplete = {0,1,0,2,0,1,0,5,1};
            Files.write(corrupt, incomplete);
            try { RecordStore.openRecordStore("corrupt", false); throw new AssertionError("Truncated store accepted"); }
            catch (RecordStoreException expected) { check(Arrays.equals(Files.readAllBytes(corrupt), incomplete)); }
            try { SaveFiles.recordPath(SUITE, "../outside"); throw new AssertionError("Escaping record accepted"); }
            catch (IOException expected) { }
            platform.loader.close();
            System.out.println("Legacy RMS format, rollback, shared handles and cross-JVM lock checks passed");
        } finally {
            try (java.util.stream.Stream<Path> files = Files.walk(dir)) {
                Path[] ordered = files.sorted(Comparator.reverseOrder()).toArray(Path[]::new);
                for (Path path : ordered) Files.deleteIfExists(path);
            }
        }
    }
}
