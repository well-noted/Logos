// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.util.ArrayList;
import java.util.Base64;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicLong;
import org.nlogo.core.LogoList;
import org.nlogo.hubnet.mirroring.ClearOverride;
import org.nlogo.hubnet.mirroring.OverrideList;
import org.nlogo.hubnet.mirroring.SendOverride;
import org.nlogo.hubnet.protocol.AgentPerspectiveMessage;
import org.nlogo.hubnet.protocol.Message;
import org.nlogo.hubnet.protocol.OverrideMessage;
import org.nlogo.hubnet.protocol.PlotControl;
import org.nlogo.hubnet.protocol.TestClient;
import org.nlogo.hubnet.protocol.ViewUpdate;
import org.nlogo.hubnet.protocol.WidgetControl;
import scala.Option;

/**
 * HubNet clients for tests (`hubnet.*`, PROTOCOL.md): NetLogo's own test client connected to a
 * HubNet server, NetLogo's in this process or another on the network, so that a test can play a
 * client against either and compare what each sends. Each message received is reported as
 * NetLogo prints it, a view update as its bytes.
 */
final class HubNetClients {
    /** How long a log-in may wait for the server's answers. */
    private static final long LOG_IN_SECONDS = 20;

    private final Map<Long, TestClient> clients = new ConcurrentHashMap<>();
    private final AtomicLong next = new AtomicLong(1);
    private final ExecutorService pool = Executors.newCachedThreadPool(r -> {
        Thread t = new Thread(r, "hubnet-test-client");
        t.setDaemon(true);
        return t;
    });

    Object dispatch(String method, Map<String, Object> params) throws RpcException {
        return switch (method) {
            case "hubnet.connect" -> connect(params);
            case "hubnet.send" -> {
                client(params).sendActivityCommand(string(params, "tag"), value(params.get("value")));
                yield Map.of();
            }
            case "hubnet.receive" -> receive(params);
            case "hubnet.close" -> {
                TestClient c = client(params);
                try {
                    c.close(params.get("reason") instanceof String r ? r : "");
                } catch (Exception e) {
                    // The server may have dropped the connection already. NetLogo's client is
                    // Scala code, so its socket error comes out unchecked; left alone it would
                    // reach the bridge's main loop as an output error and end the bridge
                    // (Linux: "Broken pipe" when the client writes its exit message).
                }
                clients.values().remove(c);
                yield Map.of();
            }
            default -> throw new RpcException(
                    RpcException.METHOD_NOT_FOUND, "unknown method " + method);
        };
    }

    /** Connects a client and logs it in: its number, and the activity and interface it got. */
    private Map<String, Object> connect(Map<String, Object> params) throws RpcException {
        String host = params.get("host") instanceof String h ? h : "127.0.0.1";
        if (!(params.get("port") instanceof Long port)) {
            throw new RpcException(RpcException.INVALID_PARAMS, "port must be an integer");
        }
        String type = params.get("clientType") instanceof String t ? t : "COMPUTER";
        String user = string(params, "userId");
        // The log-in waits for the server's answers; a server that never answers fails the
        // call rather than holding up the bridge's other requests.
        Future<TestClient> loggingIn =
                pool.submit(() -> new TestClient(user, type, host, port.intValue(), pool));
        TestClient client;
        try {
            client = loggingIn.get(LOG_IN_SECONDS, TimeUnit.SECONDS);
        } catch (ExecutionException e) {
            throw new RpcException(RpcException.RUNTIME_ERROR, String.valueOf(e.getCause()));
        } catch (TimeoutException e) {
            loggingIn.cancel(true);
            throw new RpcException(RpcException.RUNTIME_ERROR,
                    "the server didn't answer the log-in in " + LOG_IN_SECONDS + " seconds");
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new RpcException(RpcException.RUNTIME_ERROR, "interrupted while logging in");
        }
        long id = next.getAndIncrement();
        clients.put(id, client);
        Map<String, Object> out = new LinkedHashMap<>();
        out.put("client", id);
        out.put("activityName", client.activityName());
        out.put("interface", String.valueOf(client.interfaceSpec()));
        return out;
    }

    /** The messages that came, waiting up to `timeoutMs` for the first and 100 ms for each after. */
    private Map<String, Object> receive(Map<String, Object> params) throws RpcException {
        TestClient client = client(params);
        long wait = params.get("timeoutMs") instanceof Long t ? t : 1000L;
        List<Object> messages = new ArrayList<>();
        while (true) {
            Option<Message> m = client.nextMessage(wait);
            if (m.isEmpty()) {
                break;
            }
            messages.add(describe(m.get()));
            wait = 100L;
        }
        Map<String, Object> out = new LinkedHashMap<>();
        out.put("messages", messages);
        out.put("dead", client.dead());
        return out;
    }

    private static Object describe(Message m) {
        Map<String, Object> out = new LinkedHashMap<>();
        out.put("kind", m.getClass().getSimpleName());
        if (m instanceof ViewUpdate v) {
            out.put("bytes", Base64.getEncoder().encodeToString(v.worldData()));
        } else if (m instanceof AgentPerspectiveMessage p) {
            out.put("bytes", Base64.getEncoder().encodeToString(p.bytes()));
        } else if (m instanceof WidgetControl w) {
            out.put("tag", w.tag());
            out.put("value", Values.toJson(w.content()));
        } else if (m instanceof OverrideMessage o) {
            out.put("clear", o.clear());
            if (o.data() instanceof OverrideList list) {
                out.put("agents", String.valueOf(list.type));
                out.put("variable", (long) list.variable);
            }
            if (o.data() instanceof SendOverride send) {
                Map<String, Object> values = new java.util.TreeMap<>();
                send.overrides().foreach(pair -> values.put(
                        String.valueOf(pair._1()), Values.toJson(pair._2())));
                out.put("overrides", values);
            } else if (o.data() instanceof ClearOverride clear) {
                List<Object> who = new ArrayList<>();
                clear.agents().foreach(w -> who.add(w));
                out.put("who", who);
            }
        } else if (m instanceof PlotControl p) {
            out.put("plot", p.plotName());
            out.put("value", Values.toJson(p.content()));
            out.put("text", String.valueOf(p.content()));
        } else {
            out.put("text", String.valueOf(m));
        }
        return out;
    }

    private TestClient client(Map<String, Object> params) throws RpcException {
        TestClient c = params.get("client") instanceof Long id ? clients.get(id) : null;
        if (c == null) {
            throw new RpcException(RpcException.INVALID_PARAMS, "no such client");
        }
        return c;
    }

    private static String string(Map<String, Object> params, String name) throws RpcException {
        if (params.get(name) instanceof String s) {
            return s;
        }
        throw new RpcException(RpcException.INVALID_PARAMS, name + " must be a string");
    }

    /** A JSON value as NetLogo's: numbers as doubles, arrays as lists. */
    private static Object value(Object v) {
        if (v instanceof Long l) {
            return l.doubleValue();
        }
        if (v instanceof List<?> items) {
            List<Object> out = new ArrayList<>();
            for (Object item : items) {
                out.add(value(item));
            }
            return LogoList.fromJava(out);
        }
        return v;
    }

    void closeAll() {
        for (TestClient c : clients.values()) {
            try {
                c.close("");
            } catch (RuntimeException e) {
                // A client already gone has nothing to close.
            }
        }
        clients.clear();
        pool.shutdownNow();
    }
}
