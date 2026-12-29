#!/usr/bin/env python3
"""Writes latest.json, the file Logos's update check reads from the newest release.

usage: latest_json.py VERSION INSTALLER NOTES_FILE OUT

VERSION is the release's version (0.1.4, no "v"); INSTALLER is the Windows installer the release
will carry, with its signature beside it as INSTALLER.sig, made by
`cargo tauri signer sign -f KEY_FILE --app-version VERSION INSTALLER` (the release build does
not sign; the private key stays off GitHub); NOTES_FILE is plain text shown under "What's new" (at most
4000 characters are shown). The installer's address is the release's own download address
(https://github.com/well-noted/Logos/releases/download/vVERSION/NAME), the only one Logos accepts
for an install (crates/logos-app/src/update.rs). Only Windows gets a platform entry: the Linux
tarball and the macOS app are told about the release and open its page, which needs no entry.

Upload latest.json to the release last, after the installer, so no copy of Logos is offered a
file that isn't there yet.
"""

import datetime
import json
import os
import re
import sys

REPO_DOWNLOAD = "https://github.com/well-noted/Logos/releases/download/v"


def make(version: str, installer: str, notes: str, now: datetime.datetime) -> dict:
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError(f"{version!r} is not a release version like 0.1.4")
    name = os.path.basename(installer)
    if version not in name:
        raise ValueError(f"the installer {name} does not carry the version {version}")
    if not re.fullmatch(r"[A-Za-z0-9._-]+", name):
        raise ValueError(f"{name}: GitHub would rename it; use letters, digits, '.', '_' and '-'")
    with open(installer + ".sig", encoding="utf-8") as f:
        signature = f.read().strip()
    if not signature:
        raise ValueError(f"{installer}.sig is empty")
    entry = {"url": f"{REPO_DOWNLOAD}{version}/{name}", "signature": signature}
    return {
        "version": version,
        "notes": notes.strip(),
        "pub_date": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {"windows-x86_64-nsis": entry, "windows-x86_64": entry},
    }


def main(argv: list[str]) -> int:
    if len(argv) != 5:
        print(__doc__.strip().splitlines()[2], file=sys.stderr)
        return 2
    _, version, installer, notes_file, out = argv
    with open(notes_file, encoding="utf-8") as f:
        notes = f.read()
    try:
        data = make(version, installer, notes, datetime.datetime.now(datetime.timezone.utc))
    except (ValueError, OSError) as e:
        print(f"latest_json: {e}", file=sys.stderr)
        return 1
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, indent=2)
        f.write("\n")
    print(f"{out}: Logos {version}, {data['platforms']['windows-x86_64']['url']}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
