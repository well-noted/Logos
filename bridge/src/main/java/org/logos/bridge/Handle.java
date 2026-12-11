// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.util.ArrayDeque;
import java.util.HashMap;
import java.util.Map;
import java.util.Queue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.nlogo.headless.HeadlessWorkspace;
import org.nlogo.nvm.Procedure;

/** One NetLogo workspace and the thread that owns it. */
final class Handle {
    final long id;
    final ExecutorService thread;
    HeadlessWorkspace ws;
    /** The model file the workspace was opened from; null when opened from a string. */
    String modelPath;
    /** Observed reporters, compiled; emptied when new code is installed (recompile). */
    final Map<String, Procedure> reporterCache = new HashMap<>();

    /** Offsets NetLogo adds to error positions for code it wraps (calibrated lazily). */
    Integer commandOffset;

    Integer reporterOffset;

    Integer compiledCommandOffset;

    /** The active run, or null. Guarded by this handle's monitor. */
    Run run;

    /** Work to do between iterations of the active run. Guarded by this handle's monitor. */
    final Queue<Runnable> betweenIterations = new ArrayDeque<>();

    long runCount;

    /** Sequence numbers of snapshot frames (run 0). Guarded by this handle's monitor. */
    long snapshotCount;

    /** What the client has of the plots; null until it asks with workspace.plots. */
    Plots.Tracker plots;

    /** The recording of the view under way (workspace.recordFramesStart), or null. */
    volatile Recording recording;
    /** Watch the flow's pause after a marker line (workspace.flowPause). */
    final FlowPause flow = new FlowPause();

    Handle(long id) {
        this.id = id;
        this.thread = Executors.newSingleThreadExecutor(r -> {
            Thread t = new Thread(r, "logos-workspace-" + id);
            t.setDaemon(true);
            return t;
        });
    }
}
