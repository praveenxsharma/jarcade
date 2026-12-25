package org.recompile.mobile;

public final class KeyStateTest {
    private static void check(int expected, int actual) {
        if (expected != actual) throw new AssertionError(expected + " != " + actual);
    }
    public static void main(String[] args) {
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
        System.out.println("Key-state regression checks passed");
    }
}
