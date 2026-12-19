"""Reject commit and annotated-tag metadata that exposes personal email."""
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
ALLOWED_EXACT = {"370945328+hector-geek@users." + "noreply.github.com"}


def fail(message: str) -> None:
    print(f"author preflight: {message}", file=sys.stderr)
    raise SystemExit(1)


def allowed(email: str) -> bool:
    normalized = email.strip().strip("<>").lower()
    return normalized in ALLOWED_EXACT


def allowed_name(name: str) -> bool:
    return name.strip() in {"TenKeyClicker Project", "hector-geek"}


def main() -> None:
    commits = subprocess.run(
        ["git", "log", "--all", "--format=%H%x09%an%x09%ae%x09%cn%x09%ce"],
        cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout.splitlines()
    if not commits:
        fail("repository has no commits to audit")
    for line in commits:
        commit, author_name, author_email, committer_name, committer_email = line.split("\t", 4)
        if not allowed_name(author_name) or not allowed_name(committer_name):
            fail(f"commit {commit[:12]} has non-neutral author or committer name")
        if not allowed(author_email) or not allowed(committer_email):
            fail(f"commit {commit[:12]} has non-GitHub-noreply author or committer metadata")

    tags = subprocess.run(
        ["git", "for-each-ref", "--format=%(refname:short)%09%(taggeremail)", "refs/tags"],
        cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout.splitlines()
    for line in tags:
        name, email = line.split("\t", 1)
        if email and not allowed(email):
            fail(f"annotated tag {name} has non-GitHub-noreply tagger metadata")
    print(f"Author privacy passed: {len(commits)} commits and {len(tags)} tags audited.")


if __name__ == "__main__":
    main()
