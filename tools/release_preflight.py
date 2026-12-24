"""Check stable version metadata and bilingual public release documents."""
import hashlib
import os
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SEMVER = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\Z")


def fail(message: str) -> None:
    print(f"release preflight: {message}", file=sys.stderr)
    raise SystemExit(1)


CATEGORIES = [
    ('✨ New Features', '✨ Новые возможности'),
    ('⚡ Improvements', '⚡ Улучшения'),
    ('🎨 Interface Improvements', '🎨 Улучшения интерфейса'),
    ('👤 Profile Management', '👤 Управление профилями'),
    ('⌨️ Keyboard & Mouse', '⌨️ Клавиатура и мышь'),
    ('🔍 Search & Navigation', '🔍 Поиск и навигация'),
    ('🚀 Performance & Stability', '🚀 Производительность и стабильность'),
    ('🐛 Bug Fixes', '🐛 Исправления ошибок'),
    ('🔒 Security', '🔒 Безопасность'),
    ('🔄 Compatibility', '🔄 Совместимость'),
    ('📥 Downloads', '📥 Загрузки'),
    ('📝 Important Notes', '📝 Важная информация'),
]


def render_notes(groups, categories=CATEGORIES):
    """Omit a category only if both languages are empty."""
    blocks = []
    for lang, title in enumerate(("English", "Русский")):
        lines = ["## " + title]
        for pair, headings in zip(groups, categories, strict=True):
            if len(pair) != 2 or len(pair[0]) != len(pair[1]):
                raise ValueError("missing translation")
            if pair[lang]:
                lines.extend(["", "### " + headings[lang], ""])
                lines.extend("- " + item for item in pair[lang])
        blocks.append("\n".join(lines))
    return "\n\n---\n\n".join(blocks) + "\n"


def typography(line, russian):
    prose = re.sub(r"`[^`]*`|https?://\S+|<[^>]*>|\]\([^)]*\)", "", line)
    # Restrict number checks to measurements. Do not reinterpret versions or identifiers.
    for number, space, unit in re.findall(r"(?<![\w.])(\d+(?:[., ]\d+)*)( *)(ms|мс|Hz|Гц|s|с)\b", prose):
        grouping, decimal = (" ", ",") if russian else (",", ".")
        integer, _, fraction = number.partition(decimal)
        if (not space or (fraction and (not fraction.isdigit() or (unit in ("ms", "мс") and integer != "0" and fraction == "000"))) or not re.fullmatch(
                rf"\d{{1,3}}(?:{grouping}\d{{3}})*", integer)):
            raise ValueError("invalid measurement")
    if re.search(r"\d\s*-\s*\d[\d ,]*\s*(?:ms|мс|rows|строк)\b", prose):
        raise ValueError("use an en dash for a range")


def check_notes(notes, version, tag):
    if (not SEMVER.fullmatch(version) or notes.name != version + ".md" or tag != "v" + version):
        raise ValueError("release filename, version or tag mismatch")
    title, separator, body = notes.read_text(encoding="utf-8").partition("\n\n")
    brand = "TenKeyClicker" if version == "3.0.1" else "HecLoop"
    prefix = f"# {brand} {version} — "
    label = title.removeprefix(prefix)
    if (not separator or not title.startswith(prefix) or len(label) > 80
            or not re.fullmatch(r"[A-Z][a-zA-Z0-9-]*(?: (?:&|and|for|of|in|to|[A-Z][a-zA-Z0-9-]*))*", label)
            or not label.split()[-1][0].isupper() or brand in label.split()
            or re.search(r"\bv?\d+\.\d+\.\d+\b", label)):
        raise ValueError("invalid descriptive title")
    categories = CATEGORIES
    seen = set()
    if body.count("\n\n---\n\n") != 1:
        raise ValueError("expected one language separator")
    original = body
    body = body.replace("\n\n---\n\n", "\n\n")
    groups = [([], []) for _ in categories]
    lang = section = -1
    for line in body.splitlines():
        if not line.strip():
            continue
        if line in ("## English", "## Русский"):
            if line != { -1: "## English", 0: "## Русский" }.get(lang):
                raise ValueError("unexpected language order")
            lang += 1
            section = -1
        elif line.startswith("### ") and lang >= 0:
            i = [h[lang] for h in categories].index(line[4:])
            if i <= section or (section >= 0 and not groups[section][lang]):
                raise ValueError("empty or misplaced category")
            section = i
        elif line.startswith("- ") and section >= 0:
            text = line[2:].strip()
            if (not re.search(("[a-zA-Z]{2,}", "[А-Яа-яёЁ]{2,}")[lang], text)
                    or (not lang and re.search("[А-Яа-яёЁ]", text))):
                raise ValueError("missing localized list item")
            typography(text, bool(lang))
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
            groups[section][lang].append(text)
        else:
            raise ValueError("expected release heading or list item")
    if lang != 1 or section < 0 or not groups[section][lang]:
        raise ValueError("missing language or empty section")
    if render_notes(groups) != original:
        raise ValueError("incorrect Markdown, empty section or missing translation")
    return title[2:], original


def verify_published(release, notes):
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

    english = (ROOT / "README.md").read_text(encoding="utf-8")
    russian = (ROOT / "README.ru.md").read_text(encoding="utf-8")
    if f"HecLoop {version}" not in english or f"HecLoop {version}" not in russian:
        fail("README version headings do not match Cargo.toml")
    for name, document, required in (
        ("README.md", english, ("## Features", "## Download and run", "## Build and test on Windows")),
        ("README.ru.md", russian, ("## Возможности", "## Загрузка и запуск", "## Сборка и тестирование в Windows")),
    ):
        if any(section not in document for section in required):
            fail(f"{name} is missing a required public section")

    notes = ROOT / "docs" / "releases" / f"{version}.md"
    if not notes.is_file():
        fail(f"missing bilingual release notes: {notes.relative_to(ROOT)}")
    tag = os.environ.get("GITHUB_REF_NAME") if os.environ.get("GITHUB_REF_TYPE") == "tag" else "v" + version
    check_notes(notes, version, tag)
    for other in notes.parent.glob("*.md"):
        if other != notes:
            check_notes(other, other.stem, "v" + other.stem)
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
    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    if f"### {version}" not in changelog or "## English" not in changelog or "## Русский" not in changelog:
        fail("CHANGELOG.md must have bilingual entries for the current version")

    for document in (english, russian):
        if f"docs/releases/{version}.md" not in document:
            fail("README must link to the current notes")
    for section in ["English", "Русский"]:
        if f"### {version}" not in changelog.split("## " + section + "\n", 1)[1].split("\n## ", 1)[0]:
            fail("missing localized changelog")
    print(f"Stable version and bilingual release documentation are synchronized: {version}")


if __name__ == "__main__":
    main()
