// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import static org.logos.bridge.Errors.commandOffset;
import static org.logos.bridge.Errors.compiledCommandOffset;
import static org.logos.bridge.Errors.compilerError;
import static org.logos.bridge.Errors.errorData;
import static org.logos.bridge.Errors.modelOpenFailed;
import static org.logos.bridge.Errors.noSuchWorkspace;
import static org.logos.bridge.Errors.reporterOffset;
import static org.logos.bridge.Errors.runtimeError;
import static org.logos.bridge.Errors.span;
import static org.logos.bridge.Params.optionalLong;
import static org.logos.bridge.Params.optionalMap;
import static org.logos.bridge.Params.optionalString;
import static org.logos.bridge.Params.positiveLong;
import static org.logos.bridge.Params.requiredLong;
import static org.logos.bridge.Params.speedParam;
import static org.logos.bridge.Params.stream;
import static org.logos.bridge.Params.string;
import static org.logos.bridge.Params.stringList;

import java.io.IOException;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.nlogo.api.LogoException;
import org.nlogo.api.SimpleJobOwner;
import org.nlogo.core.AgentKindJ;
import org.nlogo.core.CompilerException;
import org.nlogo.headless.HeadlessWorkspace;
import org.nlogo.nvm.ExclusiveJob;
import org.nlogo.nvm.Procedure;

/**
 * The workspaces hosted by this bridge (PROTOCOL.md sections 4 and 5.2).
 *
 * <p>Each workspace has one job thread. Every request for a workspace runs on that thread, in
 * arrival order. Requests for different workspaces run in parallel.
 *
 * <p>While {@code workspace.run} is running, the job thread is inside the run loop. Observations
 * are queued and answered between iterations; {@code workspace.stop} sets a flag the loop
 * checks between iterations; other requests fail with Busy (PROTOCOL.md section 4).
 */
final class Workspaces {
    /** Receives the outcome of an asynchronous request. */
    interface Reply {
        void ok(Object result);

        void error(RpcException e);
    }

    /** Where notifications and binary frames go. Implemented by {@link Bridge}. */
    interface Outbox {
        void notify(String method, Map<String, Object> params) throws IOException;

        void binary(byte[] payload) throws IOException;
    }

    private static final Pattern MODEL_VERSION =
            Pattern.compile("<model\\s[^>]*version=\"([^\"]*)\"");

    private final Map<Long, Handle> handles = new ConcurrentHashMap<>();
    private final AtomicLong nextId = new AtomicLong(1);
    private final PrintStream log;
    private final Outbox outbox;
    private final Experiments experiments = new Experiments();

    Workspaces(PrintStream log, Outbox outbox) {
        this.log = log;
        this.outbox = outbox;
    }

    // ------------------------------------------------------------------ dispatch

    /** Runs a {@code workspace.*} method. The reply is sent from the workspace's thread. */
    void dispatch(String method, Map<String, Object> params, Reply reply) {
        try {
            switch (method) {
                case "engine.primitives" -> onTaskThread(reply, () -> Primitives.table(params));
                case "model.convertLegacy" -> onTaskThread(reply, () -> Legacy.convert(params));
                case "workspace.open" -> open(params, reply, false);
                case "workspace.openString" -> open(params, reply, true);
                case "workspace.command" -> {
                    String source = string(params, "source");
                    Map<String, Object> snap = optionalMap(params, "snapshot");
                    boolean snapView = Boolean.TRUE.equals(snap.get("view"));
                    boolean snapAgents = Boolean.TRUE.equals(snap.get("agents"));
                    commandNowOrBetweenIterations(handle(params), reply, source, snapView,
                            snapAgents);
                }
                case "workspace.snapshot" -> {
                    boolean view = !Boolean.FALSE.equals(params.get("view"));
                    boolean agents = Boolean.TRUE.equals(params.get("agents"));
                    Handle h = handle(params);
                    synchronized (h) {
                        if (h.run != null) {
                            h.betweenIterations.add(() -> {
                                try {
                                    snapshot(h, view, agents);
                                    reply.ok(Map.of());
                                } catch (IOException e) {
                                    reply.error(new RpcException(RpcException.INTERNAL,
                                            "output failed"));
                                }
                            });
                            break;
                        }
                    }
                    onThread(h, reply, x -> {
                        try {
                            snapshot(x, view, agents);
                        } catch (IOException e) {
                            throw new RpcException(RpcException.INTERNAL, "output failed");
                        }
                        return Map.of();
                    });
                }
                case "workspace.plots" -> {
                    Handle h = handle(params);
                    synchronized (h) {
                        if (h.run != null) {
                            h.betweenIterations.add(() -> reply.ok(plots(h)));
                            break;
                        }
                    }
                    onThread(h, reply, this::plots);
                }
                case "workspace.runSettings" -> runSettings(handle(params), params, reply);
                case "workspace.program" ->
                    onThread(idle(handle(params)), reply, h -> ProgramInfo.of(h.ws));
                case "workspace.check" -> {
                    String source = string(params, "source");
                    List<String> globals = params.get("interfaceGlobals") == null ? null
                            : stringList(params, "interfaceGlobals");
                    onThread(idle(handle(params)), reply, h -> Check.of(h.ws, source, globals));
                }
                case "workspace.recompile" -> {
                    String source = string(params, "source");
                    boolean dryRun = Boolean.TRUE.equals(params.get("dryRun"));
                    List<String> globals = params.get("interfaceGlobals") == null ? null
                            : stringList(params, "interfaceGlobals");
                    onThread(idle(handle(params)), reply, h -> {
                        try {
                            Map<String, Object> r = Recompile.of(h.ws, source, dryRun, globals);
                            if (!dryRun) {
                                // A reporter compiled for the old code reads the old program's
                                // variable slots: after Apply a monitor would show another
                                // global's value, or one the code no longer has.
                                h.reporterCache.clear();
                            }
                            return r;
                        } catch (CompilerException e) {
                            throw compilerError(e, 0, source);
                        }
                    });
                }
                case "workspace.references" -> {
                    String source = string(params, "source");
                    onThread(idle(handle(params)), reply, h -> References.of(h.ws, source));
                }
                case "workspace.observe" -> {
                    List<String> reporters = stringList(params, "reporters");
                    observeNowOrBetweenIterations(handle(params), reply, reporters);
                }
                case "workspace.run" -> startRun(handle(params), params, reply);
                case "workspace.stop" -> {
                    Handle h = handle(params);
                    synchronized (h) {
                        if (h.run != null) {
                            h.run.stop();
                        }
                    }
                    // A pause at a marker ends now, and none starts until the code that is
                    // running (the run loop is one task) has finished.
                    h.flow.hold();
                    try {
                        h.thread.execute(h.flow::release);
                    } catch (RejectedExecutionException e) {
                        // The workspace is being disposed.
                    }
                    reply.ok(Map.of());
                }
                case "workspace.flowPause" -> {
                    Handle h = handle(params);
                    if (!(params.get("seconds") instanceof Number seconds)
                            || seconds.doubleValue() < 0) {
                        throw new RpcException(RpcException.INVALID_PARAMS,
                                "seconds must be a number, 0 or more");
                    }
                    // Answered at once: the workspace's thread may be the one pausing.
                    h.flow.set(seconds.doubleValue(), optionalString(params, "mark"));
                    reply.ok(Map.of());
                }
                case "workspace.exportWorld" -> {
                    String path = string(params, "path");
                    onThread(idle(handle(params)), reply, h -> {
                        try {
                            h.ws.exportWorld(path);
                        } catch (IOException e) {
                            throw new RpcException(RpcException.INTERNAL,
                                    "export-world failed: " + e.getMessage());
                        }
                        return Map.of();
                    });
                }
                case "workspace.recordFramesStart" -> reply.ok(recordStart(handle(params), params));
                case "workspace.recordFramesStop" -> {
                    Handle h = handle(params);
                    Recording r = takeRecording(h);
                    if (r == null) {
                        throw new RpcException(RpcException.INVALID_PARAMS,
                                "nothing is being recorded");
                    }
                    reply.ok(r.close());
                }
                case "workspace.dispose" -> {
                    Handle h = handle(params);
                    handles.remove(h.id);
                    // The spool is closed; the client encodes it, or deletes it.
                    Recording r = takeRecording(h);
                    if (r != null) {
                        r.close();
                    }
                    h.flow.hold();
                    synchronized (h) {
                        // The dispose task is queued behind the run loop, which ends after the
                        // current iteration.
                        if (h.run != null) {
                            h.run.stop();
                        }
                    }
                    onThread(h, reply, x -> {
                        disposeQuietly(x);
                        return Map.of();
                    });
                    h.thread.shutdown();
                }
                case "experiment.load" -> {
                    String name = string(params, "name");
                    String file = optionalString(params, "file");
                    onThread(idle(handle(params)), reply,
                            h -> experiments.load(h.ws, h.modelPath, name, file));
                }
                case "experiment.run" -> startExperimentRun(handle(params), params, reply);
                case "experiment.command" -> {
                    long id = requiredLong(params, "experiment");
                    String which = string(params, "which");
                    boolean updatePlots = Boolean.TRUE.equals(params.get("updatePlots"));
                    onThread(idle(handle(params)), reply,
                            h -> experiments.command(h.ws, id, which, updatePlots));
                }
                case "experiment.close" -> {
                    experiments.close(requiredLong(params, "experiment"));
                    reply.ok(Map.of());
                }
                default -> throw new RpcException(
                        RpcException.METHOD_NOT_FOUND, "unknown method " + method);
            }
        } catch (RpcException e) {
            reply.error(e);
        }
    }

    /**
     * Runs one experiment run. The workspace counts as running (PROTOCOL.md section 4) until
     * the reply, which is sent when the run ends; {@code workspace.stop} ends it after the
     * current step.
     */
    private static final long PROGRESS_GAP_NANOS = 250_000_000L;

    private void startExperimentRun(Handle h, Map<String, Object> params, Reply reply)
            throws RpcException {
        long id = requiredLong(params, "experiment");
        long runNumber = requiredLong(params, "runNumber");
        boolean updatePlots = Boolean.TRUE.equals(params.get("updatePlots"));
        // a seed for the main random number generator before the run's setup.
        Long seed = params.get("seed") instanceof Number n ? n.longValue() : null;
        Run run;
        synchronized (h) {
            idle(h);
            run = new Run(++h.runCount);
            run.experiment = true;
            h.run = run;
        }
        onThreadRaw(h, () -> {
            Object result;
            try {
                long started = System.nanoTime();
                long[] lastSent = {started};
                java.util.function.LongConsumer progress = steps -> {
                    long now = System.nanoTime();
                    lastSent[0] = now;
                    Map<String, Object> note = new LinkedHashMap<>();
                    note.put("workspace", h.id);
                    note.put("experiment", id);
                    note.put("runNumber", runNumber);
                    note.put("steps", steps);
                    double ticks = h.ws.world().ticks();
                    note.put("ticks", ticks < 0 ? null : ticks);
                    note.put("elapsedMillis", (now - started) / 1_000_000.0);
                    try {
                        outbox.notify("experiment.progress", note);
                    } catch (IOException e) {
                        // The client has gone; the run ends when the bridge does.
                    }
                };
                // The run's start is the first notification, then at most one every
                // 250 ms.
                result = experiments.run(h.ws, id, runNumber, updatePlots, seed, stop -> {
                    progress.accept(0);
                    run.onStop = stop;
                    if (run.stopRequested) {
                        stop.run();
                    }
                }, steps -> {
                    if (System.nanoTime() - lastSent[0] >= PROGRESS_GAP_NANOS) {
                        progress.accept(steps);
                    }
                });
            } catch (RpcException e) {
                endRun(h);
                reply.error(e);
                return;
            } catch (RuntimeException e) {
                endRun(h);
                log.println("logos-bridge: internal error in workspace " + h.id);
                e.printStackTrace(log);
                reply.error(new RpcException(RpcException.INTERNAL, String.valueOf(e),
                        Map.of("javaStack", Bridge.stackTrace(e))));
                return;
            }
            endRun(h);
            reply.ok(result);
        }, reply);
    }

    @FunctionalInterface
    private interface Task {
        Object run(Handle h) throws RpcException;
    }

    /** Work that needs no workspace of its own (engine.primitives, model.convertLegacy). */
    @FunctionalInterface
    private interface EngineTask {
        Object run() throws RpcException;
    }

    /**
     * Runs slow engine work (it starts a temporary NetLogo workspace) on its own thread so the
     * stdin thread keeps reading requests.
     */
    private void onTaskThread(Reply reply, EngineTask task) {
        Thread t = new Thread(() -> {
            Object result;
            try {
                result = task.run();
            } catch (RpcException e) {
                reply.error(e);
                return;
            } catch (RuntimeException e) {
                log.println("logos-bridge: internal error");
                e.printStackTrace(log);
                reply.error(new RpcException(RpcException.INTERNAL, String.valueOf(e),
                        Map.of("javaStack", Bridge.stackTrace(e))));
                return;
            }
            reply.ok(result);
        }, "logos-task");
        t.setDaemon(true);
        t.start();
    }

    private void onThread(Handle h, Reply reply, Task task) throws RpcException {
        try {
            h.thread.execute(() -> {
                Object result;
                try {
                    result = task.run(h);
                } catch (RpcException e) {
                    reply.error(e);
                    return;
                } catch (RuntimeException e) {
                    log.println("logos-bridge: internal error in workspace " + h.id);
                    e.printStackTrace(log);
                    reply.error(new RpcException(RpcException.INTERNAL, String.valueOf(e),
                            Map.of("javaStack", Bridge.stackTrace(e))));
                    return;
                }
                reply.ok(result);
            });
        } catch (RejectedExecutionException e) {
            throw noSuchWorkspace(h.id);
        }
    }

    // ------------------------------------------------------------------ methods

    private void open(Map<String, Object> params, Reply reply, boolean fromString)
            throws RpcException {
        String path = fromString ? null : string(params, "path");
        String contents = fromString ? string(params, "contents") : null;
        if (fromString) {
            Object format = params.getOrDefault("format", "nlogox");
            if (!"nlogox".equals(format)) {
                throw new RpcException(RpcException.INVALID_PARAMS,
                        "format must be \"nlogox\"");
            }
        }
        boolean startup = Boolean.TRUE.equals(params.get("startup"));
        Handle h = new Handle(nextId.getAndIncrement());
        h.thread.execute(() -> {
            String text;
            try {
                text = fromString ? contents
                        : Files.readString(Path.of(path), StandardCharsets.UTF_8);
            } catch (IOException | RuntimeException e) {
                h.thread.shutdown();
                reply.error(modelOpenFailed(path, e));
                return;
            }
            List<Object> errors = new ArrayList<>();
            try {
                HeadlessWorkspace ws = DisplayWorkspace.newInstance();
                long wid = h.id;
                // print, show, type and write go to the client (workspace.output), not to
                // standard output.
                ws.silent_$eq(true);
                ws.setMirrorHeadlessOutput(true);
                ws.setPrimaryWorkspace(new OutputMirror((printed, toOutputArea) -> {
                    Map<String, Object> note = new LinkedHashMap<>();
                    note.put("workspace", wid);
                    note.put("text", printed);
                    note.put("outputArea", toOutputArea);
                    try {
                        outbox.notify("workspace.output", note);
                    } catch (IOException e) {
                        log.println("logos-bridge: cannot send output: " + e.getMessage());
                    }
                    // Watch the flow: the model waits here after a marker line, once the
                    // client has it.
                    h.flow.after(printed);
                }));
                h.ws = ws;
                if (fromString) {
                    h.ws.openString(contents);
                } else {
                    h.ws.open(path, false);
                    h.modelPath = path;
                }
            } catch (CompilerException e) {
                // The model loaded but its code doesn't compile. Keep the workspace so the
                // editor can show the error.
                Map<String, Object> err = new LinkedHashMap<>();
                err.put("message", e.getMessage());
                // NetLogo names the code section "" (PROTOCOL.md: null).
                String file = e.filename();
                err.put("span", span(e.start(), e.end(),
                        file == null || file.isEmpty() ? null : file));
                errors.add(err);
            } catch (IOException | RuntimeException e) {
                // Includes LogoException, which is a RuntimeException.
                disposeQuietly(h);
                h.thread.shutdown();
                reply.error(modelOpenFailed(path, e));
                return;
            }
            handles.put(h.id, h);
            Map<String, Object> result = new LinkedHashMap<>();
            result.put("workspace", h.id);
            result.put("modelVersion", modelVersion(text));
            result.put("compiled", errors.isEmpty());
            result.put("errors", errors);
            reply.ok(result);
            if (startup && errors.isEmpty()) {
                runStartup(h);
            }
        });
    }

    /**
     * Runs the model's {@code startup}, if it has one, as NetLogo's window does when it opens a
     * model. An error there is sent as printed text: the model is open all the same.
     */
    private void runStartup(Handle h) {
        if (!h.ws.procedures().contains("STARTUP")) {
            return;
        }
        String failure;
        try {
            h.ws.command("startup");
            return;
        } catch (RuntimeException e) {
            // NetLogo's compile and runtime errors are both RuntimeExceptions.
            failure = e.getMessage();
        }
        h.ws.clearLastLogoException();
        Map<String, Object> note = new LinkedHashMap<>();
        note.put("workspace", h.id);
        note.put("text", failure + "\n");
        note.put("outputArea", false);
        try {
            outbox.notify("workspace.output", note);
        } catch (IOException e) {
            log.println("logos-bridge: cannot send output: " + e.getMessage());
        }
    }

    private Object command(Handle h, String source) throws RpcException {
        if (onJobThread(h)) {
            commandInRun(h, source);
            return Map.of();
        }
        // With a recording, the command's displays are frames, as a run's are; without one
        // nothing listens, as before.
        boolean hooked = h.recording != null;
        if (hooked) {
            DisplayWorkspace.onDisplay(h.ws, () -> recordAtDisplay(h));
        }
        try {
            h.ws.command(source);
        } catch (CompilerException e) {
            throw compilerError(e, commandOffset(h), source);
        } catch (LogoException e) {
            throw runtimeError(e);
        } finally {
            if (hooked) {
                DisplayWorkspace.onDisplay(h.ws, null);
            }
            // The end of a command, even one that failed part way: a tick frame when due.
            Recording r = h.recording;
            if (r != null) {
                double t = h.ws.world().ticks();
                Double ticks = t < 0 ? null : t;
                r.atTick(h.ws::exportView, ticks, ticks, false);
            }
        }
        return Map.of();
    }

    /** A {@code display} the model's code ran, on NetLogo's job thread: a frame. */
    private static void recordAtDisplay(Handle h) {
        Recording r = h.recording;
        if (r != null) {
            r.atDisplay(h.ws::exportView);
        }
    }

    /**
     * Runs commands between two iterations of a run, on NetLogo's job thread inside the run's
     * job. They run as a job of their own, on the main random number generator, as the Command
     * Center's commands do beside a forever button in NetLogo's GUI (so an {@code every} in
     * them has its own times, not the run's). The job is run here and now, on this thread;
     * adding it to the job manager would wait for the run's job, which is this one.
     */
    private static void commandInRun(Handle h, String source) throws RpcException {
        Procedure proc;
        try {
            proc = h.ws.compileCommands(source);
        } catch (CompilerException e) {
            throw compilerError(e, compiledCommandOffset(h), source);
        }
        SimpleJobOwner owner = new SimpleJobOwner(
                "Logos command", h.ws.world().mainRNG(), AgentKindJ.Observer());
        try {
            new ExclusiveJob(owner, h.ws.world().agentSetOfKind(AgentKindJ.Observer()), proc, 0,
                    null, h.ws, h.ws.world().mainRNG(),
                    ExclusiveJob.$lessinit$greater$default$8()).run();
        } catch (LogoException e) {
            throw runtimeError(e);
        }
    }

    /**
     * Runs commands now, or between two iterations when the workspace is running. The
     * response is sent when the commands have run. With {@code snapView} or {@code snapAgents}
     * and no run, a snapshot follows the commands; a run sends its own frames.
     */
    private void commandNowOrBetweenIterations(Handle h, Reply reply, String source,
            boolean snapView, boolean snapAgents) throws RpcException {
        synchronized (h) {
            if (h.run != null) {
                if (h.run.experiment) {
                    throw new RpcException(RpcException.BUSY,
                            "workspace " + h.id + " is running an experiment",
                            Map.of("run", h.run.id));
                }
                h.betweenIterations.add(() -> {
                    try {
                        command(h, source);
                        reply.ok(Map.of());
                    } catch (RpcException e) {
                        reply.error(e);
                    }
                });
                return;
            }
        }
        onThread(h, reply, x -> {
            RpcException failure = null;
            try {
                command(x, source);
            } catch (RpcException e) {
                failure = e;
            }
            // The snapshot shows the world even after a runtime error part way.
            if (snapView || snapAgents) {
                try {
                    snapshot(x, snapView, snapAgents);
                } catch (IOException e) {
                    log.println("logos-bridge: snapshot failed: " + e.getMessage());
                }
            }
            if (failure != null) {
                throw failure;
            }
            return Map.of();
        });
    }

    /**
     * Sends the current view and agent state as binary frames with run number 0. Called
     * on the job thread, between iterations when a run is active.
     */
    private void snapshot(Handle h, boolean view, boolean agents) throws IOException {
        double t = h.ws.world().ticks();
        double ticks = t < 0 ? Double.NaN : t;
        long seq;
        synchronized (h) {
            seq = h.snapshotCount++;
        }
        if (view) {
            outbox.binary(ViewFrame.encode(h.id, 0, seq, ticks, h.ws.exportView()));
        }
        if (agents) {
            outbox.binary(AgentState.encode(h.id, 0, seq, ticks, h.ws.world()));
        }
        sendPlotChanges(h, 0);
    }

    /**
     * {@code workspace.recordFramesStart}: records the view into the spool file from now on,
     * during a run as well. A recording under way is ended first; what its spool holds is
     * {@code ended}.
     */
    private static Map<String, Object> recordStart(Handle h, Map<String, Object> params)
            throws RpcException {
        String spool = string(params, "spool");
        double everyTicks = Double.NaN;
        Object every = params.get("everyTicks");
        if (every != null) {
            if (!(every instanceof Number n) || !(n.doubleValue() > 0)
                    || Double.isInfinite(n.doubleValue())) {
                throw new RpcException(RpcException.INVALID_PARAMS,
                        "everyTicks must be a number more than 0");
            }
            everyTicks = n.doubleValue();
        }
        Object without = params.get("ticksWithoutDisplay");
        if (without != null && !(without instanceof Boolean)) {
            throw new RpcException(RpcException.INVALID_PARAMS,
                    "ticksWithoutDisplay must be true or false");
        }
        long maxFrames = positiveLong(params, "maxFrames", Recording.DEFAULT_MAX_FRAMES);
        long maxSpoolBytes = positiveLong(params, "maxSpoolBytes",
                Recording.DEFAULT_MAX_SPOOL_BYTES);
        Recording r;
        try {
            r = new Recording(Path.of(spool), everyTicks, Boolean.TRUE.equals(without),
                    maxFrames, maxSpoolBytes);
        } catch (IOException | RuntimeException e) {
            throw new RpcException(RpcException.INVALID_PARAMS,
                    "the frames can't be written to " + spool + ": " + e.getMessage());
        }
        Recording ended;
        synchronized (h) {
            ended = h.recording;
            h.recording = r;
        }
        Map<String, Object> result = new LinkedHashMap<>();
        result.put("recording", true);
        result.put("ended", ended == null ? null : ended.close());
        return result;
    }

    /** Takes the workspace's recording away, so no more frames come to it; null for none. */
    private static Recording takeRecording(Handle h) {
        synchronized (h) {
            Recording r = h.recording;
            h.recording = null;
            return r;
        }
    }

    /** Every plot and its points; from now on the client is sent changes. */
    private Map<String, Object> plots(Handle h) {
        if (h.plots == null) {
            h.plots = new Plots.Tracker();
        }
        return Plots.all(h.ws, h.plots);
    }

    /** Sends {@code run.plots} if the client follows the plots and one changed. */
    private void sendPlotChanges(Handle h, long run) throws IOException {
        if (h.plots == null) {
            return;
        }
        List<Object> changes = Plots.changes(h.ws, h.plots);
        if (changes.isEmpty()) {
            return;
        }
        Map<String, Object> note = new LinkedHashMap<>();
        note.put("workspace", h.id);
        note.put("run", run);
        note.put("ticks", ticks(h));
        note.put("plots", changes);
        outbox.notify("run.plots", note);
    }

    /**
     * Changes a run in progress: the delay after each iteration and the view and agent
     * streams. Applied between two iterations; the response is sent then.
     */
    private void runSettings(Handle h, Map<String, Object> params, Reply reply)
            throws RpcException {
        Long delay = null;
        if (params.containsKey("delayMillis")) {
            Object d = params.get("delayMillis");
            if (!(d instanceof Number n) || n.doubleValue() < 0) {
                throw new RpcException(RpcException.INVALID_PARAMS,
                        "delayMillis must be a number, 0 or more");
            }
            delay = (long) (n.doubleValue() * 1_000_000L);
        }
        boolean setSpeed = params.containsKey("speed");
        double speed = speedParam(params);
        boolean setStopWhen = params.containsKey("stopWhen");
        String stopWhen = setStopWhen ? optionalString(params, "stopWhen") : null;
        boolean hasStream = params.containsKey("stream");
        Map<String, Object> streams = optionalMap(params, "stream");
        boolean setView = hasStream && streams.containsKey("view");
        boolean setAgents = hasStream && streams.containsKey("agents");
        Stream view = setView ? stream(streams, "view") : null;
        Stream agentsRate = setAgents ? stream(streams, "agents") : null;
        Long newDelay = delay;
        synchronized (h) {
            Run run = h.run;
            if (run == null || run.experiment) {
                // Nothing to change; the client may have raced the run's end.
                reply.ok(Map.of("applied", false));
                return;
            }
            if (newDelay != null) {
                run.delayNanos = newDelay;
            }
            if (setSpeed) {
                run.speed = speed;
            }
            h.betweenIterations.add(() -> {
                if (setStopWhen) {
                    if (stopWhen == null || stopWhen.isBlank()) {
                        run.condition = null;
                    } else {
                        try {
                            run.condition = h.ws.compileReporter(stopWhen);
                        } catch (CompilerException e) {
                            reply.error(compilerError(e, reporterOffset(h), stopWhen));
                            return;
                        }
                    }
                }
                if (setView) {
                    run.view = view == null ? null : new Emitter(outbox, view, (seq, ticks) ->
                            ViewFrame.encode(h.id, run.id, seq, ticks, h.ws.exportView()),
                            run.view);
                }
                if (setAgents) {
                    run.agents = agentsRate == null ? null : new Emitter(outbox, agentsRate,
                            (seq, ticks) -> AgentState.encode(h.id, run.id, seq, ticks,
                                    h.ws.world()), run.agents);
                }
                reply.ok(Map.of("applied", true));
            });
        }
    }

    /**
     * Evaluates reporters on a clone of the main random number generator, the way BehaviorSpace
     * evaluates metrics, so observing never changes the run.
     */
    private Map<String, Object> observe(Handle h, List<String> reporters) {
        return observe(h, reporters, onJobThread(h));
    }

    /**
     * True on NetLogo's job thread: inside a run's job, between two iterations or at a
     * {@code display}. A job added from there would wait for itself, so work done there calls
     * NetLogo directly instead of adding jobs.
     */
    private static boolean onJobThread(Handle h) {
        return h.ws.jobManager().onJobThread();
    }

    /**
     * {@code inIteration}: called on NetLogo's job thread from the model's own code (at a
     * {@code display}), where the reporter is called directly, as NetLogo calls a plot's
     * reporters during {@code tick}; a job added from there would wait for itself.
     */
    private Map<String, Object> observe(Handle h, List<String> reporters, boolean inIteration) {
        List<Object> values = new ArrayList<>(reporters.size());
        for (String source : reporters) {
            Map<String, Object> entry = new LinkedHashMap<>();
            try {
                Procedure proc = h.reporterCache.get(source);
                if (proc == null) {
                    proc = h.ws.compileReporter(source);
                    h.reporterCache.put(source, proc);
                }
                SimpleJobOwner owner = new SimpleJobOwner(
                        "Logos observe", h.ws.world().mainRNG().clone(), AgentKindJ.Observer());
                if (inIteration) {
                    try {
                        Object v = h.ws.jobManager().callReporterProcedure(owner,
                                h.ws.world().agentSetOfKind(AgentKindJ.Observer()), h.ws, proc);
                        entry.put("ok", Values.toJson(v));
                    } catch (LogoException e) {
                        entry.put("error", errorData(runtimeError(e)));
                    } catch (RuntimeException e) {
                        // Anything else NetLogo throws there is this reporter's error, not the
                        // model's: the request is still answered and the display goes on.
                        entry.put("error", errorData(new RpcException(RpcException.RUNTIME_ERROR,
                                String.valueOf(e), Map.of())));
                    }
                    values.add(entry);
                    continue;
                }
                h.ws.clearLastLogoException();
                Object v = h.ws.runCompiledReporter(owner, proc);
                LogoException failure = h.ws.lastLogoException();
                if (failure != null) {
                    h.ws.clearLastLogoException();
                    entry.put("error", errorData(runtimeError(failure)));
                } else {
                    entry.put("ok", Values.toJson(v));
                }
            } catch (CompilerException e) {
                entry.put("error", errorData(compilerError(e, reporterOffset(h), source)));
            }
            values.add(entry);
        }
        Map<String, Object> result = new LinkedHashMap<>();
        result.put("ticks", ticks(h));
        result.put("values", values);
        return result;
    }

    // ------------------------------------------------------------------ runs

    /** Fails with Busy if the workspace is running. */
    private static Handle idle(Handle h) throws RpcException {
        synchronized (h) {
            if (h.run != null) {
                throw new RpcException(RpcException.BUSY, "workspace " + h.id + " is running",
                        Map.of("run", h.run.id));
            }
        }
        return h;
    }

    private void observeNowOrBetweenIterations(Handle h, Reply reply, List<String> reporters)
            throws RpcException {
        synchronized (h) {
            if (h.run != null) {
                h.betweenIterations.add(new Observation(h, reply, reporters));
                return;
            }
        }
        onThread(h, reply, x -> observe(x, reporters));
    }

    /**
     * A {@code workspace.observe} that came during a run. It is answered between two
     * iterations, or at a {@code display} inside one when it is the next request waiting, so a
     * client can read the state the display's frames show.
     */
    private final class Observation implements Runnable {
        private final Handle h;
        private final Reply reply;
        private final List<String> reporters;

        Observation(Handle h, Reply reply, List<String> reporters) {
            this.h = h;
            this.reply = reply;
            this.reporters = reporters;
        }

        @Override
        public void run() {
            reply.ok(observe(h, reporters));
        }

        /** On NetLogo's job thread, part way through an iteration. */
        void atDisplay() {
            reply.ok(observe(h, reporters, true));
        }
    }

    private void startRun(Handle h, Map<String, Object> params, Reply reply)
            throws RpcException {
        String source = string(params, "source");
        Long repeat = optionalLong(params, "repeat");
        if (repeat != null && repeat < 0) {
            throw new RpcException(RpcException.INVALID_PARAMS, "repeat must not be negative");
        }
        // forever buttons of turtles, patches and links are reserved for later; the
        // field is here so the message shape doesn't change when they come.
        Map<String, Object> agentsSpec = optionalMap(params, "agents");
        Object kind = agentsSpec.getOrDefault("kind", "observer");
        if (!"observer".equals(kind)) {
            throw new RpcException(RpcException.INVALID_PARAMS,
                    "runs as " + kind + " are not supported yet; only \"observer\"");
        }
        String stopWhen = optionalString(params, "stopWhen");
        Object delayParam = params.getOrDefault("delayMillis", 0L);
        if (!(delayParam instanceof Number delayNumber) || delayNumber.doubleValue() < 0) {
            throw new RpcException(RpcException.INVALID_PARAMS,
                    "delayMillis must be a number, 0 or more");
        }
        double speed = speedParam(params);
        Map<String, Object> stream = optionalMap(params, "stream");
        Stream view = stream(stream, "view");
        Stream agents = stream(stream, "agents");
        Map<String, Object> observeSpec = optionalMap(stream, "observe");
        List<String> observeReporters = observeSpec.isEmpty() ? List.of()
                : stringList(observeSpec, "reporters");
        long observeEvery = observeSpec.isEmpty() ? 0 : positiveLong(observeSpec, "everyTicks", 1);

        Run run;
        synchronized (h) {
            idle(h);
            run = new Run(++h.runCount);
            run.delayNanos = (long) (delayNumber.doubleValue() * 1_000_000L);
            run.speed = speed;
            h.run = run;
        }
        onThreadRaw(h, () -> {
            Procedure proc;
            try {
                // __experimentstepend makes a top-level stop in the procedure end the run, the
                // same way BehaviorSpace detects it (lab/Worker.scala at v7.0.4).
                proc = h.ws.compileCommands(source + "\n__experimentstepend");
            } catch (CompilerException e) {
                endRun(h);
                reply.error(compilerError(e, compiledCommandOffset(h), source));
                return;
            }
            Procedure condition = null;
            if (stopWhen != null && !stopWhen.isBlank()) {
                try {
                    condition = h.ws.compileReporter(stopWhen);
                } catch (CompilerException e) {
                    endRun(h);
                    reply.error(compilerError(e, reporterOffset(h), stopWhen));
                    return;
                }
            }
            run.condition = condition;
            reply.ok(Map.of("run", run.id));
            if (view != null) {
                run.view = new Emitter(outbox, view, (seq, ticks) ->
                        ViewFrame.encode(h.id, run.id, seq, ticks, h.ws.exportView()), null);
            }
            if (agents != null) {
                run.agents = new Emitter(outbox, agents, (seq, ticks) ->
                        AgentState.encode(h.id, run.id, seq, ticks, h.ws.world()), null);
            }
            runLoop(h, run, proc, repeat, observeReporters, observeEvery);
        }, reply);
    }

    /**
     * Evaluates a stop condition through the observation path, on a clone of the main random
     * number generator. Returns null when it reports true or false, otherwise the
     * error to end the run with.
     */
    private Object conditionMet(Handle h, Procedure condition) {
        SimpleJobOwner owner = new SimpleJobOwner(
                "Logos stop condition", h.ws.world().mainRNG().clone(), AgentKindJ.Observer());
        if (onJobThread(h)) {
            // Between two iterations, inside the run's job.
            Object v;
            try {
                v = h.ws.jobManager().callReporterProcedure(owner,
                        h.ws.world().agentSetOfKind(AgentKindJ.Observer()), h.ws, condition);
            } catch (LogoException e) {
                return errorData(runtimeError(e));
            }
            return v instanceof Boolean b ? b : errorData(new RpcException(
                    RpcException.RUNTIME_ERROR,
                    "The stop condition reported " + Values.toJson(v) + ", not true or false.",
                    Map.of()));
        }
        h.ws.clearLastLogoException();
        Object v = h.ws.runCompiledReporter(owner, condition);
        LogoException failure = h.ws.lastLogoException();
        if (failure != null) {
            h.ws.clearLastLogoException();
            return errorData(runtimeError(failure));
        }
        if (v instanceof Boolean b) {
            return b;
        }
        return errorData(new RpcException(RpcException.RUNTIME_ERROR,
                "The stop condition reported " + Values.toJson(v) + ", not true or false.",
                Map.of()));
    }

    private void runLoop(Handle h, Run run, Procedure proc, Long repeat,
            List<String> observeReporters, long observeEvery) {
        long started = System.nanoTime();
        RunState st = new RunState();
        String reason;
        Map<String, Object> error = null;
        // Plot changes go at most at the view's frame rate.
        long plotGap = run.view != null ? run.view.rate.minIntervalNanos()
                : (long) (1_000_000_000L / Math.max(1, h.ws.frameRate()));
        try {
            if (run.view != null) {
                run.view.first(h);
            }
            if (run.agents != null) {
                run.agents.first(h);
            }
            DisplayWorkspace.onDisplay(h.ws, () -> atDisplay(h, run));
            st.reason = beforeIteration(h, run, repeat, st);
            if (st.reason == null) {
                IterationHook.install(proc, stoppedByCode -> {
                    try {
                        if (stoppedByCode) {
                            // That iteration still counts and is shown.
                            st.reason = "stopped";
                            afterIteration(h, run, st, plotGap, observeReporters, observeEvery);
                            return false;
                        }
                        if (!afterIteration(h, run, st, plotGap, observeReporters,
                                observeEvery)) {
                            return false;
                        }
                        pause(h, run, Math.max(st.iterationStart, run.lastDisplay));
                        st.reason = beforeIteration(h, run, repeat, st);
                        return st.reason == null;
                    } catch (IOException e) {
                        log.println("logos-bridge: output failed during run: " + e.getMessage());
                        st.reason = "error";
                        st.error = Map.of("code", (long) RpcException.INTERNAL,
                                "message", "output failed");
                        return false;
                    } catch (RuntimeException e) {
                        log.println("logos-bridge: internal error during run");
                        e.printStackTrace(log);
                        st.reason = "error";
                        st.error = errorData(new RpcException(RpcException.INTERNAL,
                                String.valueOf(e), Map.of("javaStack", Bridge.stackTrace(e))));
                        return false;
                    }
                });
                SimpleJobOwner owner = new SimpleJobOwner(
                        "Logos run", h.ws.world().mainRNG(), AgentKindJ.Observer());
                h.ws.clearLastLogoException();
                h.ws.runCompiledCommands(owner, proc);
                LogoException failure = h.ws.lastLogoException();
                if (failure != null) {
                    h.ws.clearLastLogoException();
                    st.reason = "error";
                    st.error = errorData(runtimeError(failure));
                    // The iteration ended part way: the end of the run takes its state.
                    Recording rec = h.recording;
                    if (rec != null) {
                        rec.markChanged();
                    }
                } else if (st.reason == null) {
                    // The job ended without the hook ending it: the commands ran stop at the
                    // top level (NetLogo's forever-button rule). That iteration still counts
                    // and is shown.
                    st.reason = "stopped";
                    afterIteration(h, run, st, plotGap, observeReporters, observeEvery);
                }
            }
            reason = st.reason;
            error = st.error;
            // Make sure the client sees the final state.
            if (run.view != null) {
                run.view.last(h, st.iterations);
            }
            if (run.agents != null) {
                run.agents.last(h, st.iterations);
            }
            Recording rec = h.recording;
            if (rec != null) {
                rec.atEnd(h.ws::exportView);
            }
            sendPlotChanges(h, run.id);
        } catch (IOException e) {
            log.println("logos-bridge: output failed during run: " + e.getMessage());
            reason = "error";
            error = Map.of("code", (long) RpcException.INTERNAL, "message", "output failed");
        } catch (RuntimeException e) {
            log.println("logos-bridge: internal error during run");
            e.printStackTrace(log);
            reason = "error";
            error = errorData(new RpcException(RpcException.INTERNAL, String.valueOf(e),
                    Map.of("javaStack", Bridge.stackTrace(e))));
        }
        DisplayWorkspace.onDisplay(h.ws, null);
        endRun(h);
        Map<String, Object> note = new LinkedHashMap<>();
        note.put("workspace", h.id);
        note.put("run", run.id);
        note.put("reason", reason);
        note.put("iterations", st.iterations);
        note.put("ticks", ticks(h));
        note.put("elapsedMillis", (System.nanoTime() - started) / 1_000_000.0);
        note.put("error", error);
        try {
            outbox.notify("run.finished", note);
        } catch (IOException e) {
            log.println("logos-bridge: cannot send run.finished: " + e.getMessage());
        }
    }

    /**
     * Before an iteration: carries out the requests that came for the run, then says why the
     * run ends now ("halted", "completed"), or null to run the next iteration.
     */
    private String beforeIteration(Handle h, Run run, Long repeat, RunState st) {
        drainBetweenIterations(h);
        if (run.stopRequested) {
            return "halted";
        }
        if (repeat != null && st.iterations >= repeat) {
            return "completed";
        }
        st.iterationStart = System.nanoTime();
        return null;
    }

    /**
     * After an iteration: the streams, plots and observations it is due, then the stop
     * condition. False when the stop condition ended the run ({@code st.reason} says why).
     */
    private boolean afterIteration(Handle h, Run run, RunState st, long plotGap,
            List<String> observeReporters, long observeEvery) throws IOException {
        st.iterations++;
        double progress = progress(h, st.iterations);
        Recording rec = h.recording;
        if (rec != null) {
            double t = h.ws.world().ticks();
            rec.atTick(h.ws::exportView, progress, t < 0 ? null : t, true);
        }
        // Settings may have replaced an emitter between iterations.
        Emitter v = run.view;
        Emitter a = run.agents;
        if (v != null) {
            v.afterIteration(h, st.iterations, progress);
        }
        if (a != null) {
            a.afterIteration(h, st.iterations, progress);
        }
        if (h.plots != null && System.nanoTime() >= st.plotsDue) {
            sendPlotChanges(h, run.id);
            st.plotsDue = System.nanoTime() + plotGap;
        }
        if (observeEvery > 0 && progress - st.lastObserveProgress >= observeEvery) {
            Map<String, Object> obs = observe(h, observeReporters);
            Map<String, Object> note = new LinkedHashMap<>();
            note.put("workspace", h.id);
            note.put("run", run.id);
            note.putAll(obs);
            outbox.notify("run.observed", note);
            st.lastObserveProgress = progress;
        }
        if (st.reason != null) {
            // Called after the job ended with a top-level stop: no condition to check.
            return false;
        }
        Procedure condition = run.condition;
        if (condition != null) {
            Object met = conditionMet(h, condition);
            if (Boolean.TRUE.equals(met)) {
                st.reason = "condition";
                return false;
            }
            if (met instanceof Map<?, ?> err) {
                @SuppressWarnings("unchecked")
                Map<String, Object> e = (Map<String, Object>) err;
                st.reason = "error";
                st.error = e;
                return false;
            }
        }
        return true;
    }

    /**
     * Waits the run's delay after an iteration. Commands, observations and settings that
     * arrive meanwhile run at once, and a stop ends the wait.
     */
    private void pause(Handle h, Run run, long iterationStart) {
        long until = System.nanoTime() + run.delayNanos;
        double speed = run.speed;
        if (!Double.isNaN(speed)) {
            // NetLogo's pacing: at most the frame rate's worth of ticks per second around the
            // middle of the slider, and a pause after each tick below it.
            long paced = iterationStart + Speed.iterationGapNanos(speed, h.ws.frameRate());
            until = Math.max(until, paced) + Speed.slowdownNanos(speed);
        }
        if (until <= System.nanoTime()) {
            return;
        }
        while (!run.stopRequested) {
            drainBetweenIterations(h);
            long left = until - System.nanoTime();
            // A settings change that speeds the run up ends the wait.
            if (left <= 0 || (run.delayNanos == 0 && Double.isNaN(run.speed))) {
                return;
            }
            try {
                Thread.sleep(Math.min(10, Math.max(1, left / 1_000_000L)));
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                return;
            }
        }
    }

    /**
     * The model's code ran {@code display} during a run's iteration (called on NetLogo's job
     * thread, while the workspace's own thread waits for the iteration). NetLogo's window
     * redraws the view there, paced as a tick is; so the run sends a frame of each stream that
     * is due, answers the observations that wait, and waits out its pace before the code goes
     * on, so the picture stays as long as NetLogo's window holds a redraw. A recording takes
     * its frame first. Without streams or a recording it does nothing, so a run that shows
     * nothing is as fast as one without streams.
     */
    private void atDisplay(Handle h, Run run) {
        recordAtDisplay(h);
        Emitter v = run.view;
        Emitter a = run.agents;
        if (v == null && a == null) {
            return;
        }
        long drawn = System.nanoTime();
        try {
            if (v != null) {
                v.atDisplay(h);
            }
            if (a != null) {
                a.atDisplay(h);
            }
        } catch (IOException e) {
            log.println("logos-bridge: output failed at a display: " + e.getMessage());
        }
        answerObservations(h);
        double speed = run.speed;
        if (!Double.isNaN(speed)) {
            long until = drawn + Speed.iterationGapNanos(speed, h.ws.frameRate())
                    + Speed.slowdownNanos(speed);
            while (!run.stopRequested) {
                long left = until - System.nanoTime();
                if (left <= 0 || Double.isNaN(run.speed)) {
                    break;
                }
                try {
                    Thread.sleep(Math.min(10, Math.max(1, left / 1_000_000L)));
                } catch (InterruptedException e) {
                    // NetLogo interrupts its job thread to halt; leave that for it to see.
                    Thread.currentThread().interrupt();
                    break;
                }
                answerObservations(h);
            }
        }
        run.lastDisplay = System.nanoTime();
    }

    /** Answers the observations at the head of the queue; a command there waits its turn. */
    private void answerObservations(Handle h) {
        while (true) {
            Observation o;
            synchronized (h) {
                if (!(h.betweenIterations.peek() instanceof Observation next)) {
                    return;
                }
                h.betweenIterations.poll();
                o = next;
            }
            o.atDisplay();
        }
    }

    private void drainBetweenIterations(Handle h) {
        while (true) {
            Runnable task;
            synchronized (h) {
                task = h.betweenIterations.poll();
            }
            if (task == null) {
                return;
            }
            task.run();
        }
    }

    /** Clears the active run and answers anything still queued for it. */
    private void endRun(Handle h) {
        List<Runnable> leftover = new ArrayList<>();
        synchronized (h) {
            h.run = null;
            leftover.addAll(h.betweenIterations);
            h.betweenIterations.clear();
        }
        // Queued commands still run, now outside the run, and get their responses.
        leftover.forEach(Runnable::run);
    }

    /** Ticks when the model uses them, otherwise the iteration count. */
    private static double progress(Handle h, long iterations) {
        double t = h.ws.world().ticks();
        return t < 0 ? iterations : t;
    }

    /** Like onThread, for tasks that send their own reply. */
    private void onThreadRaw(Handle h, Runnable task, Reply reply) throws RpcException {
        try {
            h.thread.execute(task);
        } catch (RejectedExecutionException e) {
            endRun(h);
            throw noSuchWorkspace(h.id);
        }
    }

    // ------------------------------------------------------------------ shutdown

    /** Halts and disposes every workspace, spending at most {@code budgetMillis}. */
    void closeAll(long budgetMillis) {
        long deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(budgetMillis);
        List<Handle> all = new ArrayList<>(handles.values());
        handles.clear();
        for (Handle h : all) {
            synchronized (h) {
                if (h.run != null) {
                    h.run.stop();
                }
            }
            h.flow.hold();
            if (h.ws != null) {
                h.ws.halt();
            }
            h.thread.shutdown();
        }
        for (Handle h : all) {
            long left = deadline - System.nanoTime();
            if (left <= 0) {
                break;
            }
            try {
                h.thread.awaitTermination(left, TimeUnit.NANOSECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                return;
            }
        }
        Thread disposer = new Thread(() -> all.forEach(Workspaces::disposeQuietly),
                "logos-dispose");
        disposer.setDaemon(true);
        disposer.start();
        try {
            disposer.join(Math.max(1, TimeUnit.NANOSECONDS.toMillis(deadline - System.nanoTime())));
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    int size() {
        return handles.size();
    }

    // ------------------------------------------------------------------ helpers

    private Handle handle(Map<String, Object> params) throws RpcException {
        if (!(params.get("workspace") instanceof Long id)) {
            throw new RpcException(RpcException.INVALID_PARAMS, "workspace must be an integer");
        }
        Handle h = handles.get(id);
        if (h == null) {
            throw noSuchWorkspace(id);
        }
        return h;
    }

    private static Object ticks(Handle h) {
        double t = h.ws.world().ticks();
        return t < 0 ? null : t;
    }

    private static String modelVersion(String text) {
        Matcher m = MODEL_VERSION.matcher(text.substring(0, Math.min(text.length(), 4096)));
        return m.find() ? m.group(1) : null;
    }

    private static void disposeQuietly(Handle h) {
        if (h.ws == null) {
            return;
        }
        try {
            h.ws.dispose();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (RuntimeException e) {
            // Disposal failures don't matter: the workspace is being thrown away.
        }
        h.ws = null;
    }
}
