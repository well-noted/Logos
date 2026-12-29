// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.awt.image.BufferedImage;
import java.io.BufferedOutputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;
import javax.imageio.ImageIO;

/**
 * A recording of a workspace's view under way ({@code workspace.recordFramesStart}, PROTOCOL.md).
 *
 * <p>Each frame is the image NetLogo's own {@code export-view} writes
 * ({@code HeadlessWorkspace.exportView()}), written to a spool file the client names as a PNG
 * after its length (4 bytes, little-endian). The client encodes the spool into a GIF or MP4
 * with the native recorder's encoder once {@code workspace.recordFramesStop} has closed it, so
 * both engines share one encoder and its limits (docs/record-run-netlogo-design.md).
 *
 * <p>When a frame is taken follows the native recorder ({@code recorder.rs}): at every
 * {@code display}; at the end of a tick or command once {@code everyTicks} have passed since
 * the last such frame, or when the progress went back; and at the end of a run unless the
 * last frame was taken at the end of its last iteration. With {@code ticksWithoutDisplay}
 * (the native {@code Every::Auto}) tick frames are taken at each tick until a {@code go}
 * calls {@code display}; {@link #close} then lists them in {@code skip}. Frames past {@code maxFrames}, or
 * once the spool holds {@code maxSpoolBytes}, are counted and not drawn.
 *
 * <p>Taking a frame only reads the world: {@code exportView} draws no random number and runs
 * no NetLogo code, so a run is the same with and without a recording. A frame that fails to
 * draw or write ends the recording (the run goes on) and its message is the summary's error.
 *
 * <p>The display hook calls in on NetLogo's job thread, and the workspace's thread at the end
 * of a command; the workspace's thread waits for the job meanwhile, and the methods are
 * synchronized for {@link #close}, which comes from the request thread.
 */
final class Recording {
    /** Frames when the client gives no {@code maxFrames}: the native recorder's default. */
    static final long DEFAULT_MAX_FRAMES = 600;

    /** The spool's limit when the client gives none. */
    static final long DEFAULT_MAX_SPOOL_BYTES = 1L << 30;

    private final Path spool;
    /** Ticks between tick frames; NaN to take frames only at displays and the end of a run. */
    private final double everyTicks;
    private final long maxFrames;
    private final long maxSpoolBytes;
    private final OutputStream out;

    /** Whether tick frames are taken only for a {@code go} without a {@code display}. */
    private final boolean auto;
    /** A {@code display} since the last end of a tick or command; a {@code go} called it. */
    private boolean displayed;
    private boolean shows;
    /** The tick counter at the last end of a tick or command. */
    private Double ticksSeen;
    /** The spool's frames that are tick frames of an {@code auto} recording. */
    private final List<Long> tickFrames = new ArrayList<>();
    /** Tick frames of an {@code auto} recording left out at a limit. */
    private long droppedTicks;

    private long frames;
    private long dropped;
    private long bytes;
    /** The progress at the last tick frame; null before the first. */
    private Double lastProgress;
    /** Ends of ticks and commands so far, and the one at which the last tick frame was taken. */
    private long calls;
    private long lastTickFrame = -1;
    private boolean closed;
    private String error;

    Recording(Path spool, double everyTicks, boolean auto, long maxFrames, long maxSpoolBytes)
            throws IOException {
        this.spool = spool;
        this.auto = auto && Double.isNaN(everyTicks);
        this.everyTicks = this.auto ? 1 : everyTicks;
        this.maxFrames = maxFrames;
        this.maxSpoolBytes = maxSpoolBytes;
        this.out = new BufferedOutputStream(Files.newOutputStream(spool), 1 << 16);
    }

    /** A {@code display} in the model's code: always a frame. */
    synchronized void atDisplay(Supplier<BufferedImage> view) {
        displayed = true;
        frame(view, false, false);
    }

    /**
     * The end of a tick or command, with how far the run has got (ticks, else iterations;
     * null when there is neither), the tick counter (null before {@code reset-ticks}) and
     * whether it was an iteration of a run: a frame when one is due.
     */
    synchronized void atTick(Supplier<BufferedImage> view, Double progress, Double ticks,
            boolean iteration) {
        calls++;
        boolean wentUp = ticksSeen != null && ticks != null && ticks > ticksSeen;
        ticksSeen = ticks;
        if (displayed && (iteration || wentUp)) {
            shows = true;
        }
        displayed = false;
        if (tickDue(progress)) {
            lastProgress = progress;
            frame(view, true, auto);
        }
    }

    /** An iteration ended part way (an error, a halt): the end of the run takes its state. */
    synchronized void markChanged() {
        calls++;
        shows |= displayed;
        displayed = false;
    }

    /** The end of a run: its final state, unless the last frame is that. */
    synchronized void atEnd(Supplier<BufferedImage> view) {
        if (lastTickFrame != calls) {
            frame(view, true, false);
        }
    }

    /** Whether {@link #atTick} with this progress takes a frame (the native {@code tick_due}). */
    boolean tickDue(Double progress) {
        if (Double.isNaN(everyTicks) || auto && shows || progress == null) {
            return false;
        }
        if (lastProgress == null) {
            return true;
        }
        return progress < lastProgress || progress - lastProgress >= everyTicks;
    }

    /**
     * A frame; {@code held} for a tick frame of an {@code auto} recording, which may be
     * skipped, so it has its own count towards the cap.
     */
    private void frame(Supplier<BufferedImage> view, boolean tick, boolean held) {
        if (closed || error != null) {
            return;
        }
        long counted = held ? frames : frames - tickFrames.size();
        if (counted >= maxFrames || bytes >= maxSpoolBytes) {
            if (held) {
                droppedTicks++;
            } else {
                dropped++;
            }
            return;
        }
        try {
            ByteArrayOutputStream png = new ByteArrayOutputStream(1 << 16);
            if (!ImageIO.write(view.get(), "png", png)) {
                throw new IOException("no PNG writer");
            }
            int n = png.size();
            out.write(new byte[] {(byte) n, (byte) (n >>> 8), (byte) (n >>> 16),
                    (byte) (n >>> 24)});
            png.writeTo(out);
            if (held) {
                tickFrames.add(frames);
            }
            frames++;
            bytes += 4L + n;
            lastTickFrame = tick ? calls : -1;
        } catch (IOException | RuntimeException e) {
            error = "drawing a frame failed: " + e.getMessage();
        }
    }

    /**
     * Closes the spool and says what it holds: {@code spool}, {@code frames}, {@code dropped}
     * (frames left out at a limit), {@code truncated} ("sizeLimit" when the spool's limit
     * stopped it, else null) and {@code error}; and {@code skip}, the spool's frames (from 0)
     * that are not part of the recording, which {@code frames} doesn't count.
     */
    synchronized Map<String, Object> close() {
        if (!closed) {
            closed = true;
            try {
                out.close();
            } catch (IOException e) {
                if (error == null) {
                    error = "writing the frames failed: " + e.getMessage();
                }
            }
        }
        Map<String, Object> r = new LinkedHashMap<>();
        r.put("spool", spool.toString());
        List<Long> skip = shows ? tickFrames : List.of();
        long left = shows ? dropped : dropped + droppedTicks;
        r.put("frames", frames - skip.size());
        r.put("skip", skip);
        r.put("dropped", left);
        r.put("truncated", left > 0 && bytes >= maxSpoolBytes ? "sizeLimit" : null);
        r.put("error", error);
        return r;
    }
}
