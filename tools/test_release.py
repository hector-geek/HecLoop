"""Release notes must remain bilingual and usable verbatim on GitHub."""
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
        docs = {p.name: p.read_text(encoding='utf8') for p in handbook.documents()}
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
                links.check({'README.md': self.asset, 'README.ru.md': '\n' + self.asset})
            self.assertEqual(self.http.call_count, 1)
            self.assertIn('README.md:1', self.output.getvalue())
            self.assertIn('README.ru.md:2', self.output.getvalue())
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
        for term in ('INCOMPLETE', 'Verified: 0', 'Unconfirmed links: 2', 'DNS unavailable',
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

    def test_live_notes_scanned_even_when_different(self):
        release = dict(tag_name='v3.2.0', name='old', draft=False, body='See ' + self.asset,
                       html_url=links.REPO + '/releases/tag/v3.2.0')
        self.http.side_effect = [(200, {}, json.dumps([release]).encode()), (404, {}, b''), (200, {}, b'')]
        with self.assertRaises(ValueError):
            links.check([], published=True)
        self.assertIn('release text differs', self.output.getvalue())
        self.assertIn('Release v3.2.0:1', self.output.getvalue())
        self.assertIn(call(self.asset, 'HEAD'), self.http.call_args_list)

    def test_api_and_missing_asset(self):
        self.http.return_value = 403, {'X-RateLimit-Remaining': '0'}, b''
        links.check([], published=True)
        self.assertIn('API limit', self.output.getvalue())
        path = links.ROOT / 'docs/releases/3.2.0.md'
        name, body = check_notes(path, path.stem, 'v3.2.0')
        release = dict(tag_name='v3.2.0', name=name, draft=False, body=body, assets=[],
                       html_url=links.REPO + '/releases/tag/v3.2.0')
        self.http.side_effect = [(200, {}, json.dumps([release]).encode()), (200, {}, b'')]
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
                         'run: python tools/handbook.py check --external'):
            self.assertIn(required, text)
        self.assertRegex(text, r'uses: actions/checkout@[a-f0-9]{40} ')
        self.assertEqual(text.count('uses:'), 1)
        self.assertEqual(text.count('run:'), 1)
        for forbidden in ('secrets.', 'environment:', 'production', 'write', 'pull_request', 'tags:'):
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
