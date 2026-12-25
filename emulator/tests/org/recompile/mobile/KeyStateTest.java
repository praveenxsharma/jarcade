package org.recompile.mobile;

public final class KeyStateTest {
    private static void check(int expected, int actual) {
        if (expected != actual) throw new AssertionError(expected + " != " + actual);
    }
    private static final class TestCanvas extends javax.microedition.lcdui.game.GameCanvas {
        int presses, releases, repeats;
        TestCanvas() { this(false); }
        TestCanvas(boolean suppress) { super(suppress); }
        public void keyPressed(int key) { presses++; }
        public void keyReleased(int key) { releases++; }
        public void keyRepeated(int key) { repeats++; }
    }
    public static void main(String[] args) {
        try { run(); } catch (Throwable error) { error.printStackTrace(); System.exit(1); }
    }
    private static int GameCanvasUp() { return javax.microedition.lcdui.Canvas.UP; }
    private static void run() {
        PhysicalKeys physical = new PhysicalKeys();
        if (physical.press(1, 50).kind != PhysicalKeys.Kind.FIRST) throw new AssertionError();
        if (physical.press(2, 50).kind != PhysicalKeys.Kind.ALIAS) throw new AssertionError();
        check(0, physical.release(1));
        if (physical.press(2, 99).kind != PhysicalKeys.Kind.REPEAT) throw new AssertionError();
        check(50, physical.release(2));
        physical.press(3, 51); physical.press(4, 52);
        check(2, physical.clear().size());
        check(0, physical.release(3));
        KeyStateTracker tracker = new KeyStateTracker();
        tracker.press(1, 2);
        check(2, tracker.read());
        check(2, tracker.read());
        tracker.press(2, 2);
        tracker.release(1);
        check(2, tracker.read());
        tracker.release(2);
        check(0, tracker.read());
        tracker.press(3, 8);
        tracker.release(3);
        check(8, tracker.read());
        check(0, tracker.read());
        tracker.press(3, 8);
        tracker.press(4, 16);
        check(24, tracker.read());
        tracker.reset();
        check(0, tracker.read());
        MobilePlatform platform = new MobilePlatform(16, 16);
        Mobile.setPlatform(platform);
        // Input may arrive while the emulator window is opening, before a display exists.
        platform.keyPressed(Mobile.KEY_NUM2);
        platform.keyReleased(Mobile.KEY_NUM2);
        platform.pointerPressed(0, 0);
        javax.microedition.lcdui.Display display = new javax.microedition.lcdui.Display();
        TestCanvas canvas = new TestCanvas();
        display.setCurrent(canvas);
        int fire = javax.microedition.lcdui.game.GameCanvas.FIRE_PRESSED;
        int up = javax.microedition.lcdui.game.GameCanvas.UP_PRESSED;
        platform.keyPressed(Mobile.NOKIA_SOFT3);
        check(fire, canvas.getKeyStates());
        check(fire, canvas.getKeyStates());
        platform.keyReleased(Mobile.NOKIA_SOFT3);
        check(0, canvas.getKeyStates());
        Mobile.siemens = true;
        platform.keyPressed(Mobile.SIEMENS_UP);
        platform.keyReleased(Mobile.SIEMENS_UP);
        check(up, canvas.getKeyStates());
        check(0, canvas.getKeyStates());
        check(GameCanvasUp(), canvas.getGameAction(Mobile.SIEMENS_UP));
        check(Mobile.SIEMENS_UP, canvas.getKeyCode(GameCanvasUp()));
        check(0, canvas.getGameAction(Mobile.SIEMENS_SOFT1));
        Mobile.siemens = false;
        Mobile.motorola = true;
        platform.keyPressed(Mobile.MOTOROLA_FIRE);
        check(fire, canvas.getKeyStates());
        check(javax.microedition.lcdui.Canvas.DOWN, canvas.getGameAction(Mobile.MOTOROLA_DOWN));
        check(Mobile.MOTOROLA_DOWN, canvas.getKeyCode(javax.microedition.lcdui.Canvas.DOWN));
        display.setCurrent(new TestCanvas());
        check(0, canvas.getKeyStates());
        Mobile.motorola = false;
        TestCanvas pollingOnly = new TestCanvas(true);
        display.setCurrent(pollingOnly);
        platform.keyPressed(Mobile.KEY_NUM5);
        platform.keyRepeated(Mobile.KEY_NUM5);
        platform.keyReleased(Mobile.KEY_NUM5);
        check(fire, pollingOnly.getKeyStates());
        check(0, pollingOnly.presses);
        check(0, pollingOnly.repeats);
        check(0, pollingOnly.releases);
        // A soft key is not a defined game action; it still generates callbacks.
        platform.keyPressed(Mobile.NOKIA_SOFT1);
        platform.keyReleased(Mobile.NOKIA_SOFT1);
        check(1, pollingOnly.presses);
        check(1, pollingOnly.releases);
        System.out.println("Key-state regression checks passed");
        System.exit(0); // Display uses a non-daemon timer.
    }
}
