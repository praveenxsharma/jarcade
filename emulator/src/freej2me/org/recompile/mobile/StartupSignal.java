/*
 * Part of FreeJ2ME; distributed under GPL-3.0-or-later, see emulator/LICENSE.
 */
package org.recompile.mobile;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.nio.file.StandardOpenOption;

/** Optional launcher handshake, written only after startApp returns successfully. */
final class StartupSignal {
    static void ready() throws IOException {
        String path = System.getProperty("jarcade.readyFile");
        if (path != null && !path.isEmpty()) {
            Files.write(Paths.get(path), new byte[] { 1 }, StandardOpenOption.CREATE_NEW);
        }
    }
}
