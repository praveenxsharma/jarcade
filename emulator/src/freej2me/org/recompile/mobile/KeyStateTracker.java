/*
 * Part of FreeJ2ME; distributed under GPL-3.0-or-later, see emulator/LICENSE.
 */
package org.recompile.mobile;

/** Tracks both held keys and presses that occurred between game-loop polls. */
final class KeyStateTracker {
    private final java.util.Map<Integer, Integer> held = new java.util.HashMap<Integer, Integer>();
    private int latched;

    synchronized void press(int key, int mask) {
        if (mask == 0 || held.containsKey(key)) return;
        held.put(key, mask);
        latched |= mask;
    }

    synchronized void release(int key) {
        held.remove(key);
    }

    synchronized int read() {
        int state = latched;
        for (int mask : held.values()) state |= mask;
        latched = 0;
        return state;
    }

    synchronized void reset() {
        held.clear();
        latched = 0;
    }
}
