"""Audit raw Git objects and every outgoing tree without printing personal data."""
from functools import lru_cache
import re
import subprocess
import sys

import public_preflight as public

EMAIL = "370945328+hector-geek@users." + "noreply.github.com"
NAME = "Hector Geek"
BASE = "aa7b6fc765af730d3d8b2f2901d6e40fec97654a"
OLD_TAG = "04b263747bbfa5af78b5266223f8a8539802de47"


def git(*args):
    return subprocess.run(["git", "--no-replace-objects", *args], cwd=public.ROOT,
                          check=True, capture_output=True).stdout


def fail(msg):
    sys.exit(f"Git privacy check failed: {msg}")


def identity(line, historical):
    names = {NAME}
    if historical:
        names.update({"TenKeyClicker Project", "hector-geek"})
    if not any(re.fullmatch(re.escape(f"{name} <{EMAIL}>") + r" [0-9]+ [+-][0-9]{4}", line)
               for name in names):
        fail("unapproved name or email")


def metadata(kind, oid, historical):
    data = git("cat-file", kind, oid).decode("utf-8")
    headers, message = data.split("\n\n", 1)
    # The reviewed MIT correction was signed by the GitHub web editor.
    # Its full object ID fixes the author, committer, signature and tree.
    if kind == "commit" and oid == "1f69d1d843121ec6f2c8460408dcd4a4543c0d29":
        public.audit_text(message, "MIT license correction")
        return
    required = {"tagger"} if kind == "tag" else {"author", "committer"}
    for line in headers.splitlines():
        key, value = line.split(" ", 1)
        if key in required:
            identity(value, historical)
            required.remove(key)
        elif key in ("tree", "parent", "object") and re.fullmatch("[a-f0-9]{40}", value):
            continue
        elif kind == "tag" and (line == "type commit" or re.fullmatch(r"tag v\d+\.\d+\.\d+", line)):
            continue
        else:
            fail(f"signature or unreviewed header at {oid[:12]}")
    if required or re.search(r"(?im)^\s*(?:co-authored-by:|signed-off-by:|-----BEGIN )", message):
        fail(f"missing identity, extra attribution or signature at {oid[:12]}")
    public.audit_text(message, f"{kind} {oid[:12]}")
    if kind == "commit" and not historical and public.CYRILLIC.search(message):
        fail(f"use English for commit messages at {oid[:12]}")


@lru_cache(maxsize=512)
def blob(oid):
    return git("cat-file", "blob", oid)


def tree(commit, reviewed):
    files = {}
    for entry in git("ls-tree", "-rz", commit).split(b"\0"):
        if not entry:
            continue
        header, path = entry.split(b"\t", 1)
        mode, kind, oid = header.decode().split()
        if kind != "blob" or mode not in ("100644", "100755"):
            fail("submodule or symlink in outgoing commit")
        files[path.decode()] = oid
    manifest = "tools/public-files.txt"
    if manifest not in files:
        fail("missing manifest in outgoing tree")
    public.check_list(blob(files[manifest]), list(files))
    for path, oid in files.items():
        if (path, oid) not in reviewed:
            public.audit_blob(path, blob(oid))
            reviewed.add((path, oid))


def main():
    if git("rev-parse", "--is-shallow-repository").strip() != b"false":
        fail("full history required")
    commits = git("rev-list", "HEAD", "--tags", "--remotes", "--branches").decode().splitlines()
    historical = set(git("rev-list", BASE).decode().splitlines())
    outgoing = set(git("rev-list", "HEAD", "--tags", "--not", BASE).decode().splitlines())
    reviewed = set()
    for commit in commits:
        # Other local worktrees may have old branches that will never be sent.
        metadata("commit", commit, commit in historical or commit not in outgoing)
        if commit in outgoing:
            tree(commit, reviewed)
    tags = git("for-each-ref", "--format=%(objecttype) %(objectname) %(refname)", "refs/tags").decode().splitlines()
    for line in tags:
        kind, oid, ref = line.split(" ", 2)
        if not re.fullmatch(r"refs/tags/v(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}", ref):
            fail("unexpected tag")
        if kind == "tag":
            metadata(kind, oid, oid == OLD_TAG)
        elif kind != "commit":
            fail("unexpected tag target")
    print(f"Git privacy passed for {len(commits)} commits, {len(tags)} tags and {len(outgoing)} new trees.")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError):
        fail("incomplete audit or unapproved data")
