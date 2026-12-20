"""Check stable version metadata and bilingual public release documents."""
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
    body = notes.read_text(encoding="utf-8")
    if "## English" not in body or "## Русский" not in body:
        fail("release notes must include English and Russian sections")
    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    if f"### {version}" not in changelog or "## English" not in changelog or "## Русский" not in changelog:
        fail("CHANGELOG.md must have bilingual entries for the current version")

    for section in ["English", "Русский"]:
        if f"### {version}" not in changelog.split("## " + section + "\n", 1)[1].split("\n## ", 1)[0]:
            fail("missing localized changelog")
    if os.environ.get("GITHUB_REF_TYPE") == "tag" and os.environ.get("GITHUB_REF_NAME") != f"v{version}":
        fail("release tag must exactly match the current stable version")
    print(f"Stable version and bilingual release documentation are synchronized: {version}")


if __name__ == "__main__":
    main()
