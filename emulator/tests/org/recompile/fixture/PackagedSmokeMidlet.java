package org.recompile.fixture;

import javax.microedition.lcdui.Canvas;
import javax.microedition.lcdui.Display;
import javax.microedition.lcdui.Graphics;
import javax.microedition.midlet.MIDlet;
import javax.microedition.midlet.MIDletStateChangeException;
import javax.microedition.rms.RecordStore;

/** Original, silent test fixture; no commercial JAR, assets or game content. */
public final class PackagedSmokeMidlet extends MIDlet {
    protected void startApp() throws MIDletStateChangeException {
        try {
            RecordStore store = RecordStore.openRecordStore("fixture", true);
            int id = store.addRecord(new byte[]{1, 2, 3}, 0, 3);
            store.closeRecordStore();
            RecordStore reopened = RecordStore.openRecordStore("fixture", false);
            if (reopened.getRecord(id)[2] != 3) throw new IllegalStateException("Save read-back failed");
            reopened.closeRecordStore();
            Display.getDisplay(this).setCurrent(new Canvas() {
                public void paint(Graphics graphics) {
                    graphics.setColor(0xFFFFFF);
                    graphics.fillRect(0, 0, getWidth(), getHeight());
                    graphics.setColor(0);
                    graphics.drawRect(8, 8, 24, 24);
                }
            });
            Thread exit = new Thread(() -> {
                try {
                    java.nio.file.Path marker = java.nio.file.Paths.get(System.getProperty("jarcade.readyFile"));
                    long deadline = System.nanoTime() + 10_000_000_000L;
                    while (!java.nio.file.Files.isRegularFile(marker) && System.nanoTime() < deadline) Thread.sleep(20);
                    if (!java.nio.file.Files.isRegularFile(marker)) System.exit(3);
                    notifyDestroyed();
                } catch (Exception e) { System.exit(3); }
            });
            exit.start();
        } catch (Exception e) { throw new MIDletStateChangeException(e.toString()); }
    }
    protected void pauseApp() { }
    protected void destroyApp(boolean unconditional) { }
}
