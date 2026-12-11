// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/** Reads the parameters of a request (PROTOCOL.md section 4), failing with InvalidParams. */
final class Params {
    private Params() {}

    static String string(Map<String, Object> params, String name) throws RpcException {
        if (!(params.get(name) instanceof String s)) {
            throw new RpcException(RpcException.INVALID_PARAMS, name + " must be a string");
        }
        return s;
    }

    static List<String> stringList(Map<String, Object> params, String name)
            throws RpcException {
        if (!(params.get(name) instanceof List<?> list)) {
            throw new RpcException(RpcException.INVALID_PARAMS, name + " must be a list");
        }
        List<String> out = new ArrayList<>(list.size());
        for (Object o : list) {
            if (!(o instanceof String s)) {
                throw new RpcException(RpcException.INVALID_PARAMS,
                        name + " must contain only strings");
            }
            out.add(s);
        }
        return out;
    }

    static String optionalString(Map<String, Object> params, String name)
            throws RpcException {
        Object v = params.get(name);
        if (v == null) {
            return null;
        }
        if (!(v instanceof String s)) {
            throw new RpcException(RpcException.INVALID_PARAMS, name + " must be a string");
        }
        return s;
    }

    static long requiredLong(Map<String, Object> params, String name)
            throws RpcException {
        Long v = optionalLong(params, name);
        if (v == null) {
            throw new RpcException(RpcException.INVALID_PARAMS, name + " must be an integer");
        }
        return v;
    }

    static Long optionalLong(Map<String, Object> params, String name)
            throws RpcException {
        Object v = params.get(name);
        if (v == null) {
            return null;
        }
        if (!(v instanceof Long l)) {
            throw new RpcException(RpcException.INVALID_PARAMS, name + " must be an integer");
        }
        return l;
    }

    static long positiveLong(Map<String, Object> params, String name, long dflt)
            throws RpcException {
        Long v = optionalLong(params, name);
        if (v == null) {
            return dflt;
        }
        if (v < 1) {
            throw new RpcException(RpcException.INVALID_PARAMS, name + " must be at least 1");
        }
        return v;
    }

    @SuppressWarnings("unchecked")
    static Map<String, Object> optionalMap(Map<String, Object> params, String name)
            throws RpcException {
        Object v = params.get(name);
        if (v == null) {
            return Map.of();
        }
        if (!(v instanceof Map<?, ?> m)) {
            throw new RpcException(RpcException.INVALID_PARAMS, name + " must be an object");
        }
        return (Map<String, Object>) m;
    }

    static Stream stream(Map<String, Object> streams, String name) throws RpcException {
        Map<String, Object> spec = optionalMap(streams, name);
        if (streams.get(name) == null) {
            return null;
        }
        long every = positiveLong(spec, "everyTicks", 1);
        Object fps = spec.getOrDefault("maxFps", 30.0);
        if (!(fps instanceof Number n) || n.doubleValue() <= 0) {
            throw new RpcException(RpcException.INVALID_PARAMS, "maxFps must be positive");
        }
        Object update = spec.getOrDefault("update", "iteration");
        if (!"iteration".equals(update) && !"ticks".equals(update)) {
            throw new RpcException(RpcException.INVALID_PARAMS,
                    "update must be \"iteration\" or \"ticks\"");
        }
        return new Stream(every, n.doubleValue(), "ticks".equals(update));
    }

    /** The {@code speed} param: NetLogo's slider position -50 to 50, or NaN when absent. */
    static double speedParam(Map<String, Object> params) throws RpcException {
        Object v = params.get("speed");
        if (v == null) {
            return Double.NaN;
        }
        if (!(v instanceof Number n) || n.doubleValue() < -50 || n.doubleValue() > 50) {
            throw new RpcException(RpcException.INVALID_PARAMS,
                    "speed must be a number from -50 to 50");
        }
        return n.doubleValue();
    }
}
