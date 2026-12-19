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
    author_preflight.main()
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
    numeric = version.replace(".", ",") + ",0"
    for value in (f'"FileVersion", "{version}.0"', f'"ProductVersion", "{version}.0"', numeric):
        if value not in resource:
            fail("app.rc version does not match Cargo.toml")
    if f'version="{version}.0"' not in manifest:
        fail("app.manifest version does not match Cargo.toml")

    english = (ROOT / "README.md").read_text(encoding="utf-8")
    russian = (ROOT / "README.ru.md").read_text(encoding="utf-8")
    if f"TenKeyClicker {version}" not in english or f"TenKeyClicker {version}" not in russian:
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

    if os.environ.get("GITHUB_REF_TYPE") == "tag" and os.environ.get("GITHUB_REF_NAME") != f"v{version}":
        fail("release tag must exactly match the current stable version")
    print(f"Stable version and bilingual release documentation are synchronized: {version}")


if __name__ == "__main__":
    main()
