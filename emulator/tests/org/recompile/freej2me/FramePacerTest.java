package org.recompile.freej2me;

import java.awt.EventQueue;

public final class FramePacerTest {
    public static void main(String[] args) {
        int status = 0;
        try {
            FramePacer pacer = new FramePacer();
            long start = System.nanoTime();
            for (int i=0; i<4; i++) pacer.pace(30);
            // Four monotonic deadlines at 30 FPS, not four sleep calls in paint.
            if (System.nanoTime() - start < 100_000_000L) throw new AssertionError("FPS cap not respected");
            EventQueue.invokeAndWait(() -> {
                long before = System.nanoTime();
                pacer.pace(1);
                if (System.nanoTime() - before >= 750_000_000L) throw new AssertionError("EDT was throttled");
            });
            pacer.pace(0); // auto mode
            System.out.println("Frame pacing respects worker cap and never sleeps on EDT");
        } catch (Throwable e) { e.printStackTrace(); status = 1; }
        System.exit(status);
    }
}
