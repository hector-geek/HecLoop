"""Reject unreviewed, private, or secret-bearing files before a public push."""
from pathlib import Path
import re
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "tools/public-files.txt"
TEXT_SUFFIXES = {".md", ".rs", ".toml", ".py", ".sh", ".ps1", ".yml", ".yaml", ".rc", ".manifest", ".txt"}
DENIED_NAMES = {
    "AGENTS.md", "CONTEXT.md", "START.html", "SHA256.txt", "CODEX-CLOUD.md",
    "AUDIT.md", "DECISIONS.md", "VERIFY.md", "WINDOWS-QA.md", "RUN-TEMPLATE.md",
    "handbook-files.txt", "handbook.html.in", "codex-setup.sh",
}
DENIED_TOP_LEVEL = {"requirements", "history", "releases", "private", "backup", "backups"}
DENIED_SUFFIXES = {".zip", ".7z", ".rar", ".log", ".tkc", ".reg", ".dmp", ".etl", ".csv", ".bundle", ".pem", ".pfx", ".p12", ".key"}
SECRET_PATTERNS = [
    re.compile(r"\bgh[pousr]_[A-Za-z0-9]{30,}\b"),
    re.compile(r"\bgithub_pat_[A-Za-z0-9_]{40,}\b"),
    re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"),
]
EMAIL = re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")
PERSONAL_PATH = re.compile(r"(?i)(?:/workspace/[^\s\"']+|/home/[^\s\"']+|[A-Z]:[\\/]Users[\\/][^\\/\s\"']+)")
PROJECT_GITHUB_LINK = re.compile(r"(?i)https?://github\.com/([^/\s)\]#?]+)(?:/([^/\s)\]#?]+))?")
PNG_METADATA_CHUNKS = {b"tEXt", b"zTXt", b"iTXt", b"eXIf"}
OPTIONAL_FILE_PREFIXES = ("docs/screenshots/",)


def validate_png_metadata(path: Path, rel: str) -> None:
    data = path.read_bytes()
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        fail(f"invalid PNG signature: {rel}")
    offset = 8
    while offset + 12 <= len(data):
        size = struct.unpack(">I", data[offset:offset + 4])[0]
        kind = data[offset + 4:offset + 8]
        end = offset + 12 + size
        if end > len(data):
            fail(f"truncated PNG chunk: {rel}")
        if kind in PNG_METADATA_CHUNKS:
            fail(f"metadata chunk is not allowed in public screenshot: {rel}")
        offset = end
        if kind == b"IEND":
            if offset != len(data):
                fail(f"unexpected data after PNG end: {rel}")
            return
    fail(f"PNG has no valid end chunk: {rel}")


def fail(message: str) -> None:
    raise ValueError(message)


def published_paths() -> list[str]:
    result = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
        cwd=ROOT, check=False, capture_output=True,
    )
    if result.returncode == 0:
        return sorted(
            rel for rel in (path.decode("utf-8") for path in result.stdout.split(b"\0") if path)
            if (ROOT / rel).is_file()
        )
    skipped = {".git", "target", "dist", ".venv", "node_modules", "__pycache__"}
    return sorted(
        path.relative_to(ROOT).as_posix() for path in ROOT.rglob("*")
        if path.is_file() and not any(part in skipped for part in path.relative_to(ROOT).parts)
    )


def validate() -> None:
    if not MANIFEST.is_file():
        fail("tools/public-files.txt is missing")
    expected = [line.strip() for line in MANIFEST.read_text(encoding="utf-8").splitlines() if line.strip()]
    if len(expected) != len(set(expected)):
        fail("tools/public-files.txt contains duplicate paths")
    actual = published_paths()
    if actual != sorted(expected):
        missing = sorted(
            path for path in set(expected) - set(actual)
            if not any(path.startswith(prefix) for prefix in OPTIONAL_FILE_PREFIXES)
        )
        extra = sorted(set(actual) - set(expected))
        if missing or extra:
            fail(f"public file list mismatch; missing={missing}; unreviewed={extra}")

    for rel in actual:
        path = Path(rel)
        if path.is_absolute() or ".." in path.parts or path.parts[0] in DENIED_TOP_LEVEL:
            fail(f"private or unsafe path: {rel}")
        if path.name in DENIED_NAMES or path.suffix.lower() in DENIED_SUFFIXES:
            fail(f"private, temporary, or binary archive in source tree: {rel}")
        if path.name == ".env" or (path.name.startswith(".env.") and path.name not in {".env.example", ".env.sample"}):
            fail(f"environment secrets file in source tree: {rel}")
        if rel.startswith("docs/") and (path.suffix.lower() in {".log", ".txt"} or path.name.startswith("PERFORMANCE")):
            fail(f"internal report or raw log in public documentation: {rel}")
        if path.suffix.lower() in TEXT_SUFFIXES or path.name in {".gitignore", ".gitattributes", "LICENSE"}:
            try:
                text = (ROOT / path).read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            for pattern in SECRET_PATTERNS:
                if pattern.search(text):
                    fail(f"possible secret in {rel}: {pattern.pattern}")
            if EMAIL.search(text):
                fail(f"email address in public file: {rel}")
            if rel != "tools/public_preflight.py" and PERSONAL_PATH.search(text):
                fail(f"personal or machine-specific path in public file: {rel}")
            for owner, repository in PROJECT_GITHUB_LINK.findall(text):
                if (repository.lower() == "tenkeyclicker" or not repository) and owner.lower() != "hector-geek":
                    fail(f"stale project owner link in public file: {rel}")
        if path.suffix.lower() == ".png":
            validate_png_metadata(ROOT / path, rel)


def main() -> None:
    try:
        validate()
    except (OSError, subprocess.CalledProcessError, ValueError) as exc:
        print(f"public preflight: {exc}", file=sys.stderr)
        raise SystemExit(1) from exc
    print(f"Public file audit passed: {len(published_paths())} files.")


if __name__ == "__main__":
    main()
