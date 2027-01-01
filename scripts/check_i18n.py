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
    valued = set()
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
            # Union, not replace: a duplicate must not hide the first copy's
            # variables from the comparison below.
            entries.setdefault(current, set()).update(VAR_RE.findall(m.group(2)))
            if m.group(2).strip():
                valued.add(current)
        elif current is not None and line[:1] in (" ", "\t"):
            entries[current] |= set(VAR_RE.findall(line))
            # An attribute (`.label = …`) is not the message's value: the app
            # reads values only, so an attribute-only message shows as missing.
            if line.strip() and not line.strip().startswith("."):
                valued.add(current)
        elif not line.strip():
            continue
        else:
            current = None
    for key in entries:
        if key not in valued:
            errors.append(f"{rel(path)}: message `{key}` has no value")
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

    # Nothing beside the one bundle per language: a second .ftl, or a language
    # folder without main.ftl, would be silently ignored by the app and by
    # the glob below. The folders must also match SUPPORTED in the crate,
    # or a finished translation is never compiled in.
    for entry in sorted(BASE.iterdir()) if BASE.is_dir() else []:
        if not entry.is_dir():
            errors.append(f"{rel(entry)}: not a language folder")
            continue
        for extra in sorted(entry.iterdir()):
            if extra.name != "main.ftl":
                errors.append(f"{rel(extra)}: only main.ftl is read")
        if not (entry / "main.ftl").is_file():
            errors.append(f"{rel(entry)}: main.ftl is missing")
    lib = (BASE.parent / "src" / "lib.rs").read_text(encoding="utf-8")
    m = re.search(r"pub const SUPPORTED: &\[&str\] = &\[([^\]]*)\]", lib)
    if m:
        supported = set(re.findall(r'"([^"]+)"', m.group(1)))
        folders = {p.parent.name for p in BASE.glob("*/main.ftl")}
        for lang in sorted(folders - supported):
            errors.append(f"{lang}: translated but not in SUPPORTED (lib.rs)")
        for lang in sorted(supported - folders):
            errors.append(f"{lang}: in SUPPORTED (lib.rs) but has no main.ftl")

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
