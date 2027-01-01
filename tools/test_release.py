"""Release notes must use US English and be usable verbatim on GitHub."""
from pathlib import Path
import os
from unittest.mock import patch, call
from contextlib import redirect_stdout
import io
import json
import socket
import external_links as links
import handbook
import tempfile
import unittest
import hashlib
import update_sign

from release_preflight import (
    CATEGORIES, INTERMEDIATE_NOTICE, check_changelog, check_notes, render_notes, verify_published,
    version_key,
)
import public_preflight as privacy


class Changelog(unittest.TestCase):
    text = (handbook.ROOT / "CHANGELOG.md").read_text(encoding="utf8")
    versions = {p.stem for p in handbook.NOTES.parent.glob("*.md")}

    def reject(self, original, replacement):
        with self.subTest(original=original, replacement=replacement):
            self.assertIn(original, self.text)
            with self.assertRaises(ValueError):
                check_changelog(self.text.replace(original, replacement, 1), handbook.VERSION, self.versions)

    def test_stable_releases(self):
        check_changelog(self.text, handbook.VERSION, self.versions)
        self.reject("# Changelog", "# Changelog\n\n# Changelog")
        self.reject("[All releases]", "[Latest]")
        start = self.text.index("## [3.4.1]")
        end = self.text.index("## [3.4.0]")
        section = self.text[start:end]
        self.reject(section, "")
        self.reject(section, section * 2)
        self.reject(section, section.split("\n\n")[0] + "\n\n")
        self.reject("## [3.4.1]", "## [03.4.1]")
        self.reject("releases/tag/v3.4.1", "releases/tag/v3.4.0")
        next_section = self.text[end:self.text.index("## [3.2.6]")]
        self.reject(section + next_section, next_section + section)
        self.reject("### 3.0.0", section + "### 3.0.0")
        self.reject("</details>", "</details>\n\n" + section)

    def test_intermediate_builds(self):
        for v in ("3.3.1", "3.3.0", "3.2.5", "3.2.4", "3.2.2"):
            line = next(line for line in self.text.splitlines() if line.startswith((f"- [{v}]", f"- {v} ")))
            self.assertIn(f'<a name="{v.replace(".", "")}--intermediate-build"></a>', line)
            self.reject(line + "\n", "")
            self.reject(line, line + "\n" + line)
            self.reject(line, line.replace("Included in", "included in"))
            self.reject(line, f"## {v}")
        self.reject("docs/releases/3.3.1.md", "docs/releases/3.3.0.md")
        self.reject("Included in [3.4.0]", "Included in [3.4.1]")
        self.reject("- 3.2.2 ", "- [3.2.2](docs/releases/3.2.2.md) ")
        entry = self.text.split("- 3.2.2 ", 1)[1].split("\n\n")[0]
        self.reject(entry, entry.splitlines()[0])
        with self.assertRaises(ValueError):
            check_changelog(self.text, handbook.VERSION, self.versions - {"3.3.1"})

    def test_collapsed_history_and_baseline(self):
        block = self.text[self.text.index("<details>"):]
        self.reject(block, "")
        self.reject(block, block * 2)
        self.reject("<details>", "<details open>")
        self.reject("</details>", "")
        self.reject("</summary>", "")
        self.reject("Development history", "History")
        self.reject("### 3.0.0", "## 3.0.0")
        self.reject("Historical baseline.", "")
        self.reject(block[block.index("### 3.0.0"):], "</details>")

    def test_future_releases_sort_numerically_offline(self):
        versions = self.versions.copy()
        intro, body = self.text.split("## ", 1)
        body = "## " + body
        major, minor, _ = version_key(handbook.VERSION)
        for v in (f"{major}.{minor + 1}.0", f"{major}.{minor + 5}.0", f"{major + 1}.0.0"):
            versions.add(v)
            new = f"## [{v}](https://github.com/hector-geek/HecLoop/releases/tag/v{v})\n\n- Example.\n\n"
            check_changelog(intro + new + body, v, versions)
            body = new + body

    def test_linked_heading_anchors(self):
        with tempfile.TemporaryDirectory() as temp, patch.object(handbook, "ROOT", Path(temp)):
            path = Path(temp) / "example.md"
            heading = "## [3.5.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.5.0)\n\n"
            legacy = '<a name="331--intermediate-build"></a>\n\n[Build](#331--intermediate-build)'
            path.write_text(heading + "[Version](#350)\n\n" + legacy, encoding="utf8")
            self.assertEqual(handbook.local_links(path), 2)
            path.write_text(heading + "[Version](#351)", encoding="utf8")
            with self.assertRaisesRegex(ValueError, "broken anchor"):
                handbook.local_links(path)


class Notes(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.file = Path(self.temp.name) / "3.1.0.md"
        self.groups = [[] for _ in CATEGORIES]
        self.groups[0] = ["Open Help."]
        self.groups[-1] = ["Check the checksum."]
        self.body = "# HecLoop 3.1.0 — Help Center\n\n" + render_notes(self.groups)

    def validate(self, body, tag="v3.1.0"):
        self.file.write_text(body, encoding="utf-8")
        check_notes(self.file, "3.1.0", tag)

    def test_current_and_historical_notes(self):
        root = Path(__file__).resolve().parents[1]
        for notes in (root / "docs/releases").glob("*.md"):
            check_notes(notes, notes.stem, "v" + notes.stem)

    def test_intermediate_build_notice(self):
        path = self.file.with_name("3.3.1.md")
        title = "# HecLoop 3.3.1 — Repeat Timing\n\n"
        notice = (INTERMEDIATE_NOTICE + "\n\n"
                  "Included in [HecLoop 3.4.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.0).\n\n")
        text = render_notes(self.groups)
        path.write_text(title + notice + text, encoding="utf8")
        check_notes(path, "3.3.1", "v3.3.1")
        with self.assertRaisesRegex(ValueError, "standalone release"):
            verify_published({"tag_name": "v3.3.1"}, path)
        for body in (text, notice * 2 + text, text + notice, notice.replace("not ", "") + text,
                     notice.rstrip() + "\n" + text, notice, notice.replace("3.4.0", "3.4.1") + text,
                     INTERMEDIATE_NOTICE + "\n\n" + text):
            path.write_text(title + body, encoding="utf8")
            with self.subTest(body=body), self.assertRaises(ValueError):
                check_notes(path, "3.3.1", "v3.3.1")
        with self.assertRaises(ValueError):
            self.validate(self.body.replace(text, notice + text))

    def test_duplicate_headings_outside_examples(self):
        sample = "# Guide\n\n## Build and Test\n\n```markdown\n## Build and Test\n```\n"
        self.file.write_text(sample, encoding="utf8")
        handbook.check_prose(self.file)
        self.file.write_text(sample + "### Build  AND test ###\n", encoding="utf8")
        with self.assertRaisesRegex(ValueError, "duplicate heading"):
            handbook.check_prose(self.file)
        self.file.write_text(sample.rstrip("`\n"), encoding="utf8")
        with self.assertRaisesRegex(ValueError, "unclosed"):
            handbook.check_prose(self.file)

    def test_readme_layout_and_versioned_index(self):
        readme = (handbook.ROOT / "README.md").read_text(encoding="utf8")
        handbook.check_readme(readme)
        for before, after in [("# HecLoop", "# HecLoop 3.5.0"), ("## Features", "## Getting started"),
                              ("docs/INDEX.md", "docs/USAGE.md"), ("download/HecLoop.exe", "download/old.exe"),
                              ("main-dark-en", "help-dark-en"), ("help-light-en", "main-light-en")]:
            with self.subTest(before=before), self.assertRaises(ValueError):
                handbook.check_readme(readme.replace(before, after))
        index = handbook.index_text()
        self.assertIn(f"](releases/{handbook.VERSION}.md)", index)
        self.assertIn("](USAGE.md#profiles)", index)
        self.assertIn("](RELEASES.md#release-process)", index)

    def test_screenshot_gallery(self):
        root = Path(self.temp.name)
        files = ["docs/screenshots/main-dark-en.png", "docs/screenshots/help-light-en.png"]
        (root / "docs/screenshots").mkdir(parents=True)
        for name in files:
            (root / name).write_bytes((handbook.ROOT / name).read_bytes())
        main, help_view = [f'<a href="{name}"><img src="{name}" alt="English view"></a>'
                           for name in files]
        gallery = main + help_view
        handbook.check_gallery(gallery, root, files)
        for invalid in (main, gallery + main, gallery.replace("English view", " "),
                        gallery.replace(files[0], files[1], 1)):
            with self.subTest(gallery=invalid), self.assertRaises(ValueError):
                handbook.check_gallery(invalid, root, files)
        with self.assertRaises(ValueError):
            handbook.check_gallery(main, root, files[:1])
        (root / files[1]).write_bytes((root / files[0]).read_bytes())
        with self.assertRaisesRegex(ValueError, "distinct"):
            handbook.check_gallery(gallery, root, files)
        (root / files[1]).unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            handbook.check_gallery(gallery, root, files)

    def test_historical_coverage(self):
        for version, terms in [("3.2.5", ("97", "37", "Pause", "Scroll Lock", "200")),
                               ("3.2.6", ("97", "37", "PID", "WheelUp")),
                               ("3.3.0", ("500", "600", "3.2.6", ".tkc")),
                               ("3.4.0", ("500", "30", "15%", "PoE"))]:
            path = Path(__file__).resolve().parents[1] / "docs/releases" / (version + ".md")
            block = path.read_text(encoding="utf8")
            for term in terms:
                self.assertIn(term, block)

    def test_measurements(self):
        for value in ("500-600,000 ms", "600000 ms", "600 000 ms", "500ms", "0,5 s", "a  gap",
                      "1-15 rows", "1000–2,000 ms", "1.000 ms", "±15 %", "± 15%"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                self.validate(self.body.replace("Open Help", value + " in Help"))
        self.validate(self.body.replace("Open Help", "Use 500–600,000 ms or 0.5 s and `600000ms`"))
        for v in ("3.3.0", "3.4.0"):
            body = (handbook.ROOT / "docs/releases" / (v + ".md")).read_text(encoding="utf8")
            for first in ("500", "1"):
                self.assertIn(first + "–600,000 ms", body)

    @patch("external_links.time.sleep", lambda _: None)
    @patch.dict(os.environ, GITHUB_STEP_SUMMARY="")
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
                              ("Help Center", "Help center"), ("✨ New Features", "✨ New features"),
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

    def test_single_category_and_invalid_category_sequences(self):
        title = "# HecLoop 3.1.0\n\n"
        for category in CATEGORIES:
            section = f"### {category}\n\n- Open Help.\n"
            self.validate(title + section)
            for invalid in (section + "\n" + section.replace("Open", "Close"),
                            section.replace(category, "Changes"), section.split("\n\n")[0] + "\n"):
                with self.subTest(category=category), self.assertRaises(ValueError):
                    self.validate(title + invalid)

    def test_short_titles_and_brand(self):
        body = render_notes(self.groups)
        for title in ("HecLoop 3.1.0", "HecLoop 3.1.0 — Introducing HecLoop"):
            self.validate("# " + title + "\n\n" + body)
            self.assertEqual(check_notes(self.file, "3.1.0", "v3.1.0"), (title, body))
        for title in ("TenKeyClicker 3.1.0", "HecLoop v3.1.0", "HecLoop 3.1.1", "HecLoop 3.1.0 ",
                      "HecLoop 3.1.0 — ", "HecLoop 3.1.0 — ✨ Help", "HecLoop 3.1.0 — HecLoop"):
            with self.subTest(title=title), self.assertRaises(ValueError):
                self.validate("# " + title + "\n\n" + body)
        legacy = self.file.with_name("3.0.1.md")
        legacy.write_text("# TenKeyClicker 3.0.1\n\n" + body, encoding="utf8")
        check_notes(legacy, "3.0.1", "v3.0.1")
        legacy.write_text("# HecLoop 3.0.1\n\n" + body, encoding="utf8")
        with self.assertRaises(ValueError):
            check_notes(legacy, "3.0.1", "v3.0.1")

    def test_publication_format(self):
        self.assertNotIn("Improvements", self.body)
        self.validate(self.body)
        title, body = check_notes(self.file, "3.1.0", "v3.1.0")
        self.assertEqual(title, "HecLoop 3.1.0 — Help Center")
        self.assertEqual(body, "### ✨ New Features\n\n- Open Help.\n\n"
                               "### 📝 Important Notes\n\n- Check the checksum.\n")
        self.assertEqual(self.body, "# " + title + "\n\n" + body)

    def test_no_language_blocks_or_repeated_titles(self):
        for extra in ("## English", "## Russian", "## \u0420\u0443\u0441\u0441\u043a\u0438\u0439",
                      "---", "- English \u044f.", "- HecLoop 3.1.0 — Help Center.", "- OPEN HELP."):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                self.validate(self.body.replace("Open Help.", "Open Help.\n\n" + extra))

    def test_public_document_language(self):
        for rel, text in (("guide.ru.md", "Text"), ("docs/screenshots/main-dark-ru.png", ""),
                          ("SECURITY.md", "[Read](old.RU.md#report)"),
                          ("docs/guide.md", "[News](guide%2Eru.md)"),
                          ("README.md", "[English](README.md) | [RU](guide.md)"),
                          ("README.md", "English \u0430"), ("README.md", "&#x410;"),
                          ("README.md", "\U0001f1fa\U0001f1f8"), ("CHANGELOG.md", "## English"),
                          (".github/workflows/test.yml", "name: \u042f"), ("src/lib.rs", "// \u044f")):
            with self.subTest(rel=rel), self.assertRaises(ValueError):
                privacy.check_public_language(rel, text)

    def test_localization_is_embedded_and_allowed(self):
        for module, pair in (
                ("ui", 'Lang(false) => "\u0420\u0443\u0441\u0441\u043a\u0438\u0439"'),
                ("ui", 'Lang(true) => "English"'),
                ("ui", '"\u0421\u0442\u0430\u0440\u0442", "Start"'),
                ("help", '"\u0421\u043f\u0440\u0430\u0432\u043a\u0430", "Help"'),
                ("access", '"\u0417\u0430\u043a\u0440\u044b\u0442\u044c", "Close"')):
            rel = f"src/win/{module}.rs"
            text = (handbook.ROOT / rel).read_text(encoding="utf8")
            self.assertIn(pair, text)
            privacy.check_public_language(rel, text)

    def test_empty_category(self):
        for missing in ("- Open Help.", "- Check the checksum."):
            with self.assertRaises(ValueError):
                self.validate(self.body.replace(missing, ""))

    def test_wrong_tag_or_path(self):
        with self.assertRaises(ValueError):
            self.validate(self.body, "v3.1.1")
        self.file = self.file.with_name("3.1.1.md")
        with self.assertRaises(ValueError):
            self.validate(self.body)

    def test_wrong_order(self):
        with self.assertRaises(ValueError):
            self.validate(self.body.replace("✨ New Features", "📝 Important Notes"))


class ExternalLinks(unittest.TestCase):
    transport = staticmethod(links.request)
    latest = links.REPO + '/releases/latest'
    asset = latest + '/download/HecLoop.exe'

    def setUp(self):
        # No DNS, network, sleeping, real credentials or runner annotations.
        self.dns = self.enterContext(patch('external_links.socket.getaddrinfo',
                                          return_value=[(0, 0, 0, 0, ('8.8.8.8', 443))]))
        self.http = self.enterContext(patch('external_links.request', return_value=(200, {}, b'')))
        self.sleep = self.enterContext(patch('external_links.time.sleep'))
        self.output = self.enterContext(redirect_stdout(io.StringIO()))
        self.enterContext(patch.dict(os.environ, GITHUB_STEP_SUMMARY='', GH_TOKEN=''))

    def test_real_documents(self):
        docs = {p.relative_to(handbook.ROOT).as_posix(): p.read_text(encoding='utf8')
                for p in handbook.documents()}
        self.assertEqual(set(docs), {name for name in privacy.published_paths()
                                     if name.lower().endswith(".md")})
        self.assertTrue({"README.md", "SECURITY.md", "CHANGELOG.md"} <= docs.keys())
        urls = links.check(docs)
        self.assertTrue({self.latest, self.asset, links.REPO + '/releases',
                         links.REPO + '/security', 'https://github.com/hector-geek'} <= urls.keys())
        self.assertEqual(self.http.call_count, len(urls))
        self.assertTrue(all(c.args[1] == 'HEAD' for c in self.http.call_args_list))

    def test_permanent_errors_and_multiple_sources(self):
        for code in (404, 410):
            self.http.reset_mock()
            self.http.return_value = code, {}, b''
            with self.assertRaises(ValueError):
                links.check({'README.md': self.asset, 'SECURITY.md': '\n' + self.asset})
            self.assertEqual(self.http.call_count, 1)
            self.assertIn('README.md:1', self.output.getvalue())
            self.assertIn('SECURITY.md:2', self.output.getvalue())
            self.assertIn('::error::', self.output.getvalue())
            self.assertIn(f'HTTP {code}', self.output.getvalue())

    def test_retry_budget_and_recovery(self):
        self.http.side_effect = [(429, {'Retry-After': '3'}, b''), (503, {}, b''), (200, {}, b'')]
        self.assertEqual(links.Session().probe(self.latest), links.Result('OK', 2))
        self.assertEqual(self.sleep.call_args_list, [call(3), call(2)])
        self.http.side_effect = None
        self.http.return_value = 429, {'Retry-After': '3600'}, b''
        self.assertEqual(links.Session().probe(self.latest), links.Result('HTTP 429'))
        self.assertEqual(self.sleep.call_count, 2)
        self.http.return_value = 500, {}, b''
        self.assertEqual(links.Session().probe(self.latest), links.Result('HTTP 500', 2))

    def test_incomplete_run_and_summary(self):
        with tempfile.TemporaryDirectory() as d:
            summary = Path(d) / 'summary'
            with patch.dict(os.environ, GITHUB_STEP_SUMMARY=str(summary)):
                self.http.side_effect = [socket.gaierror()] * 3 + [TimeoutError()] * 3
                links.check([self.latest, self.asset])
            text = summary.read_text(encoding='utf8')
        for term in ('INCOMPLETE', 'Verified URLs: 0', 'Unconfirmed links: 2', 'DNS unavailable',
                     'timeout', 'Broken links: 0', 'after 2 retries'):
            self.assertIn(term, text)
        self.assertIn('::warning::', self.output.getvalue())

    def test_redirects_and_anchors_share_requests(self):
        tag = links.REPO + '/releases/tag/v3.4.1'
        self.http.side_effect = [(302, {'Location': tag}, b''), (200, {}, b'<div id="ok">')]
        results = links.check([self.latest, tag + '#ok', tag + '#unknown'])
        self.assertEqual(self.http.call_count, 2)
        self.assertEqual(results[tag + '#ok'], 'OK')
        self.assertEqual(results[tag + '#unknown'], 'unconfirmed anchor')
        host = 'https://release-assets.githubusercontent.com/'
        self.http.side_effect = [(302, {'Location': host + str(i)}, b'') for i in range(6)]
        self.assertEqual(links.probe(self.asset), 'too many redirects')
        self.http.side_effect = [(302, {'Location': host + 'file'}, b''), (302, {'Location': self.asset}, b'')]
        self.assertEqual(links.probe(self.asset), 'redirect loop')

    def test_unsafe_destinations_and_redaction(self):
        for dest in ('http://localhost', 'https://169.254.169.254/', 'https://[::1]/',
                     'https://api.github.com/', 'https://github.com:8443/', 'https://127.0.0.1/'):
            self.http.return_value = 302, {'Location': dest + '?sig=hidden'}, b''
            with self.assertRaises(ValueError):
                links.check([self.asset])
        with self.assertRaises(ValueError):
            links.check([self.latest + '?token=hidden', 'https://[invalid'])
        self.assertNotIn('hidden', self.output.getvalue())
        self.assertEqual(self.http.call_count, 6)

    @staticmethod
    def release(tag='v3.2.0'):
        path = links.ROOT / 'docs/releases' / (tag[1:] + '.md')
        name, body = check_notes(path, path.stem, tag)
        names = (['TenKeyClicker.exe', 'SHA256.txt'] if tag == 'v3.0.1' else
                 ['HecLoop.exe', 'SHA256.txt', 'update.json', 'update.json.sig'])
        return dict(tag_name=tag, name=name, body=body, draft=False, prerelease=False,
                    html_url=links.REPO + '/releases/tag/' + tag,
                    assets=[dict(name=n, state='uploaded') for n in names])

    def api(self, *responses):
        pages = iter(responses)

        def request(url, method):
            if method == 'API':
                value = next(pages)
                return value if isinstance(value, tuple) else (200, {}, json.dumps(value).encode())
            return 200, {}, b''

        self.http.side_effect = request

    def test_pending_heading_only(self):
        old = self.release()
        url = links.REPO + '/releases/tag/v3.6.0'
        docs = {'CHANGELOG.md': '## [3.6.0](' + url + ')',
                'docs/releases/3.6.0.md': 'New notes', 'docs/releases/3.2.0.md': 'Old notes'}
        with patch.object(links, 'release_snapshot', return_value=([old], 'v3.2.0', None)):
            self.http.side_effect = lambda link, method: (404 if link == url else 200, {}, b'')
            result = links.check(docs, published=True, pending='3.6.0')
            self.assertEqual(result[url], 'pending publication')
            self.assertIn('Verified URLs: 1', self.output.getvalue())
            for invalid in [dict(docs, other=url), {'CHANGELOG.md': docs['CHANGELOG.md']},
                            {**docs, 'CHANGELOG.md': url}, {**docs, 'docs/releases/3.5.0.md': 'Notes'}]:
                with self.assertRaises(ValueError):
                    links.check(invalid, published=True, pending='3.6.0')
            with self.assertRaises(ValueError):
                links.check(docs, published=True)
            self.http.side_effect = lambda link, method: (410 if link == url else 200, {}, b'')
            with self.assertRaises(ValueError):
                links.check(docs, published=True, pending='3.6.0')

    def test_published_heading_404_always_fails(self):
        current = self.release('v3.6.0')
        url = current['html_url']
        docs = {'CHANGELOG.md': '## [3.6.0](' + url + ')',
                'docs/releases/3.6.0.md': 'Notes', 'docs/releases/3.2.0.md': 'Notes'}
        self.http.side_effect = lambda link, method: (404 if link == url else 200, {}, b'')
        with patch.object(links, 'release_snapshot', return_value=([current, self.release()], 'v3.6.0', None)):
            for expected in ('', 'v3.6.0'):
                with self.assertRaises(ValueError):
                    links.check(docs, published=True, expected=expected, pending='3.6.0')

    def test_release_visibility_and_independent_recheck(self):
        current = self.release()
        old = self.release('v3.0.1')
        self.api([old], old, [current, old], old, [current, old], current,
                 [current, old], current)
        for _ in range(2):
            links.check([], published=True, expected='v3.2.0')
        self.assertEqual(self.sleep.call_args_list, [call(2), call(5)])
        for endpoint in (links.API + '1', links.LATEST):
            self.assertEqual(self.http.call_args_list.count(call(endpoint, 'API')), 4)
        self.assertTrue(all(c.args[1] in ('API', 'GET', 'HEAD') for c in self.http.call_args_list))
        for line in ('Expected release: v3.2.0', 'Latest published release: v3.2.0',
                     'Published releases checked: 2', 'Release errors: 0'):
            self.assertEqual(self.output.getvalue().count(line), 2)

    def test_release_not_published_or_not_latest(self):
        current = self.release()
        old = self.release('v3.0.1')
        for releases, latest in [([old], current), ([current], old),
                                 ([dict(current, draft=True)], current),
                                 ([dict(current, prerelease=True)], current)]:
            with self.subTest(releases=len(releases), latest=latest['tag_name']):
                self.api(*([releases, latest] * 4))
                self.sleep.reset_mock()
                with self.assertRaises(ValueError):
                    links.check([], published=True, expected='v3.2.0')
                self.assertEqual(self.sleep.call_count, 3)
        self.assertIn('expected Stable release missing', self.output.getvalue())
        self.assertIn('unexpected Latest release', self.output.getvalue())

    def test_all_pages_and_intermediate_builds(self):
        current = self.release()
        legacy = self.release('v3.0.1')
        self.api([legacy, dict(current, draft=True)], [current], current)
        with patch.object(links, 'PAGE_SIZE', 2):
            links.check([], published=True, expected='v3.2.0')
        self.assertIn(call(links.API + '2', 'API'), self.http.call_args_list)
        self.assertIn('Checked tags: v3.0.1, v3.2.0', self.output.getvalue())
        self.api([current, self.release('v3.3.1')], current)
        with self.assertRaises(ValueError):
            links.check([], published=True, expected='v3.2.0')
        self.assertIn('unexpected release entry', self.output.getvalue())
        self.assertIn('Published releases checked: 1', self.output.getvalue())

    def test_strict_release_metadata_and_assets(self):
        current = self.release()
        for change in (dict(name='Changed'), dict(body='Changed'), dict(assets=None),
                       dict(assets=current['assets'] * 2),
                       dict(assets=current['assets'][:-1]), dict(assets=[dict(state='new')])):
            self.api([{**current, **change}], current)
            with self.assertRaises(ValueError):
                links.check([], published=True, expected='v3.2.0')
        self.assertIn('published release text differs', self.output.getvalue())
        self.assertIn('missing official asset', self.output.getvalue())
        self.api([dict(current, name='Changed')], current)
        links.check([], published=True)
        self.assertIn('::warning::WARNING', self.output.getvalue())

    def test_strict_check_requires_historical_releases_but_not_intermediate_builds(self):
        current = self.release()
        self.api([current], current)
        docs = {'docs/releases/3.2.0.md': '', 'docs/releases/3.2.4.md': ''}
        links.check(docs, published=True, expected='v3.2.0')
        self.api([current], current)
        docs['docs/releases/3.0.1.md'] = ''
        with self.assertRaises(ValueError):
            links.check(docs, published=True, expected='v3.2.0')
        self.assertIn('v3.0.1 · expected Stable release missing', self.output.getvalue())

    def test_latest_endpoint_lags_behind_the_release_list(self):
        current = self.release()
        self.api([current], (404, {}, b''), [current], current)
        links.check([], published=True, expected='v3.2.0')
        self.sleep.assert_called_once_with(2)
        self.assertIn('Latest published release: v3.2.0', self.output.getvalue())

    def test_api_failure_never_confirms_publication(self):
        current = self.release()
        self.api((503, {}, b''), [current], current)
        links.check([], published=True, expected='v3.2.0')
        self.sleep.assert_called_once_with(1)
        self.sleep.reset_mock()
        self.api(*[(403, {'X-RateLimit-Remaining': '0'}, b'')] * 3)
        with self.assertRaises(ValueError):
            links.check([], published=True, expected='v3.2.0')
        self.assertEqual(self.sleep.call_count, 2)
        text = self.output.getvalue()
        for item in ('API limit', 'INCOMPLETE', 'release verification incomplete', 'Broken links: 0'):
            self.assertIn(item, text)

    def test_version_input_is_data(self):
        with patch.object(handbook, 'check'), patch('sys.argv', ['handbook.py', 'check', '--external']):
            with patch.dict(os.environ, HECLOOP_EXPECTED_VERSION='0.0.0'):
                with self.assertRaises(SystemExit):
                    handbook.main()
        for tag in ('v3.3.1', 'v03.1.0', 'v3.1.0\n::warning::unexpected'):
            with self.assertRaises(ValueError):
                links.check([], published=True, expected=tag)
        self.http.assert_not_called()
        self.assertNotIn('unexpected', self.output.getvalue())

    def test_live_notes_scanned_even_when_different(self):
        release = dict(self.release(), name='old', body='See ' + self.asset)
        self.http.side_effect = [(200, {}, json.dumps([release]).encode()),
                                 (200, {}, json.dumps(release).encode()), (404, {}, b''), (200, {}, b'')]
        with self.assertRaises(ValueError):
            links.check([], published=True)
        self.assertIn('release text differs', self.output.getvalue())
        self.assertIn('Broken links: 1', self.output.getvalue())
        self.assertIn('Release v3.2.0:1', self.output.getvalue())
        self.assertIn(call(self.asset, 'HEAD'), self.http.call_args_list)

    def test_api_and_missing_asset(self):
        self.http.return_value = 403, {'X-RateLimit-Remaining': '0'}, b''
        links.check([], published=True)
        self.assertIn('API limit', self.output.getvalue())
        release = dict(self.release(), assets=[])
        self.api([release], release)
        with self.assertRaises(ValueError):
            links.check([], published=True)
        self.assertIn('missing official asset', self.output.getvalue())

    def test_credential_scope_and_download_limit(self):
        with patch.dict(os.environ, GITHUB_ACTIONS='true', GH_TOKEN='example'), \
                patch('external_links.build_opener') as opener:
            send = opener.return_value.open
            response = send.return_value
            response.status = 200
            response.headers.get_content_type.return_value = 'application/octet-stream'
            self.transport(links.API + '1', 'API')
            self.assertTrue(send.call_args.args[0].has_header('Authorization'))
            response.read.assert_called_once_with(links.MAX_JSON + 1)
            self.transport(links.LATEST, 'API')
            self.assertTrue(send.call_args.args[0].has_header('Authorization'))
            response.read.reset_mock()
            for url in (self.asset, 'https://release-assets.githubusercontent.com/file'):
                self.transport(url, 'GET')
                req = send.call_args.args[0]
                self.assertFalse(req.has_header('Authorization'))
                self.assertEqual(req.get_header('Range'), 'bytes=0-65535')
            response.read.assert_not_called()
            with self.assertRaises(ValueError):
                self.transport(self.latest, 'API')

    def test_signed_redirect_is_not_reported(self):
        target = 'https://release-assets.githubusercontent.com/file?sig=hidden'
        self.http.side_effect = [(302, {'Location': target}, b''), (410, {}, b'')]
        with self.assertRaises(ValueError):
            links.check([self.asset])
        self.assertIn(self.asset, self.output.getvalue())
        self.assertNotIn('hidden', self.output.getvalue())

    def test_external_workflow_boundaries(self):
        text = (links.ROOT / '.github/workflows/external-links.yml').read_text(encoding='utf8')
        self.assertIn('permissions:\n  contents: read\n\n', text)
        self.assertEqual(text.count('permissions:'), 1)
        for required in ("cron: '17 12 * * 1'", 'workflow_dispatch:', 'branches: [hecloop]',
                         'timeout-minutes: 10', 'persist-credentials: false', 'concurrency:',
                         'workflow_call:', 'expected_version:', 'github.run_id',
                         "cancel-in-progress: ${{ github.event_name == 'push' }}",
                         'HECLOOP_EXPECTED_VERSION: ${{ inputs.expected_version }}',
                         'run: python tools/handbook.py check --external'):
            self.assertIn(required, text)
        self.assertNotIn('workflow_run:', text)
        self.assertNotIn('secrets:', text)
        self.assertNotIn('release:', text)
        self.assertRegex(text, r'uses: actions/checkout@[a-f0-9]{40} ')
        self.assertEqual(text.count('uses:'), 1)
        self.assertEqual(text.count('run:'), 1)
        for forbidden in ('.ru.md', 'secrets.', 'environment:', 'production', 'write', 'pull_request', 'tags:'):
            self.assertNotIn(forbidden, text)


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
