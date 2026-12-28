// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;

/** workspace.output: what the model prints reaches the client (PROTOCOL.md section 6). */
class OutputTest {
    private static Map<String, Object> params(Object... kv) {
        Map<String, Object> m = new LinkedHashMap<>();
        for (int i = 0; i < kv.length; i += 2) {
            m.put((String) kv[i], kv[i + 1]);
        }
        return m;
    }

    @Test
    void showAndOutputPrintAreSentWithTheirWorkspace() throws Exception {
        try (TestClient c = new TestClient()) {
            long ws = (Long) TestClient.result(c.call("workspace.openString",
                    params("contents", WorkspaceTest.model("to setup clear-all crt 3 end"))))
                    .get("workspace");
            TestClient.result(c.call("workspace.command",
                    params("workspace", ws, "source", "setup show count turtles")));
            Map<String, Object> shown = c.awaitNotification("workspace.output");
            assertEquals(ws, shown.get("workspace"));
            assertEquals("observer: 3\n", shown.get("text"));
            assertEquals(false, shown.get("outputArea"));
            TestClient.result(c.call("workspace.command",
                    params("workspace", ws, "source", "output-print \"hello\"")));
            Map<String, Object> printed = c.awaitNotification("workspace.output");
            assertEquals("hello\n", printed.get("text"));
            assertEquals(true, printed.get("outputArea"));
        }
    }

    @Test
    void startupRunsOnlyWhenAskedAndItsErrorIsPrinted() throws Exception {
        String keeps = WorkspaceTest.model("to startup crt 3 end");
        String fails = WorkspaceTest.model("to startup crt 2 crt 1 / (count turtles - 2) end");
        try (TestClient c = new TestClient()) {
            assertEquals("[{ok=0.0}]", turtles(c, params("contents", keeps)));
            assertEquals("[{ok=3.0}]", turtles(c, params("contents", keeps, "startup", true)));
            assertEquals("[{ok=0.0}]", turtles(c, params("contents",
                    WorkspaceTest.model("to setup crt 3 end"), "startup", true)));
            assertEquals("[{ok=2.0}]", turtles(c, params("contents", fails, "startup", true)));
            Map<String, Object> printed = c.awaitNotification("workspace.output");
            assertEquals("Division by zero.\n", printed.get("text"));
        }
    }

    private static String turtles(TestClient c, Map<String, Object> open) throws Exception {
        long ws = (Long) TestClient.result(c.call("workspace.openString", open)).get("workspace");
        Map<String, Object> seen = TestClient.result(c.call("workspace.observe",
                params("workspace", ws, "reporters", List.of("count turtles"))));
        return String.valueOf(seen.get("values"));
    }
}
