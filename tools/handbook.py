"""Build and verify the public bilingual documentation index."""
from pathlib import Path
from urllib.parse import urlsplit, unquote
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
NOTES = ROOT / f"docs/releases/{VERSION}.md"
DOCS = [
    ("Architecture", "Архитектура", "docs/ARCHITECTURE.md", "docs/ARCHITECTURE.ru.md"),
    ("Build and test", "Сборка и тестирование", "docs/BUILD.md", "docs/BUILD.ru.md"),
    ("Contributing", "Участие в разработке", "docs/CONTRIBUTING.md", "docs/CONTRIBUTING.ru.md"),
    ("Known limitations", "Известные ограничения", "docs/LIMITATIONS.md", "docs/LIMITATIONS.ru.md"),
    ("Stable releases", "Стабильные выпуски", "docs/RELEASES.md", "docs/RELEASES.ru.md"),
    ("Updates", "Обновления", "docs/UPDATES.md", "docs/UPDATES.ru.md"),
]
def fail(message: str) -> None:
    raise ValueError(message)


def index_text(russian: bool) -> str:
    title = "Указатель документации" if russian else "Documentation index"
    readmes = ("[README на русском](../README.ru.md) · [README in English](../README.md)"
               if russian else "[README in English](../README.md) · [README на русском](../README.ru.md)")
    lines = [f"# {title}", "", f"[English](INDEX.md) | [Русский](INDEX.ru.md)", "",
             readmes, "", "## Документация" if russian else "## Documentation", ""]
    for en, ru, english_path, russian_path in DOCS:
        name, path = (ru, russian_path) if russian else (en, english_path)
        other_name, other_path = (en, english_path) if russian else (ru, russian_path)
        lines.append(f"- [{name}]({Path(path).name}) · [{other_name}]({Path(other_path).name})")
    lines += ["", "## Приложение" if russian else "## Application", "",
              (f"- [История изменений](../CHANGELOG.md)\n- [Стабильные описания выпусков](releases/{VERSION}.md)\n- [Галерея скриншотов](../README.ru.md#скриншоты)"
               if russian else
               f"- [Changelog](../CHANGELOG.md)\n- [Stable release notes](releases/{VERSION}.md)\n- [Screenshot gallery](../README.md#screenshots)"), ""]
    return "\n".join(lines)


def build() -> None:
    (ROOT / "docs/INDEX.md").write_text(index_text(False), encoding="utf-8", newline="\n")
    (ROOT / "docs/INDEX.ru.md").write_text(index_text(True), encoding="utf-8", newline="\n")


def local_links(path: Path):
    text = path.read_text(encoding="utf-8")
    md = re.findall(r"\]\(([^)\n]+)\)", text)
    html = re.findall(r"(?:src|href)=\"([^\"]+)\"", text)
    local = 0
    for raw in md + html:
        link = raw.strip().split()[0].strip("<>")
        url = urlsplit(link)
        if url.scheme or url.netloc:
            continue
        local += 1
        dest = (path.parent / unquote(url.path)).resolve()
        if not url.path:
            dest = path
        if not dest.is_relative_to(ROOT):
            fail("link outside the repository")
        if not dest.is_file():
            fail(f"broken local link in {path.relative_to(ROOT)}")
        if url.fragment:
            headings = re.findall(r"^#{1,6} (.+)$", dest.read_text(encoding="utf8"), re.M)
            anchors = {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}
            if unquote(url.fragment).lower() not in anchors:
                fail(f"broken anchor in {path.relative_to(ROOT)}")

    return local


def documents():
    return [*ROOT.glob("README*.md"), *ROOT.glob("SECURITY*.md"),
            ROOT / "CHANGELOG.md", *(ROOT / "docs").rglob("*.md")]


def check() -> None:
    sys.path.insert(0, str(ROOT / "tools"))
    import public_preflight
    public_preflight.validate()

    count = sum(local_links(path) for path in documents())
    print(f"Checked {count} internal links.")
    from release_preflight import typography
    for path in documents():
        ru = path.name.endswith(".ru.md")
        fence = False
        for n, line in enumerate(path.read_text(encoding="utf8").splitlines(), 1):
            if line.startswith(("```", "~~~")):
                fence = not fence
            elif not fence:
                if line in ("## English", "## Русский"):
                    ru = line == "## Русский"
                try:
                    typography(line, ru)
                except ValueError as error:
                    fail(f"{path.name}:{n} {error}")

    english = (ROOT / "README.md").read_text(encoding="utf-8")
    russian = (ROOT / "README.ru.md").read_text(encoding="utf-8")
    if "[English](README.md)" not in russian or "[Русский](README.ru.md)" not in english:
        fail("README language links are missing")
    for en, ru, english_path, russian_path in DOCS:
        for path in (ROOT / english_path, ROOT / russian_path):
            if not path.is_file():
                fail(f"missing localized document: {path.relative_to(ROOT)}")
    notes = (NOTES).read_text(encoding="utf-8")
    if "## English" not in notes or "## Русский" not in notes:
        fail("release notes must be bilingual")

    if (ROOT / "docs/INDEX.md").read_text(encoding="utf-8") != index_text(False):
        fail("docs/INDEX.md is stale; run python tools/handbook.py build")
    if (ROOT / "docs/INDEX.ru.md").read_text(encoding="utf-8") != index_text(True):
        fail("docs/INDEX.ru.md is stale; run python tools/handbook.py build")
    print("Public bilingual documentation, local links, and file list are valid.")


def main() -> None:
    if sys.argv[1:] == ["build"]:
        build()
    elif sys.argv[1:] not in ([], ["check"], ["check", "--external"]):
        raise SystemExit("usage: python tools/handbook.py [build|check [--external]]")
    check()
    if "--external" in sys.argv:
        import external_links
        external_links.check({p.relative_to(ROOT).as_posix(): p.read_text(encoding="utf8")
                              for p in [*documents(), *(ROOT / "assets").glob("*.md")]}, published=True)


if __name__ == "__main__":
    main()
