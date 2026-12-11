// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.util.LinkedHashMap;
import java.util.Map;
import org.nlogo.api.LogoException;
import org.nlogo.core.CompilerException;

/** The errors and error positions the bridge reports for a workspace's code. */
final class Errors {
    private Errors() {}

    /**
     * NetLogo compiles commands and reporters typed by the user inside a generated wrapper, so
     * error positions are offset by the wrapper's length. The offset is measured once per
     * workspace by compiling something that is known to fail at its first character.
     */
    static int commandOffset(Handle h) {
        if (h.commandOffset == null) {
            h.commandOffset = 0;
            try {
                // "fd" without an argument fails to compile, so nothing runs.
                h.ws.command("fd");
            } catch (CompilerException e) {
                h.commandOffset = e.start();
            } catch (LogoException e) {
                // Not reachable: the source never compiles.
            }
        }
        return h.commandOffset;
    }

    static int compiledCommandOffset(Handle h) {
        if (h.compiledCommandOffset == null) {
            h.compiledCommandOffset = 0;
            try {
                h.ws.compileCommands("fd");
            } catch (CompilerException e) {
                h.compiledCommandOffset = e.start();
            }
        }
        return h.compiledCommandOffset;
    }

    static int reporterOffset(Handle h) {
        if (h.reporterOffset == null) {
            h.reporterOffset = 0;
            try {
                h.ws.compileReporter("logos-calibration-name-that-is-not-defined");
            } catch (CompilerException e) {
                h.reporterOffset = e.start();
            }
        }
        return h.reporterOffset;
    }

    static RpcException compilerError(CompilerException e, int offset, String source) {
        String file = e.filename();
        int start = e.start();
        int end = e.end();
        if (file == null || file.isEmpty()) {
            // Positions refer to the submitted source.
            file = null;
            start = clamp(start - offset, 0, source.length());
            end = clamp(end - offset, start, source.length());
        }
        return new RpcException(RpcException.COMPILER_ERROR, e.getMessage(),
                Map.of("span", span(start, end, file)));
    }

    static RpcException runtimeError(LogoException e) {
        Map<String, Object> data = new LinkedHashMap<>();
        data.put("agent", null);
        data.put("procedure", null);
        data.put("netlogoStack", String.valueOf(e.getMessage()));
        return new RpcException(RpcException.RUNTIME_ERROR, e.getMessage(), data);
    }

    static RpcException modelOpenFailed(String path, Exception e) {
        Map<String, Object> data = new LinkedHashMap<>();
        data.put("path", path);
        data.put("cause", String.valueOf(e));
        return new RpcException(RpcException.MODEL_OPEN_FAILED,
                "cannot open model: " + e.getMessage(), data);
    }

    static Map<String, Object> span(int start, int end, String file) {
        Map<String, Object> span = new LinkedHashMap<>();
        span.put("start", (long) start);
        span.put("end", (long) end);
        span.put("file", file);
        return span;
    }

    /** The ErrorData shape used inside observe results (PROTOCOL.md section 8). */
    static Map<String, Object> errorData(RpcException e) {
        Map<String, Object> out = new LinkedHashMap<>();
        out.put("code", (long) e.code());
        out.put("message", e.getMessage());
        if (e.data() != null) {
            out.putAll(e.data());
        }
        return out;
    }

    static int clamp(int v, int lo, int hi) {
        return Math.max(lo, Math.min(hi, v));
    }

    static RpcException noSuchWorkspace(long id) {
        return new RpcException(RpcException.NO_SUCH_WORKSPACE, "no workspace " + id);
    }
}
