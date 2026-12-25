/*
 * Part of FreeJ2ME; distributed under GPL-3.0-or-later, see emulator/LICENSE.
 */
package org.recompile.mobile;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.nio.file.StandardOpenOption;

/** Optional launcher handshake, written only after startApp returns successfully. */
public final class StartupSignal {
    static void ready() throws IOException {
        String path = System.getProperty("jarcade.readyFile");
        if (path != null && !path.isEmpty()) {
            Files.write(Paths.get(path), new byte[] { 1 }, StandardOpenOption.CREATE_NEW);
        }
    }

    /** First startup failure only; the launcher reads this bounded diagnostic. */
    public static void failed(Throwable failure) {
        String path = System.getProperty("jarcade.readyFile");
        if (path == null || path.isEmpty()) return;
        Throwable cause = failure;
        for (int i = 0; i < 8 && cause.getCause() != null && cause.getCause() != cause; i++) cause = cause.getCause();
        String message = "Legacy startup failed: " + cause.toString();
        if (message.length() > 1024) message = message.substring(0, 1024);
        try {
            Files.write(Paths.get(path).resolveSibling("error.txt"),
                message.getBytes(java.nio.charset.StandardCharsets.UTF_8), StandardOpenOption.CREATE_NEW);
        } catch (IOException ignored) { }
    }
}
