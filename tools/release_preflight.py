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
RELEASES_URL = "https://github.com/hector-geek/HecLoop/releases"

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
    return f"Included in [HecLoop {stable}]({RELEASES_URL}/tag/v{stable})."


def release_link(version):
    return f"[{version}]({RELEASES_URL}/tag/v{version})"


def version_key(version):
    return tuple(map(int, version.split(".")))


def check_changelog(text, current, note_versions):
    # Use local notes so a release can pass preflight before its tag exists.
    if any(not SEMVER.fullmatch(v) for v in note_versions) or "3.0.0" in note_versions:
        raise ValueError("invalid release note version")
    if INTERMEDIATE_BUILDS.keys() - note_versions != {"3.2.2"}:
        raise ValueError("only intermediate build 3.2.2 has no separate notes")
    stable = sorted(note_versions - INTERMEDIATE_BUILDS.keys(), key=version_key, reverse=True)
    if not stable or stable[0] != current:
        raise ValueError("the latest stable version must match Cargo.toml")

    tags = re.findall(r"</?(?:details|summary)\b[^>]*>", text, re.I)
    if tags != ["<details>", "<summary>", "</summary>", "</details>"]:
        raise ValueError("use one collapsed Development history block")
    main, _, history = text.rstrip("\n").partition(
        "\n\n<details>\n<summary>Development history</summary>\n\n")
    blocks = main.split("\n\n")
    if blocks[:2] != ["# Changelog", f"[All releases]({RELEASES_URL})"]:
        raise ValueError("start the changelog with its title and All releases link")
    if blocks[2::2] != ["## " + release_link(v) for v in stable]:
        raise ValueError("link each stable version once in descending version order")

    sections = history.split("\n\n")
    baseline = "Historical baseline. This repository has no separate tag or release for this version."
    if (len(sections) != 6 or sections[0] != "### Intermediate builds"
            or sections[2:4] != ["### 3.0.0", baseline] or sections[-1] != "</details>"):
        raise ValueError("end the changelog with intermediate builds and the historical baseline")
    summaries = blocks[3::2]
    if len(summaries) != len(stable) or any(
            not re.fullmatch(r"- \S.*(?:\n- \S.*)*", body) for body in [*summaries, sections[4]]):
        raise ValueError("give each version a nonempty list of changes")

    builds = sorted(INTERMEDIATE_BUILDS, key=version_key, reverse=True)
    entries = re.split(r"\n(?=- )", sections[1])
    if len(entries) != len(builds):
        raise ValueError("list each intermediate build once")
    for version, entry in zip(builds, entries):
        target = INTERMEDIATE_BUILDS[version]
        label = version if version == "3.2.2" else f"[{version}](docs/releases/{version}.md)"
        line, _, description = entry.partition("\n")
        # Preserve links to the former intermediate build headings.
        anchor = version.replace(".", "") + "--intermediate-build"
        line = line.removesuffix(f'<a name="{anchor}"></a>')
        if target not in stable or line != f"- {label} — Included in {release_link(target)}.":
            raise ValueError(f"check the changelog entry for {version} and its link to {target}")
        if version == "3.2.2":
            if not description or any(not re.match(r"  [^\s#<\-]", part) for part in description.splitlines()):
                raise ValueError("describe build 3.2.2 in the changelog")
        elif description:
            raise ValueError(f"keep details for {version} in its build notes")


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
