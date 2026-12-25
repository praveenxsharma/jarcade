/*
 * Part of FreeJ2ME; distributed under GPL-3.0-or-later, see emulator/LICENSE.
 */
package org.recompile.freej2me;

import java.awt.EventQueue;
import java.util.concurrent.locks.LockSupport;

/** Time game-loop calls without sleeping in paint or the window event thread. */
final class FramePacer {
    private int lastLimit;
    private long lastDeadline;

    void pace(int fps) {
        if (EventQueue.isDispatchThread()) return;
        paceWorker(fps);
    }

    private synchronized void paceWorker(int fps) {
        if (fps <= 0) { lastLimit = 0; lastDeadline = 0; return; }
        long period = 1_000_000_000L / Math.max(1, fps);
        if (period <= 0) return;
        long now = System.nanoTime();
        long target;
        if (lastLimit != fps || lastDeadline == 0) target = now + period;
        else {
            target = lastDeadline + period;
            if (now - target >= period) target = now; // no burst of missed deadlines
        }
        lastLimit = fps;
        lastDeadline = target;
        while (target - (now = System.nanoTime()) > 0 && !Thread.currentThread().isInterrupted()) {
            LockSupport.parkNanos(target - now);
        }
    }
}
