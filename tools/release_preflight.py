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
    ("✨ New Features", "✨ Новые возможности"),
    ("⚡ Improvements", "⚡ Улучшения"),
    ("🐛 Bug Fixes", "🐛 Исправления ошибок"),
    ("🔒 Security", "🔒 Безопасность"),
    ("📝 Important Notes", "📝 Важная информация"),
]


SECTIONS = [
    ("What's New", "Что нового"),
    ("Interface", "Интерфейс"),
    ("Performance", "Производительность"),
    ("Reliability", "Стабильность"),
    ("Updates", "Обновления"),
    ("Bug Fixes", "Исправления"),
    ("Compatibility", "Совместимость"),
    ("Known Limitations", "Известные ограничения"),
]


ASSIGNMENT_SECTIONS = [
    ("What's New", "Что нового"),
    ("Key Assignments", "Назначение клавиш"),
    ("Mouse Wheel Activation", "Активация колесом мыши"),
    ("Profile Compatibility", "Совместимость профилей"),
    ("Reliability Improvements", "Улучшения стабильности"),
]


SEARCH_SECTIONS = [
    ("What's New", "Что нового"),
    ("Smart Search", "Умный поиск"),
    ("Keyboard & Mouse Categories", "Категории клавиатуры и мыши"),
    ("Window and Process Selection", "Выбор окон и процессов"),
    ("Smart Profile Icons", "Игровые иконки профилей"),
    ("Interface Refinements", "Улучшения интерфейса"),
    ("Compatibility", "Совместимость"),
]


DYNAMIC_SECTIONS = [
    ("New features", "Новые возможности"),
    ("Interface improvements", "Улучшения интерфейса"),
    ("Profile management", "Управление профилями"),
    ("Compatibility", "Совместимость"),
    ("Performance and stability", "Производительность и стабильность"),
    ("Bug fixes", "Исправления ошибок"),
]


LOW_LOAD_SECTIONS = [
    ("Low Load Mode", "Режим низкой нагрузки"),
    ("Profiles and intervals", "Профили и интервалы"),
    ("Automation engine", "Ядро автоматизации"),
    ("Interface and Help", "Интерфейс и справка"),
    ("Compatibility", "Совместимость"),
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
    return "\n\n".join(blocks) + "\n"


def check_notes(notes, version, tag):
    if (not SEMVER.fullmatch(version) or notes.name != version + ".md" or tag != "v" + version):
        raise ValueError("release filename, version or tag mismatch")
    if tuple(map(int, version.split("."))) < (3, 1, 0):
        body = notes.read_text(encoding="utf-8")
        if "## English" not in body or "## Русский" not in body:
            raise ValueError("release notes must include English and Russian sections")
        return
    body = notes.read_text(encoding="utf-8")
    if tuple(map(int, version.split("."))) < (3, 2, 2):
        body = body.replace("### 🐛 Исправления\n", "### 🐛 Исправления ошибок\n")
    categories = SECTIONS if tuple(map(int, version.split("."))) >= (3, 2, 4) else CATEGORIES
    if version == "3.2.5":
        categories = ASSIGNMENT_SECTIONS
    elif version == "3.2.6":
        categories = SEARCH_SECTIONS
    elif version == "3.3.0":
        categories = LOW_LOAD_SECTIONS
    elif version == "3.4.0":
        categories = DYNAMIC_SECTIONS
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
            groups[section][lang].append(text)
        else:
            raise ValueError("expected release heading or list item")
    if lang != 1 or section < 0 or not groups[section][lang]:
        raise ValueError("missing language or empty section")
    if version in ("3.2.5", "3.2.6", "3.3.0") and any(not en or not ru for en, ru in groups):
        raise ValueError("missing required release section")
    if render_notes(groups, categories).strip() != body.strip():
        raise ValueError("missing translation, empty section or incorrect Markdown spacing")


def main() -> None:
    sys.path.insert(0, str(ROOT / "tools"))
    import author_preflight
    import public_preflight
    if (ROOT / ".git").exists():
        author_preflight.main()
    elif os.environ.get("CI"):
        fail("full Git history is mandatory in CI")
    else:
        print("No Git metadata in source export. Publication is disabled.")
    public_preflight.validate()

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

    for section in ["English", "Русский"]:
        if f"### {version}" not in changelog.split("## " + section + "\n", 1)[1].split("\n## ", 1)[0]:
            fail("missing localized changelog")
    print(f"Stable version and bilingual release documentation are synchronized: {version}")


if __name__ == "__main__":
    main()
