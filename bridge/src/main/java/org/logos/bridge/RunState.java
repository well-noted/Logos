// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.util.Map;

/**
 * Where a run is between its iterations. The run is one NetLogo job (as the GUI's forever
 * button is, so {@code every} keeps its times across iterations); the work between two
 * iterations is done inside it, on NetLogo's job thread, by {@link IterationHook}.
 */
final class RunState {
    long iterations;
    double lastObserveProgress;
    long plotsDue = System.nanoTime();
    long iterationStart;
    /** Why the run ended, once the work between iterations has ended it; else null. */
    String reason;
    Map<String, Object> error;
}
