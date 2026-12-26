"""Check stable version metadata and US English release notes."""
import hashlib
import os
import re
import sys
import tomllib
from pathlib import Path

from public_preflight import check_public_language

ROOT = Path(__file__).resolve().parents[1]
SEMVER = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\Z")


# Version 3.2.2 appears only in the changelog.
INTERMEDIATE_BUILDS = {
    "3.2.2": "3.2.3",
    "3.2.4": "3.2.6",
    "3.2.5": "3.2.6",
    "3.3.0": "3.4.0",
    "3.3.1": "3.4.0",
}
INTERMEDIATE_NOTICE = "> **Intermediate build.** This version was not published as a standalone GitHub release."


def included_in(version):
    stable = INTERMEDIATE_BUILDS[version]
    return f"Included in [HecLoop {stable}](https://github.com/hector-geek/HecLoop/releases/tag/v{stable})."


def check_changelog(text, current, note_versions):
    versions = []
    stable = None
    sections = re.split(r"^##(?=[ \t])", text, flags=re.M)[1:]
    for section in sections:
        heading, _, body = section.partition("\n")
        version = heading.strip().split(" ", 1)[0]
        suffix = " — Intermediate Build" if version in INTERMEDIATE_BUILDS else ""
        if not SEMVER.fullmatch(version) or heading != " " + version + suffix:
            raise ValueError("invalid changelog version or intermediate build heading")
        if not re.search(r"^- \S", body, re.M):
            raise ValueError("empty changelog section")
        if version in note_versions and f"](docs/releases/{version}.md)" not in body:
            raise ValueError("link each version to its release notes")
        if version in INTERMEDIATE_BUILDS:
            if stable != INTERMEDIATE_BUILDS[version] or included_in(version) not in body.splitlines():
                raise ValueError("link the intermediate build to the next stable release")
        else:
            stable = version
        versions.append(version)
    ordered = sorted(set(versions), key=lambda v: tuple(map(int, v.split("."))), reverse=True)
    if (not versions or versions != ordered or versions[0] != current
            or not set(INTERMEDIATE_BUILDS).issubset(versions)
            or set(versions) != note_versions | {"3.0.0", "3.2.2"}):
        raise ValueError("CHANGELOG.md must cover the release notes in descending version order")


def fail(message: str) -> None:
    print(f"release preflight: {message}", file=sys.stderr)
    raise SystemExit(1)


CATEGORIES = [
    "✨ New Features",
    "⚡ Improvements",
    "🎨 Interface Improvements",
    "👤 Profile Management",
    "⌨️ Keyboard & Mouse",
    "🔍 Search & Navigation",
    "🚀 Performance & Stability",
    "🐛 Bug Fixes",
    "🔒 Security",
    "🔄 Compatibility",
    "📥 Downloads",
    "📝 Important Notes",
]


def render_notes(groups):
    sections = []
    for items, title in zip(groups, CATEGORIES, strict=True):
        if items:
            sections.append(f"### {title}\n\n" + "\n".join("- " + item for item in items))
    return "\n\n".join(sections) + "\n"


def typography(line):
    prose = re.sub(r"`[^`]*`|https?://\S+|<[^>]*>|\]\([^)]*\)", "", line)
    # Only inspect measurements. Leave versions, identifiers and code intact.
    for first, dash, last, space, unit in re.findall(
            r"(?<![\w.])(?:(\d+(?:[., ]\d+)*)(\s*[-–—]\s*))?"
            r"(\d+(?:[., ]\d+)*)( *)(ms|Hz|s|rows)\b", prose):
        if first and dash != "–":
            raise ValueError("use an en dash for a range")
        for number in (first, last) if first else (last,):
            if (space != " " or not re.fullmatch(r"\d{1,3}(?:,\d{3})*(?:\.\d+)?", number)
                    or (unit == "ms" and number.endswith(".000") and not number.startswith("0."))):
                raise ValueError("invalid measurement")
    if re.search(r"(?:± +\d|\d +%)", prose):
        raise ValueError("unexpected space in percentage")


def check_notes(notes, version, tag):
    if (not SEMVER.fullmatch(version) or notes.name != version + ".md" or tag != "v" + version):
        raise ValueError("release filename, version or tag mismatch")
    title, separator, body = notes.read_text(encoding="utf-8").partition("\n\n")
    brand = "TenKeyClicker" if version == "3.0.1" else "HecLoop"
    base, dash, label = title.partition(" — ")
    if not separator or base != f"# {brand} {version}":
        raise ValueError("invalid release name or version")
    if dash and (len(label) > 80 or not re.fullmatch(r"[A-Z][A-Za-z0-9'-]*(?: (?:&|[A-Za-z0-9'-]+))*", label)
                 or not label.split()[-1][0].isupper() or label == brand):
        raise ValueError("invalid descriptive title")
    check_public_language(notes.name, title + "\n" + body)
    if version in INTERMEDIATE_BUILDS:
        notice, blank, body = body.partition("\n\n")
        if notice != INTERMEDIATE_NOTICE or not blank:
            raise ValueError("missing or incorrect intermediate build notice")
        link, blank, body = body.partition("\n\n")
        if link != included_in(version) or not blank:
            raise ValueError("missing or incorrect stable release link")
    seen = set()
    groups = [[] for _ in CATEGORIES]
    section = -1
    for line in body.splitlines():
        if not line.strip():
            continue
        if line.startswith("### "):
            if line[4:] not in CATEGORIES:
                raise ValueError("unknown release category")
            i = CATEGORIES.index(line[4:])
            if i <= section or (section >= 0 and not groups[section]):
                raise ValueError("empty or misplaced category")
            section = i
        elif line.startswith("- ") and section >= 0:
            text = line[2:].strip()
            if not re.search("[a-zA-Z]{2,}", text) or title[2:].casefold() in text.casefold():
                raise ValueError("expected an English change without a repeated title")
            typography(text)
            if "  " in re.sub(r"`[^`]*`", "code", text):
                raise ValueError("extra space in release text")
            key = " ".join(text.casefold().split())
            if (key in seen or not text.endswith(".") or text.startswith(("- ", "#", "* "))
                    or re.search(r"[\U0001F000-\U0001FAFF\u2600-\u27BF\ufe0f]", text)
                    or text.count("`") % 2 or text.count("**") % 2
                    or text.count("[") != text.count("]") or text.count("(") != text.count(")")
                    or re.search(r"\]\((?!https://)[^)]*\)", text)):
                raise ValueError("duplicate, malformed or unpunctuated bullet")
            seen.add(key)
            groups[section].append(text)
        else:
            raise ValueError("expected release heading or list item")
    if section < 0 or not groups[section] or render_notes(groups) != body:
        raise ValueError("incorrect Markdown or empty category")
    return title[2:], body


def verify_published(release, notes):
    if notes.stem in INTERMEDIATE_BUILDS:
        raise ValueError("unexpected standalone release for an intermediate build")
    expected = check_notes(notes, notes.stem, release["tag_name"])
    actual = release["name"], release["body"].replace("\r\n", "\n").rstrip("\n") + "\n"
    if expected != actual or release["html_url"] != "https://github.com/hector-geek/HecLoop/releases/tag/v" + notes.stem:
        raise ValueError("release title, body or URL mismatch")


def main() -> None:
    sys.path.insert(0, str(ROOT / "tools"))
    import author_preflight
    import handbook
    if (ROOT / ".git").exists():
        author_preflight.main()
    elif os.environ.get("CI"):
        fail("full Git history is mandatory in CI")
    else:
        print("No Git metadata in source export. Publication is disabled.")
    handbook.check()

    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    version = cargo["package"]["version"]
    if not SEMVER.fullmatch(version):
        fail("Cargo.toml must use stable MAJOR.MINOR.PATCH SemVer")
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    app_lock = next((p for p in lock["package"] if p["name"] == cargo["package"]["name"]), None)
    if app_lock is None or app_lock["version"] != version:
        fail("Cargo.lock version does not match Cargo.toml")

    resource = (ROOT / "app.rc").read_text(encoding="utf-8")
    manifest = (ROOT / "app.manifest").read_text(encoding="utf-8")
    if cargo["package"]["authors"] != ["Hector Geek"] or cargo["package"]["repository"] != "https://github.com/hector-geek/HecLoop":
        fail("unexpected developer or repository")
    if any(int(n) > 65535 for n in version.split(".")):
        fail("version exceeds Windows resource limits")
    for value in ('"FileVersion", "@VERSION@"', '"ProductVersion", "@VERSION@"',
                  'FILEVERSION @NUMERIC@', 'PRODUCTVERSION @NUMERIC@', '"CompanyName", "@AUTHOR@"'):
        if value not in resource:
            fail("resource template is not synchronized with Cargo")
    if 'version="@VERSION@"' not in manifest or 'name="@NAME@"' not in manifest:
        fail("manifest must use the build templates")

    notes = ROOT / "docs" / "releases" / f"{version}.md"
    tag = os.environ.get("GITHUB_REF_NAME") if os.environ.get("GITHUB_REF_TYPE") == "tag" else "v" + version
    check_notes(notes, version, tag)
    import update_sign
    key = update_sign.key_bytes()
    if hashlib.sha256(key).hexdigest() != "f6fee5e1367a9936e9ebc8ada973f7049eff5d8c0314830f8084d7f7f919b0a6":
        fail("unapproved Stable public key fingerprint")
    public_key = key.hex()
    workflow = (ROOT / ".github/workflows/windows.yml").read_text(encoding="utf-8")
    if workflow.count(f'  TRUSTED_ED25519_PUBLIC: "{public_key}"') != 1:
        fail("signing policy and embedded public key differ")
    if os.getenv("GITHUB_EVENT_NAME") == "workflow_dispatch":
        if os.environ.get("RELEASE_VERSION") != version:
            fail("approved version differs from Cargo.toml")
    print(f"Stable version and English release documentation are synchronized: {version}")


if __name__ == "__main__":
    main()
