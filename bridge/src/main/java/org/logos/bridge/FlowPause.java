// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.util.concurrent.TimeUnit;

/**
 * Watch the flow's pause (PROTOCOL.md section 5.2, {@code workspace.flowPause}): after the
 * model prints a line that starts with the client's marker, the thread that printed it waits
 * the time the client set, so the client can follow the model's steps one at a time. The
 * model's code has no pause of its own.
 *
 * <p>A new setting ends a pause in progress. {@link #hold} ends it too and lets no pause
 * start until {@link #release}: a stopped run then finishes its iteration at once.
 */
final class FlowPause {
    private long nanos;
    private String mark;
    /** Counts the changes that end a pause in progress. */
    private long ends;
    private boolean held;

    synchronized void set(double seconds, String mark) {
        this.nanos = seconds > 0 ? (long) (seconds * 1e9) : 0;
        this.mark = mark;
        ends++;
        notifyAll();
    }

    synchronized void hold() {
        held = true;
        ends++;
        notifyAll();
    }

    synchronized void release() {
        held = false;
    }

    /** Called with each text the model prints, on the thread that printed it. */
    synchronized void after(String text) {
        if (held || nanos <= 0 || mark == null || mark.isEmpty() || !text.startsWith(mark)) {
            return;
        }
        long seen = ends;
        long deadline = System.nanoTime() + nanos;
        while (ends == seen) {
            long left = deadline - System.nanoTime();
            if (left <= 0) {
                return;
            }
            try {
                TimeUnit.NANOSECONDS.timedWait(this, left);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                return;
            }
        }
    }
}
