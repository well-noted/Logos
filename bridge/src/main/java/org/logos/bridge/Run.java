// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import org.nlogo.nvm.Procedure;

/** State of one {@code workspace.run}. */
final class Run {
    final long id;
    volatile boolean stopRequested;
    /** Pause after each iteration, in nanoseconds. */
    volatile long delayNanos;
    /** NetLogo's speed slider position, -50 to 50, or NaN for no pacing. */
    volatile double speed = Double.NaN;
    /** The stop condition, compiled; changed between iterations by runSettings. */
    Procedure condition;
    /** The run's stream emitters, changed by workspace.runSettings on the job thread. */
    Emitter view;
    Emitter agents;
    /** Stops an experiment run after its current step; null for other runs. */
    volatile Runnable onStop;
    /** An experiment.run, which takes no commands or settings in between. */
    boolean experiment;
    /** When the last display inside an iteration was done; the pace after it counts from it. */
    volatile long lastDisplay;

    void stop() {
        stopRequested = true;
        Runnable r = onStop;
        if (r != null) {
            r.run();
        }
    }

    Run(long id) {
        this.id = id;
    }
}
