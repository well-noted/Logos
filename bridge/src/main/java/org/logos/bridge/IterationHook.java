// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.util.function.Predicate;
import org.nlogo.nvm.Command;
import org.nlogo.nvm.Context;
import org.nlogo.nvm.Procedure;

/**
 * Makes a {@code workspace.run} one NetLogo job, as NetLogo's GUI forever button is.
 *
 * <p>NetLogo keeps the times of {@code every} per job ({@code Workspace.lastRunTimes} is keyed
 * by the job), so running each iteration as a job of its own would run an {@code every} block
 * at every iteration. The run's commands are compiled with {@code __experimentstepend} after
 * them; this command takes that instruction's place at the end of the procedure.
 * NetLogo reaches it when an iteration ended without a top-level {@code stop}. It does the
 * bridge's work between two iterations (on NetLogo's job thread, inside the job), then jumps
 * back to the procedure's first instruction for the next iteration, or goes on to the
 * procedure's end, which ends the job, when the run is over.
 *
 * <p>Found by running NetLogo 7.0.4 (its public signatures and its behavior), not from its
 * source: a run of {@code every 600 [ set x x + 1 ] set y y + 1} gives x = 1, y = 5 for five
 * iterations this way, as {@code repeat 5 [ ... ]} in one command does.
 */
final class IterationHook extends Command {
    private static final String STEP_END = "org.nlogo.prim.etc._experimentstepend";

    /**
     * Called after each iteration with whether the commands stopped the run (see
     * {@link #perform}); true to run another one.
     */
    private final Predicate<Boolean> between;

    private IterationHook(Predicate<Boolean> between) {
        this.between = between;
    }

    /**
     * Puts the hook in place of the {@code __experimentstepend} at the end of {@code proc}.
     * Fails if the procedure has none, which would mean NetLogo compiled the run differently.
     */
    static void install(Procedure proc, Predicate<Boolean> between) {
        Command[] code = proc.code();
        for (int i = code.length - 1; i >= 0; i--) {
            Command c = code[i];
            if (c.getClass().getName().equals(STEP_END)) {
                IterationHook hook = new IterationHook(between);
                hook.copyMetadataFrom(c);
                hook.workspace = c.workspace;
                hook.world = c.world;
                hook.args = c.args;
                // The job checks each instruction's agent kinds before running it.
                hook.agentClassString = c.agentClassString;
                hook.agentBits = c.agentBits;
                hook.next = c.next;
                hook.offset = c.offset;
                code[i] = hook;
                return;
            }
        }
        throw new IllegalStateException("the run's procedure has no __experimentstepend");
    }

    @Override
    public void perform(Context context) {
        // A stop in the procedure the commands call directly (go's own stop, not one in a
        // procedure go calls) comes back here with the context stopping: NetLogo's forever
        // button stops then (measured: a stop in a procedure go calls leaves it false). A stop
        // in the commands themselves ends the job before this instruction.
        boolean stopped = context.stopping;
        // The first instruction of the run's procedure is the start of the next iteration.
        context.ip = between.test(stopped) ? 0 : next;
    }

    @Override
    public String toString() {
        return "logos-iteration-end";
    }
}
