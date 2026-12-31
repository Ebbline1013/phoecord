#!/usr/bin/env python3
"""Check that every English message has a Russian counterpart with the same variables.

The one bundle is `crates/phoecord-i18n/i18n/<lang>/main.ftl`: the Russian file must contain
every message (and term) id of the English file, and each one must use exactly the same
set of `{ $variables }`. Ids that exist only in `ru` are reported as warnings.

Other translations (`pl`, `es`, `tr`, ...) may be partial: a missing message falls back to
English. Every message they do have must exist in English with the same set of
`{ $variables }`.

Arabic (`ar`) and Japanese (`ja`) have every message today, so a gap (a missing message, or
no file in that language) is reported as a warning, which CI shows as an annotation.
It does not fail the check: the app falls back to English.

Usage: python -I scripts/check_i18n.py
Exit code 1 and a list of problems when a check fails.
"""

import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "crates" / "phoecord-i18n" / "i18n"
ID_RE = re.compile(r"^(-?[A-Za-z][A-Za-z0-9_-]*)[ \t]*=(.*)$")
VAR_RE = re.compile(r"\$([A-Za-z][A-Za-z0-9_-]*)")


def parse(text):
    """Return {id: set(variables)} for the messages and terms of one .ftl file."""
    entries = {}
    current = None
    for line in text.splitlines():
        if line.startswith("#"):
            current = None
            continue
        m = ID_RE.match(line)
        if m:
            current = m.group(1)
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
    errors, warnings = [], []
    en_path = BASE / "en" / "main.ftl"
    if not en_path.is_file():
        print(f"i18n check failed: {rel(en_path)} is missing")
        return 1
    en = parse(en_path.read_text(encoding="utf-8"))

    ru_path = BASE / "ru" / "main.ftl"
    if not ru_path.is_file():
        errors.append(f"{rel(ru_path)}: file is missing (English source: {rel(en_path)})")
    else:
        ru = parse(ru_path.read_text(encoding="utf-8"))
        for key in en:
            if key not in ru:
                errors.append(f"{rel(ru_path)}: missing message `{key}`")
            elif en[key] != ru[key]:
                errors.append(
                    f"{rel(ru_path)}: `{key}` uses {fmt(ru[key])}, but {rel(en_path)} uses {fmt(en[key])}"
                )
        for key in ru:
            if key not in en:
                warnings.append(f"{rel(ru_path)}: `{key}` has no English source in {rel(en_path)}")

    # Translations other than `ru`: no unknown message, and the same variables as English
    # for every message they translate. Arabic and Japanese are complete today, so a gap
    # there is a warning as well.
    for path in sorted(BASE.glob("*/main.ftl")):
        lang = path.parent.name
        if lang in ("en", "ru"):
            continue
        tr = parse(path.read_text(encoding="utf-8"))
        for key, names in tr.items():
            if key not in en:
                warnings.append(f"{rel(path)}: `{key}` has no English source")
            elif names != en[key]:
                errors.append(f"{rel(path)}: `{key}` uses {fmt(names)}, but English uses {fmt(en[key])}")
    for lang, name in [("ar", "Arabic"), ("ja", "Japanese")]:
        path = BASE / lang / "main.ftl"
        tr = parse(path.read_text(encoding="utf-8")) if path.is_file() else {}
        missing = [key for key in en if key not in tr]
        if not missing:
            continue
        message = f"{rel(path)}: no {name} for {len(missing)} message(s): {', '.join(missing)}"
        warnings.append(message)
        if os.environ.get("GITHUB_ACTIONS"):
            print(f"::warning title=Missing {name}::{message}")

    for w in warnings:
        print(f"warning: {w}")
    if errors:
        print(f"i18n check failed ({len(errors)} problem(s)):")
        for e in errors:
            print(f"  - {e}")
        return 1
    print("i18n check passed (1 file(s))")
    return 0


if __name__ == "__main__":
    sys.exit(main())
