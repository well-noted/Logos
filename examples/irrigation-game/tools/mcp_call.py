"""Call one tool of `logos mcp --headless` over stdio (newline-delimited JSON-RPC) and print the
result: how the behavior library's `behavior.apply` is run without the app.

    python tools/mcp_call.py FOLDER TOOL [ARGS.json] [LOGOS.exe]
    python tools/mcp_call.py FOLDER --list

LOGOS defaults to the LOGOS_EXE environment variable, else `logos` on the PATH.
"""
import json
import os
import subprocess
import sys

folder, tool = sys.argv[1], sys.argv[2]
args = json.load(open(sys.argv[3], encoding="utf-8")) if len(sys.argv) > 3 and tool != "--list" else {}
exe = sys.argv[4] if len(sys.argv) > 4 else os.environ.get("LOGOS_EXE", "logos")
p = subprocess.Popen([exe, "mcp", folder, "--headless", "--no-netlogo", "--allow", os.environ.get("ALLOW", "edit")], stdin=subprocess.PIPE,
                     stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")


def rpc(i, method, params=None):
    p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params or {}}) + "\n")
    p.stdin.flush()
    while True:
        line = p.stdout.readline()
        if not line:
            raise SystemExit("no answer: " + p.stderr.read()[-1500:])
        m = json.loads(line)
        if m.get("id") == i:
            return m


rpc(1, "initialize", {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "probe", "version": "0"}})
p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
p.stdin.flush()
rpc(3, "tools/call", {"name": "project_open", "arguments": {"path": folder}})
if tool == "--list":
    r = rpc(2, "tools/list")
    for t in r["result"]["tools"]:
        print(t["name"], "-", (t.get("description") or "")[:100])
else:
    r = rpc(4, "tools/call", {"name": tool, "arguments": args})
    print(json.dumps(r, indent=1)[:20000])
p.stdin.close()
p.terminate()
