"""Native blocks for NetLogo models: one file that NetLogo runs as plain NetLogo and Logos's native
engine runs with native code (the landscape or multiplex extension) in the same places.

The format and what Logos does with it are in crates/logos-syntax/src/native.rs (the Rust side,
which this file is held to by crates/logos-syntax/tests/native_python.rs). In short, a block is

    ; --- @logos:native landscape ---
    ; sha256 <hash of the lines below>
    ; <the native lines, each held as a comment>
    ; --- @logos:plain ---
    <the plain NetLogo lines, live>
    ; --- @logos:end ---

Written from that description and checked against the behavior NetLogo 7.0.4 shows.

    python tools/native_blocks.py block FEATURE NATIVE.txt PLAIN.txt     print one block
    python tools/native_blocks.py dual FEATURE PLAIN.nls NATIVE.nls      print the file with a block
                                                                         for every place they differ
    python tools/native_blocks.py native FILE                            print what Logos's engine compiles
    python tools/native_blocks.py plain FILE                             print what NetLogo runs
"""
import difflib
import hashlib
import re
import sys

NATIVE_TAG = "@logos:native"
PLAIN_TAG = "@logos:plain"
END_TAG = "@logos:end"


def _marker(line):
    m = re.fullmatch(r"\s*;\s*---\s*(@logos:\S+)(?:\s+(.*?))?\s*---\s*", line)
    return (m.group(1), (m.group(2) or "").strip()) if m else None


def _hash(inner):
    return hashlib.sha256("\n".join(l.rstrip() for l in inner).encode("utf-8")).hexdigest()


def block(feature, native, plain):
    """A native block: `native` and `plain` are lists of lines (without line endings)."""
    inner = [("; " + l) if l else ";" for l in native]
    inner.append(f"; --- {PLAIN_TAG} ---")
    inner.extend(plain)
    return [f"; --- {NATIVE_TAG} {feature} ---", f"; sha256 {_hash(inner)}"] + inner + [f"; --- {END_TAG} ---"]


def blocks_of(lines):
    """Each native block in `lines`: (first index, last index, feature, native lines, plain lines),
    for the blocks that are whole and unedited (what Logos's engine trusts)."""
    out = []
    i = 0
    while i < len(lines):
        mk = _marker(lines[i])
        if not (mk and mk[0] == NATIVE_TAG):
            i += 1
            continue
        end = next((k for k in range(i + 1, len(lines)) if (_marker(lines[k]) or ("",))[0] == END_TAG), None)
        if end is None:
            break
        inner = lines[i + 1:end]
        if inner and inner[0].startswith("; sha256 ") and inner[0].rstrip()[len("; sha256 "):] == _hash(inner[1:]):
            rest = inner[1:]
            plain_at = [k for k, l in enumerate(rest) if (_marker(l) or ("",))[0] == PLAIN_TAG]
            includes = any(re.sub(r"^;+\s*", "", l).lower().startswith("__includes") for l in rest)
            if not includes and len(plain_at) == 1 and all((_marker(l) or ("",))[0] in ("", PLAIN_TAG) for l in rest):
                native = [re.sub(r"^; ?", "", l, count=1) for l in rest[:plain_at[0]]]
                out.append((i, end, mk[1], native, rest[plain_at[0] + 1:]))
        i = end + 1
    return out


def native_view(text):
    """The lines Logos's engine compiles: native halves live, plain halves dropped."""
    lines = text.split("\n")
    out, i = [], 0
    found = {b[0]: b for b in blocks_of(lines)}
    while i < len(lines):
        if i in found:
            out.extend(found[i][3])
            i = found[i][1] + 1
        else:
            out.append(lines[i])
            i += 1
    return "\n".join(out)


def plain_view(text):
    """The lines NetLogo runs: plain halves live, native halves are comments (dropped here)."""
    lines = text.split("\n")
    out, i = [], 0
    found = {b[0]: b for b in blocks_of(lines)}
    while i < len(lines):
        if i in found:
            out.extend(found[i][4])
            i = found[i][1] + 1
        else:
            out.append(lines[i])
            i += 1
    return "\n".join(out)


def make_dual(feature, plain_text, native_text):
    """The file that holds `plain_text` for NetLogo and `native_text` for Logos: lines both
    versions have stay as they are, and each place they differ becomes a block."""
    plain, native = plain_text.split("\n"), native_text.split("\n")
    out = []
    for op, a0, a1, b0, b1 in difflib.SequenceMatcher(None, plain, native, autojunk=False).get_opcodes():
        if op == "equal":
            out.extend(plain[a0:a1])
        else:
            out.extend(block(feature, native[b0:b1], plain[a0:a1]))
    return "\n".join(out)


def _out(text):
    """Written as UTF-8 with LF line ends, whatever the platform does to a print."""
    sys.stdout.buffer.write(text.encode("utf-8"))


if __name__ == "__main__":
    cmd, args = sys.argv[1], sys.argv[2:]
    read = lambda p: open(p, encoding="utf-8", newline="").read().replace(chr(13) + chr(10), chr(10))
    if cmd == "block":
        n, p = read(args[1]).rstrip("\n").split("\n"), read(args[2]).rstrip("\n").split("\n")
        _out(chr(10).join(block(args[0], [] if n == [""] else n, [] if p == [""] else p)) + chr(10))
    elif cmd == "dual":
        _out(make_dual(args[0], read(args[1]), read(args[2])))
    elif cmd == "native":
        _out(native_view(read(args[0])))
    elif cmd == "plain":
        _out(plain_view(read(args[0])))
    else:
        sys.exit(__doc__)
