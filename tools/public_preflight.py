"""Reject unreviewed, private, or secret-bearing files before a public push."""
from pathlib import Path
import re
import os
from functools import lru_cache
import struct
import zlib
from html import unescape
from urllib.parse import unquote
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "tools/public-files.txt"
TEXT_SUFFIXES = {".cc", ".md", ".rs", ".toml", ".py", ".sh", ".ps1", ".yml", ".yaml", ".rc", ".manifest", ".txt"}
DENIED_NAMES = {
    "AGENTS.md", "CONTEXT.md", "START.html", "SHA256.txt", "CODEX-CLOUD.md",
    "AUDIT.md", "DECISIONS.md", "VERIFY.md", "WINDOWS-QA.md", "RUN-TEMPLATE.md",
    "handbook-files.txt", "handbook.html.in", "codex-setup.sh",
}
DENIED_TOP_LEVEL = {"requirements", "history", "releases", "private", "backup", "backups"}
DENIED_SUFFIXES = {".zip", ".7z", ".rar", ".log", ".tkc", ".reg", ".dmp", ".etl", ".csv", ".bundle", ".pem", ".pfx", ".p12", ".key", ".der", ".pk8", ".pkcs8", ".b64"}
SECRET_PATTERNS = [
    re.compile(r"\bgh[pousr]_[A-Za-z0-9]{30,}\b"),
    re.compile(r"\bgithub_pat_[A-Za-z0-9_]{40,}\b"),
    re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    re.compile(r"(?<![A-Za-z0-9+/])MC4CAQAwBQYDK2VwBCIEI[A-P][A-Za-z0-9+/]{42}"),
    re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH |ENCRYPTED )?PRIVATE KEY-----"),
]
EMAIL = re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")
PERSONAL_PATH = re.compile(r"(?i)(?:[/]workspace/[^\s\"']+|[/](?:home|Users|root)/[^\s\"']+|[A-Z]:[\\/]Users[\\/][^\\/\s\"']+)")
PROJECT_GITHUB_LINK = re.compile(r"(?i)https?://github\.com/([A-Za-z0-9_.-]+)(?:/([A-Za-z0-9_.-]+))?")
PNG_METADATA_CHUNKS = {b"tEXt", b"zTXt", b"iTXt", b"eXIf"}
OPTIONAL_FILE_PREFIXES = ("docs/screenshots/",)


def validate_png_metadata(data: bytes, rel: str) -> None:
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        fail(f"invalid PNG signature: {rel}")
    offset = 8
    while offset + 12 <= len(data):
        size = struct.unpack(">I", data[offset:offset + 4])[0]
        kind = data[offset + 4:offset + 8]
        end = offset + 12 + size
        if end > len(data):
            fail(f"truncated PNG chunk: {rel}")
        if zlib.crc32(data[offset+4:end-4]) != int.from_bytes(data[end-4:end], "big"):
            fail(f"PNG integrity failure: {rel}")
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
    if (ROOT / ".git").exists():
        result = subprocess.run(
            ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
            cwd=ROOT, check=True, capture_output=True,
        )
        return sorted(
            rel for rel in (path.decode("utf-8") for path in result.stdout.split(b"\0") if path)
            if (ROOT / rel).is_file()
        )
    skipped = {".git", "target", "dist", ".venv", "node_modules", "__pycache__"}
    return sorted(
        path.relative_to(ROOT).as_posix() for path in ROOT.rglob("*")
        if path.is_file() and not any(part in skipped for part in path.relative_to(ROOT).parts)
    )



PHONE = re.compile(
    r"(?<![\w.])(?:"
    r"(?:\+?1[ .-]?)?(?:\([2-9]\d{2}\)[ .-]?|[2-9]\d{2}[ .-]?)[2-9]\d{2}[ .-]?\d{4}"
    r"|(?:\+|00)[1-9]\d{0,2}(?:[ .()-]*\d){7,14})(?![\w])"
)


@lru_cache(maxsize=1)
def local_values():
    raw = os.getenv("HECLOOP_PRIVATE_LIST")
    if not raw:
        return ()
    path = Path(raw)
    if not path.is_absolute() or path.resolve().is_relative_to(ROOT):
        fail("private list must be outside the repository")
    try:
        return tuple(v.strip().casefold() for v in path.read_text("utf-8-sig").splitlines() if v.strip())
    except (OSError, UnicodeError):
        fail("cannot read private list")


def audit_text(text: str, rel: str) -> None:
    values = local_values()
    for number, line in enumerate(text.split("\n"), 1):
        location = f"{rel}:{number}"
        if "\0" in line:
            fail(f"binary content {location}")
        if any(pattern.search(line) for pattern in SECRET_PATTERNS):
            fail(f"possible credential {location}")
        if EMAIL.search(line) or PERSONAL_PATH.search(line):
            fail(f"email or personal path {location}")
        if PHONE.search(line) or re.search(r"(?<!\w)\+\d{1,3}[- (]\d{2,4}[ )-]+\d{3}[- ]\d{2}[- ]\d{2}\b", line):
            fail(f"possible phone {location}")
        if any(value in line.casefold() for value in values):
            fail(f"private value {location}")
        for owner, repository in PROJECT_GITHUB_LINK.findall(line):
            if (repository.lower() in {"tenkeyclicker", "hecloop"} or not repository) and owner.lower().rstrip('".') != "hector-geek":
                fail(f"unexpected project owner {location}")


def audit_blob(rel: str, data: bytes) -> None:
    path = Path(rel)
    if (path.is_absolute() or ".." in path.parts or "\\" in rel
            or any(part.lower() in {".codex", ".git", ".ssh", "backup", "backups",
                                    "history", "private", "requirements"} for part in path.parts)
            or path.parts[0].lower() in DENIED_TOP_LEVEL):
        fail("unsafe or private path")
    if (path.name.lower() in {value.lower() for value in DENIED_NAMES}
            or path.suffix.lower() in DENIED_SUFFIXES or path.name.startswith(".env")):
        fail("private, temporary or archive file")
    if rel.startswith("docs/") and (path.suffix.lower() in {".log", ".txt"} or path.name.startswith("PERFORMANCE")):
        fail("internal report or log in documentation")
    if rel == "assets/update-public.txt" and not re.fullmatch(rb"(?:unconfigured|[a-f0-9]{64})\n?", data):
        fail("unexpected public key format")
    if path.suffix == ".png":
        validate_png_metadata(data, rel)
    elif path.suffix == ".ico":
        if len(data) < 6 or data[:4] != b"\x00\x00\x01\x00":
            fail(f"invalid ICO header in {rel}")
        count = int.from_bytes(data[4:6], "little")
        last = 6 + 16 * count
        if not count or last > len(data):
            fail(f"missing icon directory in {rel}")
        for i in range(count):
            n, start = struct.unpack_from("<II", data, 14 + i * 16)
            if start != last or start + n > len(data):
                fail(f"invalid ICO frame in {rel}")
            frame = data[start:start+n]
            if frame.startswith(b"\x89PNG"):
                validate_png_metadata(frame, rel)
            else:
                w, h = (v or 256 for v in data[6+16*i:8+16*i])
                if len(frame) != 40 + w*h*4 + ((w+31)//32)*4*h or frame[:4] != b"(\0\0\0":
                    fail(f"unexpected bitmap icon in {rel}")
            last += n
        if last != len(data):
            fail(f"unaccounted ICO payload in {rel}")
    elif path.suffix.lower() in TEXT_SUFFIXES | {".lock"} or rel in {
            ".gitignore", ".gitattributes", ".githooks/pre-push", "LICENSE"}:
        audit_text(data.decode("utf-8"), rel)
    else:
        fail("unapproved file format")


def check_list(manifest: bytes, paths: list[str]) -> None:
    lines = [line.strip() for line in manifest.decode().splitlines() if line.strip()]
    if len(lines) != len(set(lines)):
        fail("duplicate public paths")
    missing = [p for p in set(lines) - set(paths) if not p.startswith(OPTIONAL_FILE_PREFIXES)]
    if missing or set(paths) - set(lines):
        fail("unreviewed or missing files, compare the tree with tools/public-files.txt locally")


# Apply the current language policy to the working tree only. Historical blobs
# still go through the same privacy and integrity checks as before.
CYRILLIC = re.compile(r"[\u0400-\u052f\u1c80-\u1c8f\u2de0-\u2dff\ua640-\ua69f\ufe2e\ufe2f\U0001e030-\U0001e08f]")
FLAG = re.compile(r"[\U0001f1e6-\U0001f1ff]{2}|\U0001f3f4[\U000e0020-\U000e007f]")
RETIRED = re.compile(r"(?i)\.ru\.md\b|-ru\.png\b")
LANGUAGE_SWITCH = re.compile(
    r"(?im)^\s*#{1,6}\s+(?:english|russian)\s*#*\s*$"
    r"|\[(?:english|russian|ru|en)\]\s*\("
    r"|\b(?:EN\s*[/|]\s*RU|RU\s*[/|]\s*EN)\b"
)


def check_public_language(rel: str, text: str) -> None:
    if CYRILLIC.search(rel) or RETIRED.search(rel) or FLAG.search(rel):
        fail("unexpected public file name")
    if rel.endswith(".rs"):
        # Application strings, keyboard mappings, and their tests are localized.
        text = "\n".join(line for line in text.splitlines()
                         if line.lstrip().startswith(("//", "/*", "* ")))
    if rel.lower().endswith(".md"):
        text = unquote(unescape(text))
        if RETIRED.search(text) or LANGUAGE_SWITCH.search(text):
            fail(f"obsolete language link or heading in {rel}")
    if CYRILLIC.search(text) or FLAG.search(text):
        fail(f"use US English without national flags in {rel}")


def validate() -> None:
    actual = published_paths()
    check_list(MANIFEST.read_bytes(), actual)
    for rel in actual:
        path = ROOT / rel
        if path.is_symlink() or not path.resolve().is_relative_to(ROOT):
            fail("symlink or unsafe path")
        data = path.read_bytes()
        audit_blob(rel, data)
        check_public_language(rel, "" if path.suffix in {".png", ".ico"} else data.decode("utf-8"))


def main() -> None:
    try:
        validate()
    except (OSError, subprocess.CalledProcessError, ValueError) as exc:
        print(f"public preflight: {exc}", file=sys.stderr)
        raise SystemExit(1) from exc
    print(f"Public file audit passed: {len(published_paths())} files.")


if __name__ == "__main__":
    main()
