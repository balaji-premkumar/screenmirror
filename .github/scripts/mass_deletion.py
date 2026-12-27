#!/usr/bin/env python3
"""Tells whether a pull request wipes out the project.

    mass_deletion.py <base commit> <pull request commit>

Prints what was lost and exits 3 when it is half of the project, or half of one
of its top-level folders; exits 0 otherwise. It reads the two commits as data
and never checks out or runs anything from the pull request.
"""

import subprocess
import sys
from collections import Counter

LIMIT = 0.5
# Half of a folder this small is an ordinary change.
MIN_FOLDER_FILES = 5
# A file that kept less than this share of its lines counts as lost, so that
# emptying every file, or filling them with junk, is caught like deleting them.
KEPT = 0.1


def git(*args: str) -> bytes:
    return subprocess.run(["git", *args], check=True, capture_output=True).stdout


def fields(output: bytes) -> list[str]:
    return [f.decode("utf-8", "replace") for f in output.split(b"\0") if f]


def lost_files(base: str, head: str) -> set[str]:
    lost = set()
    # Renames are followed, so moving folders around is not deletion.
    entries = iter(fields(git("diff", "-z", "--name-status", "-M", "-l20000", base, head)))
    modified = set()
    for status in entries:
        path = next(entries)
        if status[0] in "RC":
            next(entries)
        elif status == "D":
            lost.add(path)
        elif status == "M":
            modified.add(path)

    # Ignoring whitespace: changing line endings or indentation loses nothing.
    for line in fields(git("diff", "-z", "--numstat", "--no-renames", "-w", base, head)):
        _, removed, path = line.split("\t", 2)
        if path not in modified or not removed.isdigit() or int(removed) == 0:
            continue
        lines = len(git("show", f"{base}:{path}").splitlines())
        if lines and int(removed) > lines * (1 - KEPT):
            lost.add(path)
    return lost


def folder(path: str) -> str:
    return path.split("/")[0] if "/" in path else "(top level)"


def main() -> int:
    target, head = sys.argv[1], sys.argv[2]
    # Compared from where the branch started, so files added to master since
    # are not counted as deleted by it.
    base = git("merge-base", target, head).decode().strip()
    files = fields(git("ls-tree", "-r", "-z", "--name-only", base))
    lost = lost_files(base, head)

    totals, gone = Counter(map(folder, files)), Counter(map(folder, lost))
    wiped = [
        f"`{name}`: {gone[name]} of {totals[name]} files"
        for name in sorted(gone)
        if totals[name] >= MIN_FOLDER_FILES and gone[name] >= totals[name] * LIMIT
    ]
    if len(lost) >= len(files) * LIMIT:
        wiped.insert(0, f"the whole project: {len(lost)} of {len(files)} files")

    print("\n".join(f"- {line}" for line in wiped) or f"{len(lost)} of {len(files)} files lost; fine.")
    return 3 if wiped else 0


if __name__ == "__main__":
    sys.exit(main())
