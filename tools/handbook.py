"""Build and verify the public documentation index."""
from pathlib import Path
from urllib.parse import urlsplit, unquote
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
NOTES = ROOT / f"docs/releases/{VERSION}.md"
DOCS = [
    ("Architecture", "ARCHITECTURE.md"),
    ("Build and test", "BUILD.md"),
    ("Contributing", "CONTRIBUTING.md"),
    ("Known limitations", "LIMITATIONS.md"),
    ("Stable releases", "RELEASES.md"),
    ("Updates", "UPDATES.md"),
]


def fail(message: str) -> None:
    raise ValueError(message)


def index_text() -> str:
    lines = ["# Documentation index", "", "[README](../README.md)", "", "## Documentation", ""]
    lines.extend(f"- [{name}]({path})" for name, path in DOCS)
    lines += ["- [Security](../SECURITY.md)", "", "## Application", "",
              "- [Changelog](../CHANGELOG.md)", f"- [Stable release notes](releases/{VERSION}.md)",
              "- [Screenshot gallery](../README.md#screenshots)", ""]
    return "\n".join(lines)


def build() -> None:
    (ROOT / "docs/INDEX.md").write_text(index_text(), encoding="utf-8", newline="\n")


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
    # Include public templates and notices as well as the main guides.
    from public_preflight import MANIFEST
    return [ROOT / name for name in MANIFEST.read_text(encoding="utf8").splitlines()
            if name.lower().endswith(".md")]


def check() -> None:
    sys.path.insert(0, str(ROOT / "tools"))
    import public_preflight
    public_preflight.validate()

    count = sum(local_links(path) for path in documents())
    print(f"Checked {count} internal links.")
    from release_preflight import check_notes, typography
    for path in documents():
        fence = False
        for n, line in enumerate(path.read_text(encoding="utf8").splitlines(), 1):
            if line.startswith(("```", "~~~")):
                fence = not fence
            elif not fence:
                try:
                    typography(line)
                except ValueError as error:
                    fail(f"{path.name}:{n} {error}")

    for _, name in DOCS:
        if not (ROOT / "docs" / name).is_file():
            fail(f"missing document: docs/{name}")
    if not NOTES.is_file():
        fail("missing current release notes")
    for notes in NOTES.parent.glob("*.md"):
        check_notes(notes, notes.stem, "v" + notes.stem)
    if (ROOT / "docs/INDEX.md").read_text(encoding="utf-8") != index_text():
        fail("docs/INDEX.md is stale. Run python tools/handbook.py build")
    print("US English documentation, local links, and public file list are valid.")


def main() -> None:
    if sys.argv[1:] == ["build"]:
        build()
    elif sys.argv[1:] not in ([], ["check"], ["check", "--external"]):
        raise SystemExit("usage: python tools/handbook.py [build|check [--external]]")
    check()
    if "--external" in sys.argv:
        import external_links
        external_links.check({p.relative_to(ROOT).as_posix(): p.read_text(encoding="utf8")
                              for p in documents()}, published=True)


if __name__ == "__main__":
    main()
