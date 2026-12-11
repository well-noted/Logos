"""Expands speed_risk.src into speed_risk_code.nls, the program NetLogo and the native tests run
(`python3 speed_risk_gen.py`). T <reporter> notes the value or the error text, C <commands> runs
them noting an error's text, M <name> notes a marker."""
import os
here = os.path.dirname(os.path.abspath(__file__))
out = []
for line in open(os.path.join(here, "speed_risk.src"), encoding="utf-8").read().split("\n"):
    s = line.strip()
    if s.startswith(";") and not s.startswith(";;"):
        continue
    if s.startswith("T "):
        out.append("  carefully [ note (%s) ] [ note error-message ]" % s[2:])
    elif s.startswith("C "):
        out.append("  carefully [ %s ] [ note error-message ]" % s[2:])
    elif s.startswith("M "):
        out.append('  note "%s"' % s[2:])
    else:
        out.append(line)
open(os.path.join(here, "speed_risk_code.nls"), "w", encoding="utf-8", newline="\n").write("\n".join(out))
