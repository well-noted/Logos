// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

/** Stream settings for one kind of output (PROTOCOL.md section 5.2, workspace.run). */
record Stream(long everyTicks, double maxFps, boolean onTicks) {
    long minIntervalNanos() {
        return (long) (1_000_000_000L / maxFps);
    }
}
