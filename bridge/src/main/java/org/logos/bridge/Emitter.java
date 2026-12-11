// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.io.IOException;

/** Builds one binary frame of a stream. */
@FunctionalInterface
interface FrameSource {
    byte[] frame(long sequence, double ticks);
}

/**
 * Sends one stream's frames during a run (view or agent state). Each stream has its own
 * sequence numbers, starting at 0 with the state before the first iteration. With
 * {@code onTicks}, a frame is sent only when the tick counter changed since the last one
 * (NetLogo's "on ticks" view updates).
 */
final class Emitter {
    private final Workspaces.Outbox outbox;
    final Stream rate;
    private final FrameSource source;
    private long sequence;
    private double lastProgress;
    private double lastTicks = Double.NaN;
    private long nextDue;
    private long lastIteration;

    /** {@code previous}: the emitter this one replaces, whose numbering it continues. */
    Emitter(Workspaces.Outbox outbox, Stream rate, FrameSource source, Emitter previous) {
        this.outbox = outbox;
        this.rate = rate;
        this.source = source;
        if (previous != null) {
            sequence = previous.sequence;
            lastProgress = previous.lastProgress;
            lastTicks = previous.lastTicks;
            lastIteration = previous.lastIteration;
        }
        nextDue = System.nanoTime();
    }

    void first(Handle h) throws IOException {
        send(h);
        nextDue = System.nanoTime() + rate.minIntervalNanos();
        lastIteration = 0;
    }

    void afterIteration(Handle h, long iterations, double progress) throws IOException {
        long now = System.nanoTime();
        if (progress - lastProgress < rate.everyTicks() || now < nextDue) {
            return;
        }
        if (rate.onTicks()) {
            double t = h.ws.world().ticks();
            if (t == lastTicks || (Double.isNaN(lastTicks) && t < 0)) {
                return;
            }
        }
        send(h);
        lastProgress = progress;
        lastIteration = iterations;
        // Due times advance by a fixed interval, so the average rate reaches maxFps even
        // when frames can only be sent at iteration boundaries. After falling behind (a
        // slow iteration) the schedule restarts from now rather than sending a burst.
        nextDue += rate.minIntervalNanos();
        if (nextDue < now) {
            nextDue = now + rate.minIntervalNanos();
        }
    }

    /**
     * A frame at a {@code display} inside an iteration, when the stream's interval has
     * passed. It shows the world part way, whatever the tick counter, so {@code everyTicks}
     * and {@code onTicks} don't hold it back; the iteration's own frame follows as usual.
     */
    void atDisplay(Handle h) throws IOException {
        long now = System.nanoTime();
        if (now < nextDue) {
            return;
        }
        send(h);
        nextDue = now + rate.minIntervalNanos();
    }

    void last(Handle h, long iterations) throws IOException {
        if (lastIteration != iterations) {
            send(h);
        }
    }

    private void send(Handle h) throws IOException {
        double t = h.ws.world().ticks();
        lastTicks = t < 0 ? Double.NaN : t;
        outbox.binary(source.frame(sequence++, t < 0 ? Double.NaN : t));
    }
}
