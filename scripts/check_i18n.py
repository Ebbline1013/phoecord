#!/usr/bin/env python3
"""Check the Fluent bundle: every language complete, no duplicate ids.

The one bundle is `crates/phoecord-i18n/i18n/<lang>/main.ftl`. English (`en`) is the
source. Every other language must hold exactly the same set of message and term ids
as English -- nothing missing (the app would fall back to English mid-window),
nothing extra (a leftover from a removed string) -- and each id must use exactly the
same set of `{ $variables }` as the English one. An id defined twice in one file is
an error too: Fluent keeps one of them, and which one is not obvious from the file.

Usage: python -I scripts/check_i18n.py
Exit code 1 and a list of problems when a check fails.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "crates" / "phoecord-i18n" / "i18n"
ID_RE = re.compile(r"^(-?[A-Za-z][A-Za-z0-9_-]*)[ \t]*=(.*)$")
VAR_RE = re.compile(r"\$([A-Za-z][A-Za-z0-9_-]*)")


def parse(path, errors):
    """Return {id: set(variables)} for the messages and terms of one .ftl file."""
    entries = {}
    current = None
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.startswith("#"):
            current = None
            continue
        m = ID_RE.match(line)
        if m:
            current = m.group(1)
            if current in entries:
                errors.append(f"{rel(path)}:{number}: duplicate message `{current}`")
            entries[current] = set(VAR_RE.findall(m.group(2)))
        elif current is not None and line[:1] in (" ", "\t"):
            entries[current] |= set(VAR_RE.findall(line))
        elif not line.strip():
            continue
        else:
            current = None
    return entries


def fmt(names):
    return "{ " + ", ".join("$" + n for n in sorted(names)) + " }" if names else "no variables"


def rel(path):
    return path.relative_to(ROOT).as_posix()


def main():
    errors = []
    en_path = BASE / "en" / "main.ftl"
    if not en_path.is_file():
        print(f"i18n check failed: {rel(en_path)} is missing")
        return 1
    en = parse(en_path, errors)

    files = sorted(BASE.glob("*/main.ftl"))
    counts = {"en": len(en)}
    for path in files:
        lang = path.parent.name
        if lang == "en":
            continue
        tr = parse(path, errors)
        counts[lang] = len(tr)
        for key in en:
            if key not in tr:
                errors.append(f"{rel(path)}: missing message `{key}`")
            elif en[key] != tr[key]:
                errors.append(
                    f"{rel(path)}: `{key}` uses {fmt(tr[key])}, but {rel(en_path)} uses {fmt(en[key])}"
                )
        for key in tr:
            if key not in en:
                errors.append(f"{rel(path)}: `{key}` has no English source in {rel(en_path)}")

    if errors:
        print(f"i18n check failed ({len(errors)} problem(s)):")
        for e in errors:
            print(f"  - {e}")
        return 1
    per_lang = ", ".join(f"{lang} {counts[lang]}" for lang in sorted(counts))
    print(f"i18n check passed ({len(files)} file(s), {len(en)} message(s) each: {per_lang})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
