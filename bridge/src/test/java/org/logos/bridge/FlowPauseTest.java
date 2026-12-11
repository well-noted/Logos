// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.LinkedHashMap;
import java.util.Map;
import org.junit.jupiter.api.Test;

/** workspace.flowPause: the model waits after a marker line it prints, and only then. */
class FlowPauseTest {
    private static final String MARK = "@logos-flow ";

    private static Map<String, Object> params(Object... kv) {
        Map<String, Object> m = new LinkedHashMap<>();
        for (int i = 0; i < kv.length; i += 2) {
            m.put((String) kv[i], kv[i + 1]);
        }
        return m;
    }

    private static long openCode(TestClient c, String code) throws Exception {
        return (Long) TestClient.result(c.call("workspace.openString",
                params("contents", WorkspaceTest.model(code)))).get("workspace");
    }

    private static double secondsFor(TestClient c, long ws, String source) throws Exception {
        long start = System.nanoTime();
        TestClient.result(c.call("workspace.command", params("workspace", ws, "source", source)));
        return (System.nanoTime() - start) / 1e9;
    }

    @Test
    void aMarkerLinePausesTheModelAndOtherLinesDont() throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = openCode(c, "to mark print \"" + MARK + "proc:GO [0]\" end");
            TestClient.result(c.call("workspace.flowPause",
                    params("workspace", ws, "seconds", 0.4, "mark", MARK)));
            double marked = secondsFor(c, ws, "mark mark");
            assertTrue(marked >= 0.75, "two markers took " + marked + " s");
            assertTrue(marked < 3, "two markers took " + marked + " s");
            // The line still reaches the client.
            assertEquals(MARK + "proc:GO [0]\n", c.awaitNotification("workspace.output").get("text"));
            double other = secondsFor(c, ws, "print \"hello\" show 1 type \"@logos\" print \"\"");
            assertTrue(other < 0.3, "other lines took " + other + " s");
            // Off: no pause.
            TestClient.result(c.call("workspace.flowPause",
                    params("workspace", ws, "seconds", 0L, "mark", MARK)));
            double off = secondsFor(c, ws, "mark mark");
            assertTrue(off < 0.3, "markers with the pause off took " + off + " s");
            Map<String, Object> bad = TestClient.error(c.call("workspace.flowPause",
                    params("workspace", ws, "seconds", -1L, "mark", MARK)));
            assertEquals((long) RpcException.INVALID_PARAMS, bad.get("code"));
        }
    }

    @Test
    void stoppingTheRunOrTheWatchEndsAPauseAtOnce() throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = openCode(c, "to go print \"" + MARK + "proc:GO [0]\" print \""
                    + MARK + "proc:GO [1]\" tick end");
            TestClient.result(c.call("workspace.command", params("workspace", ws,
                    "source", "reset-ticks")));
            TestClient.result(c.call("workspace.flowPause",
                    params("workspace", ws, "seconds", 30L, "mark", MARK)));
            TestClient.result(c.call("workspace.run", params("workspace", ws, "source", "go")));
            c.awaitNotification("workspace.output");
            // Halting: the run ends without waiting at the iteration's second marker.
            long start = System.nanoTime();
            TestClient.result(c.call("workspace.stop", params("workspace", ws)));
            Map<String, Object> done = c.awaitNotification("run.finished");
            double stopped = (System.nanoTime() - start) / 1e9;
            assertEquals("halted", done.get("reason"));
            assertTrue(stopped < 5, "the stop took " + stopped + " s");
            // After the run, pauses work again; setting the pause to 0 ends one at once.
            long cmd = c.send("workspace.command", params("workspace", ws, "source", "go"));
            c.awaitNotification("workspace.output");
            start = System.nanoTime();
            TestClient.result(c.call("workspace.flowPause",
                    params("workspace", ws, "seconds", 0L, "mark", MARK)));
            TestClient.result(c.await(cmd));
            double ended = (System.nanoTime() - start) / 1e9;
            assertTrue(ended < 5, "ending the watch took " + ended + " s");
        }
    }
}
