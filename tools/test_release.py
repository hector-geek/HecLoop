"""Release notes must remain bilingual and usable verbatim on GitHub."""
from pathlib import Path
import os
from unittest.mock import patch
import tempfile
import unittest
import hashlib
import update_sign

from release_preflight import CATEGORIES, check_notes, render_notes, verify_published
import public_preflight as privacy


class Notes(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.file = Path(self.temp.name) / "3.1.0.md"
        self.groups = [([], []) for _ in CATEGORIES]
        self.groups[0] = (["Open Help."], ["Откройте справку."])
        self.groups[-1] = (["Check the checksum."], ["Сверьте хеш."])
        self.body = "# HecLoop 3.1.0 — Help Center\n\n" + render_notes(self.groups)

    def validate(self, body, tag="v3.1.0"):
        self.file.write_text(body, encoding="utf-8")
        check_notes(self.file, "3.1.0", tag)

    def test_current_and_historical_notes(self):
        root = Path(__file__).resolve().parents[1]
        for notes in (root / "docs/releases").glob("*.md"):
            check_notes(notes, notes.stem, "v" + notes.stem)

    def test_historical_coverage(self):
        for version, terms in [("3.2.5", ("97", "37", "Pause", "Scroll Lock", "200")),
                               ("3.2.6", ("97", "37", "PID", "WheelUp")),
                               ("3.3.0", ("500", "600", "3.2.6", ".tkc")),
                               ("3.4.0", ("500", "30", "15%", "PoE"))]:
            path = Path(__file__).resolve().parents[1] / "docs/releases" / (version + ".md")
            for block in path.read_text(encoding="utf8").split("## Русский"):
                for term in terms:
                    self.assertIn(term, block)

    def test_measurements(self):
        for value in ("500-600,000 ms", "600000 ms", "600 000 ms", "500ms", "0,5 s", "a  gap"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                self.validate(self.body.replace("Open Help", value + " in Help"))
        self.validate(self.body.replace("Open Help", "Use 500–600,000 ms or 0.5 s and `600000ms`")
                      .replace("Откройте справку", "Задайте 500–600 000 мс или 0,5 с"))
        for bad in ("0.5 с", "500мс", "600,000 мс"):
            with self.assertRaises(ValueError):
                self.validate(self.body.replace("Откройте справку", "Задайте " + bad))
        notes = Path(__file__).resolve().parents[1] / "docs/releases"
        for v in ("3.3.0", "3.4.0"):
            body = (notes / (v + ".md")).read_text(encoding="utf8")
            for unit in ("600,000 ms", "600 000 мс"):
                self.assertIn("500–" + unit, body)
                self.assertIn("1–" + unit, body)

    @patch("external_links.socket.getaddrinfo", return_value=[(0,0,0,0,("8.8.8.8",443))])
    @patch("external_links.request")
    def test_network_checks(self, request, dns):
        from external_links import check, probe
        url = "https://github.com/hector-geek/HecLoop/releases/latest"
        request.side_effect = [(405, {}, b""), (206, {}, b"")]
        self.assertEqual(check([url, url]), {url: "OK"})
        self.assertEqual(request.call_count, 2)
        request.side_effect = None
        for code, status in [(403,"HTTP 403"),(429,"HTTP 429"),(503,"HTTP 503"),(404,"broken")]:
            request.return_value = code, {}, b""
            self.assertEqual(probe(url), status)
        request.return_value = 403, {"X-RateLimit-Remaining":"0"}, b""
        self.assertEqual(probe(url), "API limit")
        request.side_effect = TimeoutError()
        self.assertEqual(probe(url), "network error")
        request.side_effect = None
        asset = url + "/download/HecLoop.exe"
        for dest, status in [(asset, "redirect loop"), ("https://localhost/", "disallowed destination")]:
            request.return_value = 302, {"Location":dest}, b""
            self.assertEqual(probe(asset), status)
        dns.return_value = [(0,0,0,0,("127.0.0.1",443))]
        self.assertEqual(probe(url), "disallowed destination")

    def test_format(self):
        for before, after in [("3.1.0", "03.1.0"), ("3.1.0", "v3.1.0"), (" — ", " - "),
                              ("Help Center", ""), ("Help Center", "Help Center 3.1.0"),
                              ("Help Center", "Help center"), ("---", ""), ("---", "---\n---"),
                              ("✨", "⚡"), ("✨ ", ""), ("Open Help.", "Open Help"),
                              ("Open Help.", "Open Help.\n- Open Help."),
                              ("- Open", "* Open"), ("Open", "🚀 Open"),
                              ("- Open", "### ✨ New Features\n\n- Open")]:
            with self.subTest(before=before, after=after), self.assertRaises(ValueError):
                self.validate(self.body.replace(before, after))

    def test_published(self):
        self.validate(self.body)
        title, body = check_notes(self.file, "3.1.0", "v3.1.0")
        data = dict(name=title, body=body, tag_name="v3.1.0",
                    html_url="https://github.com/hector-geek/HecLoop/releases/tag/v3.1.0")
        verify_published(data, self.file)
        for field in data:
            with self.assertRaises(ValueError):
                verify_published({**data, field: "changed"}, self.file)

    def test_phone_redaction(self):
        for prefix in ["(202) ", "202.", "+1-202-", "+44 20 "]:
            value = prefix + "555" + "-0142"
            with self.assertRaisesRegex(ValueError, r"^possible phone sample:2$"):
                privacy.audit_text("safe\n" + value, "sample")
        privacy.audit_text("3.4.0 2026-01-02 v3.2.6", "sample")

    def test_private_list(self):
        values = self.file.with_name("filters.txt")
        values.write_text("ExampleOnlyMarker", encoding="utf8")
        self.addCleanup(privacy.local_values.cache_clear)
        with patch.dict(os.environ, HECLOOP_PRIVATE_LIST=str(values)):
            privacy.local_values.cache_clear()
            with self.assertRaisesRegex(ValueError, "^private value sample:2$"):
                privacy.audit_text("line one\nexampleonlymarker", "sample")
        with patch.dict(os.environ, HECLOOP_PRIVATE_LIST=str(privacy.ROOT / "README.md")):
            privacy.local_values.cache_clear()
            with self.assertRaises(ValueError):
                privacy.local_values()

    def test_semver(self):
        for v in ("03.1.0", "3.01.0", "3.1", "3.1.0-rc", "3.1.0.0"):
            note = self.file.with_name(v + ".md")
            note.write_text(self.body.replace("3.1.0", v), encoding="utf8")
            with self.assertRaises(ValueError):
                check_notes(note, v, "v" + v)

    def test_historical_categories(self):
        for v, count in [("3.2.5", 5), ("3.2.6", 10), ("3.3.0", 5)]:
            source = Path(__file__).resolve().parents[1] / "docs/releases" / (v + ".md")
            en, ru = source.read_text(encoding="utf8").split("## Русский")
            self.assertEqual(en.count("### "), count)
            self.assertEqual(ru.count("### "), count)

    def test_omit_empty_pairs(self):
        self.assertNotIn("Improvements", self.body)
        self.assertNotIn("Улучшения", self.body)
        self.validate(self.body)

    def test_untranslated(self):
        for mutation in (self.body.split("## Русский")[0], self.body.replace("Откройте справку.", "Open Help."),
                         self.body.replace("Open Help.", "Open Help.\n- Click the button.")):
            with self.assertRaises(ValueError):
                self.validate(mutation)

    def test_empty_category(self):
        with self.assertRaises(ValueError):
            self.validate(self.body.replace("- Откройте справку.", ""))

    def test_wrong_tag_or_path(self):
        with self.assertRaises(ValueError):
            self.validate(self.body, "v3.1.1")
        self.file = self.file.with_name("3.1.1.md")
        with self.assertRaises(ValueError):
            self.validate(self.body)

    def test_wrong_order(self):
        with self.assertRaises(ValueError):
            self.validate(self.body.replace("✨ New Features", "📝 Important Notes"))


class UpdateFiles(unittest.TestCase):
    def test_require_approved_digest(self):
        data = bytes(1024)
        sha = hashlib.sha256(data).hexdigest()
        with self.assertRaises(ValueError):
            update_sign.canonical("3.1.0", data + b"x", sha)
        raw = update_sign.canonical("3.1.0", data, sha.upper())
        self.assertEqual(raw, ('{"file":"HecLoop.exe","platform":"windows-x64","product":"HecLoop",'
                               '"sha256":"' + sha + '","size":1024,"version":"3.1.0"}\n').encode())


if __name__ == "__main__":
    unittest.main()
