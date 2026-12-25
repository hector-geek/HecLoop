"""Build and verify the public documentation index."""
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlsplit, unquote
import os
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


class Gallery(HTMLParser):
    def __init__(self):
        super().__init__()
        self.link = None
        self.images = set()

    def handle_starttag(self, tag, attrs):
        fields = dict(attrs)
        if tag == "a":
            self.link = fields.get("href")
        elif tag == "img":
            src = fields.get("src") or ""
            if src.startswith("docs/screenshots/"):
                if src != self.link or not (fields.get("alt") or "").strip():
                    fail("each screenshot needs alt text and a link to the same image")
                if src in self.images:
                    fail("duplicate screenshot in README.md")
                self.images.add(src)

    def handle_endtag(self, tag):
        if tag == "a":
            self.link = None


def check_gallery(readme, root, manifest):
    expected = {name for name in manifest if name.startswith("docs/screenshots/")}
    gallery = Gallery()
    gallery.feed(readme)
    gallery.close()
    files = {p.relative_to(root).as_posix() for p in (root / "docs/screenshots").rglob("*") if p.is_file()}
    if not expected or gallery.images != expected or files != expected:
        fail("missing or unused screenshot: check README.md and tools/public-files.txt")
    if not all(name.endswith("-en.png") for name in files):
        fail("use English PNG screenshots")
    images = {(root / name).read_bytes() for name in files}
    # The public preflight already checks PNG integrity and metadata.
    if len(images) != len(files) or len({data[16:24] for data in images}) != 1:
        fail("screenshots must be distinct and have matching dimensions")


def check_prose(path):
    from release_preflight import typography
    headings = set()
    fence = None
    for n, line in enumerate(path.read_text(encoding="utf8").splitlines(), 1):
        if fence:
            if line.strip().startswith(fence) and not line.strip().strip(fence[0]):
                fence = None
            continue
        opening = re.match(r"^ {0,3}(`{3,}|~{3,})", line)
        if opening:
            fence = opening[1]
            continue
        heading = re.match(r"^ {0,3}#{1,6}\s+(.+)", line)
        if heading:
            key = " ".join(re.sub(r"\s+#+\s*$", "", heading[1]).casefold().split())
            if key in headings:
                fail(f"{path.name}:{n} duplicate heading")
            headings.add(key)
        try:
            typography(line)
        except ValueError as error:
            fail(f"{path.name}:{n} {error}")


def check() -> None:
    sys.path.insert(0, str(ROOT / "tools"))
    import public_preflight
    public_preflight.validate()

    from release_preflight import check_changelog, check_notes
    paths = documents()
    for path in paths:
        check_prose(path)
    check_gallery((ROOT / "README.md").read_text(encoding="utf8"), ROOT,
                  public_preflight.MANIFEST.read_text(encoding="utf8").splitlines())
    count = sum(local_links(path) for path in paths)
    print(f"Checked {count} internal links.")

    for _, name in DOCS:
        if not (ROOT / "docs" / name).is_file():
            fail(f"missing document: docs/{name}")
    if not NOTES.is_file():
        fail("missing current release notes")
    sources = list(NOTES.parent.glob("*.md"))
    check_changelog((ROOT / "CHANGELOG.md").read_text(encoding="utf8"), VERSION,
                    {path.stem for path in sources})
    for notes in sources:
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
        version = os.getenv("HECLOOP_EXPECTED_VERSION", "")
        if version and version != VERSION:
            raise SystemExit("Expected Stable version must match Cargo.toml.")
        external_links.check({p.relative_to(ROOT).as_posix(): p.read_text(encoding="utf8")
                              for p in documents()}, published=True, expected="v" + version if version else "")


if __name__ == "__main__":
    main()
