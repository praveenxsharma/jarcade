/*
 * Part of FreeJ2ME; distributed under GPL-3.0-or-later, see emulator/LICENSE.
 */
package org.recompile.mobile;

import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.channels.FileChannel;
import java.nio.channels.FileLock;
import java.nio.channels.OverlappingFileLockException;
import java.nio.file.*;

/** Preserve historical directories and on-disk formats while protecting file replacement. */
public final class SaveFiles {
    private SaveFiles() { }

    public static Path suiteDirectory(String area, String suiteName) throws IOException {
        if (!area.equals("rms") && !area.equals("config")) throw new IOException("Unknown save area");
        Path root = Paths.get(Mobile.getPlatform().dataPath + "./" + area).toAbsolutePath().normalize();
        Path requested;
        try { requested = root.resolve(suiteName).normalize(); }
        catch (InvalidPathException e) { throw new IOException("Invalid suite name", e); }
        if (requested.equals(root) || !requested.startsWith(root)) {
            throw new IOException("Suite name escapes its save directory");
        }
        Files.createDirectories(root);
        Path directory = root.toRealPath();
        for (Path item : root.relativize(requested)) {
            directory = directory.resolve(item);
            if (!Files.exists(directory, LinkOption.NOFOLLOW_LINKS)) {
                try { Files.createDirectory(directory); }
                catch (FileAlreadyExistsException ignored) { }
            }
            if (!Files.isDirectory(directory, LinkOption.NOFOLLOW_LINKS)) {
                throw new IOException("Save directory component is not an ordinary directory");
            }
        }
        return directory;
    }

    public static Path recordPath(String suite, String record) throws IOException {
        Path directory = suiteDirectory("rms", suite);
        Path name;
        try { name = Paths.get(record); }
        catch (InvalidPathException e) { throw new IOException("Invalid record store name", e); }
        if (name.isAbsolute() || name.getNameCount() != 1 || record.isEmpty()
            || record.equals(".") || record.equals("..") || record.contains("\\") || record.contains("/")
            || record.startsWith(".jarcade-")) {
            throw new IOException("Invalid record store name");
        }
        Path target = directory.resolve(name);
        if (Files.isSymbolicLink(target)) throw new IOException("Record store is a symbolic link");
        return target;
    }

    public interface Writer { void write(OutputStream output) throws IOException; }

    public static void atomicWrite(Path target, Writer writer) throws IOException {
        if (Files.isSymbolicLink(target)) throw new IOException("Save target is a symbolic link");
        Path pending = Files.createTempFile(target.toAbsolutePath().getParent(), ".jarcade-", ".pending");
        try {
            try (FileOutputStream output = new FileOutputStream(pending.toFile())) {
                writer.write(output);
                output.flush();
                output.getFD().sync();
            }
            // Fail visibly on an unsupported filesystem rather than falling
            // back to truncating/partially replacing the original record.
            Files.move(pending, target, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
        } finally {
            Files.deleteIfExists(pending);
        }
    }

    /** Held by the emulator JVM, so launcher exits do not release a running game's lock. */
    public static final class SuiteLock implements AutoCloseable {
        private final FileChannel channel;
        private final FileLock lock;
        private SuiteLock(FileChannel channel, FileLock lock) { this.channel = channel; this.lock = lock; }
        public static SuiteLock acquire(String suite) throws IOException {
            Path target = suiteDirectory("config", suite).resolve(".jarcade-session.lock");
            if (Files.isSymbolicLink(target)) throw new IOException("Invalid suite lock file");
            FileChannel channel = FileChannel.open(target, StandardOpenOption.CREATE, StandardOpenOption.WRITE,
                LinkOption.NOFOLLOW_LINKS);
            try {
                FileLock lock = channel.tryLock();
                if (lock == null) throw new IOException("Another legacy session already uses this save namespace");
                return new SuiteLock(channel, lock);
            } catch (OverlappingFileLockException e) {
                channel.close();
                throw new IOException("Another legacy session already uses this save namespace", e);
            } catch (IOException | RuntimeException e) {
                channel.close();
                throw e;
            }
        }
        public void close() throws IOException {
            try { lock.release(); } finally { channel.close(); }
        }
    }
}
