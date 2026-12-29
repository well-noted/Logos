// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.awt.image.BufferedImage;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import javax.imageio.ImageIO;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/**
 * Recording the view on NetLogo ({@code workspace.recordFramesStart} and
 * {@code workspace.recordFramesStop}): when frames are taken, that they are NetLogo's own
 * {@code export-view}, and that a run is the same with and without a recording.
 */
class RecordTest {
    private static final Path AA4 = Path.of(System.getProperty("logos.corpus"),
            "own", "aa4-combined", "AA4-Combined.nlogox");
    private static final Path LIBRARY = Path.of(System.getProperty("netlogo.models.dir"),
            "Sample Models");

    /** Turtles that move at random, change color and show labels, with two displays a tick. */
    private static final String DISPLAYS = """
            to setup
              clear-all
              create-turtles 30 [ setxy random-xcor random-ycor set color one-of [15 105 55]
                set label who ]
              ask n-of 10 patches [ set pcolor random 140 ]
              reset-ticks
            end
            to go
              ask turtles [ rt random 90 lt random 90 fd 1 ]
              display
              ask turtles [ if random 10 = 0 [ set color random 140 ] ]
              display
              tick
            end
            """;

    /** Turtles that draw with their pens and stamp, in the drawing layer. */
    private static final String PENS = """
            to setup
              clear-all
              create-turtles 8 [ set color 5 + 10 * who pen-down ]
              reset-ticks
            end
            to go
              ask turtles [ rt random-float 60 - 30 fd 0.7 if random 5 = 0 [ stamp ] ]
              if ticks mod 7 = 0 [ ask one-of patches [ set pcolor random 140 ] ]
              if ticks mod 11 = 0 [ ask one-of turtles [ pen-erase ] ]
              tick
            end
            """;

    /** A world that is not the default size, not wrapped, with diffusion and a display. */
    private static final String WIDE = """
            patches-own [heat]
            to setup
              clear-all
              ask patches [ set heat random-float 100 ]
              ask n-of 6 patches [ sprout 1 [ set size 2 ] ]
              reset-ticks
            end
            to go
              diffuse heat 0.5
              ask patches [ set pcolor scale-color red heat 0 100 ]
              ask turtles [ rt random 40 fd random-float 1 ]
              display
              tick
            end
            """;

    private static Map<String, Object> params(Object... kv) {
        Map<String, Object> m = new LinkedHashMap<>();
        for (int i = 0; i < kv.length; i += 2) {
            m.put((String) kv[i], kv[i + 1]);
        }
        return m;
    }

    /** A model whose view is 41 by 21 patches of 6 pixels, from 0 and -10, not wrapped. */
    private static String wideModel(String code) {
        return """
                <?xml version="1.0" encoding="utf-8"?>
                <model version="NetLogo 7.0.4" snapToGrid="false">
                  <code><![CDATA[%s]]></code>
                  <widgets>
                    <view x="0" wrappingAllowedX="false" y="0" frameRate="30.0" minPycor="-10" \
                height="126" showTickCounter="true" patchSize="6.0" fontSize="8" \
                wrappingAllowedY="false" width="246" tickCounterLabel="ticks" maxPycor="10" \
                updateMode="1" maxPxcor="40" minPxcor="0"></view>
                  </widgets>
                  <info></info>
                  <turtleShapes></turtleShapes>
                  <linkShapes></linkShapes>
                </model>
                """.formatted(code);
    }

    private static long openString(TestClient c, String contents) throws Exception {
        Map<String, Object> r = TestClient.result(
                c.call("workspace.openString", params("contents", contents)));
        assertEquals(true, r.get("compiled"), "errors: " + r.get("errors"));
        return (Long) r.get("workspace");
    }

    private static long openFile(TestClient c, Path path) throws Exception {
        Map<String, Object> r = TestClient.result(
                c.call("workspace.open", params("path", path.toString())));
        assertEquals(true, r.get("compiled"), "errors: " + r.get("errors"));
        return (Long) r.get("workspace");
    }

    private static void command(TestClient c, long ws, String source) throws Exception {
        TestClient.result(c.call("workspace.command", params("workspace", ws, "source", source)));
    }

    /** Runs {@code go} as a forever button would, for {@code repeat} iterations at most. */
    private static Map<String, Object> run(TestClient c, long ws, long repeat) throws Exception {
        TestClient.result(c.call("workspace.run",
                params("workspace", ws, "source", "go", "repeat", repeat)));
        Map<String, Object> done = c.awaitNotification("run.finished");
        assertEquals(ws, done.get("workspace"));
        return done;
    }

    private static Map<String, Object> start(TestClient c, long ws, Path spool, Object... more)
            throws Exception {
        Map<String, Object> p = params("workspace", ws, "spool", spool.toString());
        p.putAll(params(more));
        return TestClient.result(c.call("workspace.recordFramesStart", p));
    }

    private static Map<String, Object> stop(TestClient c, long ws) throws Exception {
        return TestClient.result(c.call("workspace.recordFramesStop", params("workspace", ws)));
    }

    /** The spool's frames, decoded. */
    private static List<BufferedImage> frames(Path spool) throws IOException {
        byte[] all = Files.readAllBytes(spool);
        ByteBuffer b = ByteBuffer.wrap(all).order(ByteOrder.LITTLE_ENDIAN);
        List<BufferedImage> out = new ArrayList<>();
        while (b.hasRemaining()) {
            int n = b.getInt();
            byte[] png = new byte[n];
            b.get(png);
            BufferedImage img = ImageIO.read(new ByteArrayInputStream(png));
            assertNotNull(img, "frame " + out.size() + " is a PNG");
            out.add(img);
        }
        return out;
    }

    private static int[] argb(BufferedImage img) {
        return img.getRGB(0, 0, img.getWidth(), img.getHeight(), null, 0, img.getWidth());
    }

    /** {@code export-world}'s text without its third line, the date and time it was made. */
    private static String world(TestClient c, long ws, Path dir, String name) throws Exception {
        Path f = dir.resolve(name + ".csv");
        TestClient.result(c.call("workspace.exportWorld",
                params("workspace", ws, "path", f.toString())));
        List<String> lines = new ArrayList<>(Files.readAllLines(f, StandardCharsets.UTF_8));
        lines.remove(2);
        return String.join("\n", lines);
    }

    @SuppressWarnings("unchecked")
    private static List<Object> observe(TestClient c, long ws, String... reporters)
            throws Exception {
        return (List<Object>) TestClient.result(c.call("workspace.observe",
                params("workspace", ws, "reporters", List.of(reporters)))).get("values");
    }

    private static String sha256(String s) throws Exception {
        return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256")
                .digest(s.getBytes(StandardCharsets.UTF_8)));
    }

    // ------------------------------------------------------------------ when frames come

    @Test
    void framesComeAtEachDisplayAndAtTheEndOfARun(@TempDir Path dir) throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = openString(c, WorkspaceTest.model(DISPLAYS));
            command(c, ws, "random-seed 1 setup");
            Path spool = dir.resolve("a.frames");
            Map<String, Object> started = start(c, ws, spool);
            assertEquals(true, started.get("recording"));
            assertNull(started.get("ended"));
            // A command's displays are frames too: two.
            command(c, ws, "go");
            // A run of 5 iterations: two displays each, and the final state.
            run(c, ws, 5);
            Map<String, Object> s = stop(c, ws);
            assertEquals(13L, s.get("frames"));
            assertEquals(0L, s.get("dropped"));
            assertNull(s.get("error"));
            assertEquals(13, frames(spool).size());
            // Nothing is recorded any more.
            Map<String, Object> e = TestClient.error(c.call("workspace.recordFramesStop",
                    params("workspace", ws)));
            assertEquals((long) RpcException.INVALID_PARAMS, e.get("code"));
        }
    }

    @Test
    void framesComeEverySoManyTicksAndStopAtTheCap(@TempDir Path dir) throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = openString(c, WorkspaceTest.model(PENS));
            command(c, ws, "random-seed 2 setup");
            Path spool = dir.resolve("b.frames");
            start(c, ws, spool, "everyTicks", 3L);
            // Ticks 1 to 9 after each iteration: frames at 1, 4, 7; the end of the run at 9.
            run(c, ws, 9);
            Map<String, Object> s = stop(c, ws);
            assertEquals(4L, s.get("frames"));

            // The cap: frames past it are counted, not drawn.
            Path capped = dir.resolve("c.frames");
            start(c, ws, capped, "everyTicks", 1L, "maxFrames", 3L);
            run(c, ws, 6);
            Map<String, Object> t = stop(c, ws);
            assertEquals(3L, t.get("frames"));
            assertEquals(4L, t.get("dropped"));
            assertNull(t.get("truncated"));
            assertEquals(3, frames(capped).size());
        }
    }

    @Test
    void tickFramesWithoutDisplayAreSkippedOnceAGoCallsDisplay(@TempDir Path dir)
            throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = openString(c, WorkspaceTest.model(PENS));
            command(c, ws, "random-seed 2 setup");
            start(c, ws, dir.resolve("q.frames"), "ticksWithoutDisplay", true);
            run(c, ws, 5);
            Map<String, Object> s = stop(c, ws);
            assertEquals(5L, s.get("frames"));
            assertEquals(List.of(), s.get("skip"));
        }
        try (TestClient c = new TestClient()) {
            long ws = openString(c, WorkspaceTest.model(DISPLAYS));
            start(c, ws, dir.resolve("d.frames"), "ticksWithoutDisplay", true);
            command(c, ws, "random-seed 2 setup");
            command(c, ws, "go");
            Map<String, Object> s = stop(c, ws);
            // The `go`'s display and no tick frame; the one after `setup` is skipped.
            @SuppressWarnings("unchecked")
            List<Object> skip = (List<Object>) s.get("skip");
            assertEquals(1, skip.size());
            assertEquals(frames(dir.resolve("d.frames")).size() - 1L, s.get("frames"));
        }
    }

    @Test
    void aNewRecordingEndsTheOneUnderWayAndDisposeClosesTheSpool(@TempDir Path dir)
            throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = openString(c, WorkspaceTest.model(DISPLAYS));
            command(c, ws, "random-seed 3 setup");
            start(c, ws, dir.resolve("1.frames"));
            command(c, ws, "go");
            Map<String, Object> second = start(c, ws, dir.resolve("2.frames"));
            @SuppressWarnings("unchecked")
            Map<String, Object> ended = (Map<String, Object>) second.get("ended");
            assertEquals(2L, ended.get("frames"));
            assertEquals(dir.resolve("1.frames").toString(), ended.get("spool"));
            command(c, ws, "go");
            TestClient.result(c.call("workspace.dispose", params("workspace", ws)));
            // The spool is complete: both frames, readable.
            assertEquals(2, frames(dir.resolve("2.frames")).size());
        }
    }

    @Test
    void badParamsAreRefused(@TempDir Path dir) throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = openString(c, WorkspaceTest.model(DISPLAYS));
            for (Map<String, Object> p : List.of(
                    params("workspace", ws, "spool", dir.resolve("x").toString(),
                            "everyTicks", 0L),
                    params("workspace", ws, "spool", dir.resolve("x").toString(),
                            "maxFrames", 0L),
                    params("workspace", ws, "spool",
                            dir.resolve("no-such-folder").resolve("x").toString()))) {
                Map<String, Object> e = TestClient.error(
                        c.call("workspace.recordFramesStart", p));
                assertEquals((long) RpcException.INVALID_PARAMS, e.get("code"), p.toString());
            }
        }
    }

    // ------------------------------------------------------------------ the pictures

    /** The frame at the end of a run is the picture NetLogo's own export-view writes. */
    @Test
    void theFramesAreNetLogosExportView(@TempDir Path dir) throws Exception {
        for (String code : List.of(DISPLAYS, PENS)) {
            try (TestClient c = new TestClient()) {
                long ws = openString(c, WorkspaceTest.model(code));
                command(c, ws, "random-seed 4 setup");
                Path spool = dir.resolve("v.frames");
                start(c, ws, spool, "everyTicks", 1L);
                run(c, ws, 12);
                stop(c, ws);
                List<BufferedImage> f = frames(spool);
                Path png = dir.resolve("view.png");
                command(c, ws, "export-view \"" + png.toString().replace("\\", "/") + "\"");
                BufferedImage view = ImageIO.read(png.toFile());
                BufferedImage last = f.get(f.size() - 1);
                assertEquals(view.getWidth(), last.getWidth());
                assertEquals(view.getHeight(), last.getHeight());
                assertArrayEquals(argb(view), argb(last));
            }
        }
    }

    // ------------------------------------------------------------------ on and off

    /**
     * What one way of running a model gives: the reporters' values and export-world's text
     * (every agent and variable, the plots, the drawing and the random number generator).
     */
    private record Outcome(List<Object> values, String world, long frames) {}

    private interface Opener {
        long open(TestClient c) throws Exception;
    }

    private static Outcome play(Opener opener, String setup, Long everyTicks, int iterations,
            Path dir, String name, boolean record, String... reporters) throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = opener.open(c);
            Path spool = dir.resolve(name + ".frames");
            if (record) {
                if (everyTicks == null) {
                    start(c, ws, spool);
                } else {
                    start(c, ws, spool, "everyTicks", everyTicks);
                }
            }
            command(c, ws, setup);
            // One iteration as a command (Step), the rest as a run.
            command(c, ws, "go");
            Map<String, Object> done = run(c, ws, iterations - 1);
            assertNull(done.get("error"), name + ": " + done.get("error"));
            long frames = 0;
            if (record) {
                Map<String, Object> s = stop(c, ws);
                assertNull(s.get("error"), name);
                frames = (Long) s.get("frames");
                assertEquals(frames, frames(spool).size());
            }
            List<Object> values = observe(c, ws, reporters);
            String world = world(c, ws, dir, name + (record ? "-on" : "-off"));
            return new Outcome(values, world, frames);
        }
    }

    private static void sameWithAndWithout(Opener opener, String label, String setup,
            Long everyTicks, int iterations, Path dir, String... reporters) throws Exception {
        Outcome off = play(opener, setup, everyTicks, iterations, dir, label, false, reporters);
        Outcome on = play(opener, setup, everyTicks, iterations, dir, label, true, reporters);
        assertTrue(on.frames() > 0, label + ": frames were taken");
        assertEquals(off.values(), on.values(), label + ": reporters");
        assertEquals(off.world(), on.world(), label + ": export-world");
        // For the report: what was compared.
        System.out.printf("record-equality %s iterations=%d frames=%d world-sha256 off=%s on=%s"
                + " reporters=%s%n", label, iterations, on.frames(), sha256(off.world()),
                sha256(on.world()), on.values());
    }

    @Test
    void aRecordedRunIsTheSameAsOneNotRecorded(@TempDir Path dir) throws Exception {
        sameWithAndWithout(c -> openString(c, WorkspaceTest.model(DISPLAYS)), "displays",
                "random-seed 11 setup", null, 40, dir,
                "count turtles with [color = red]", "sum [xcor] of turtles", "random-float 1");
        sameWithAndWithout(c -> openString(c, WorkspaceTest.model(PENS)), "pens-and-stamps",
                "random-seed 12 setup", 1L, 60, dir,
                "sum [heading] of turtles", "count patches with [pcolor != black]",
                "random-float 1");
        sameWithAndWithout(c -> openString(c, wideModel(WIDE)), "wide-view",
                "random-seed 13 setup", 3L, 40, dir,
                "sum [heat] of patches", "mean [xcor] of turtles", "random-float 1");
        sameWithAndWithout(c -> openFile(c, LIBRARY.resolve("Biology")
                .resolve("Wolf Sheep Predation.nlogox")), "wolf-sheep",
                "random-seed 14 setup", 5L, 120, dir,
                "count sheep", "count wolves", "random-float 1");
        sameWithAndWithout(c -> openFile(c, AA4), "aa4", "set run-seed 15 setup", 1L, 30, dir,
                "ticks", "random-float 1");
    }
}
