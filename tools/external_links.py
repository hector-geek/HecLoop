"""Optional read-only checks for the public documentation and published notes."""
from collections import defaultdict
from dataclasses import dataclass
from email.utils import parsedate_to_datetime
from http.client import HTTPException
import ipaddress
import json
import math
import os
import re
import socket
import time
from urllib.parse import urljoin, urlsplit, urldefrag, unquote
from urllib.request import Request, build_opener, HTTPRedirectHandler
from urllib.error import HTTPError, URLError

from release_preflight import INTERMEDIATE_BUILDS, ROOT, release_link, version_key, verify_published

HOST = 'github.com'
DOWNLOADS = {'release-assets.githubusercontent.com', 'objects.githubusercontent.com',
             'github-releases.githubusercontent.com'}
REPO = 'https://github.com/hector-geek/HecLoop'
PAGE_SIZE = 20
RELEASES = 'https://api.github.com/repos/hector-geek/HecLoop/releases'
API = f'{RELEASES}?per_page={PAGE_SIZE}&page='
LATEST = RELEASES + '/latest'
TAG = r'v(?:0|[1-9]\d{0,4})(?:\.(?:0|[1-9]\d{0,4})){2}'
REDIRECT = {301, 302, 303, 307, 308}
MAX_REDIRECTS = 5
MAX_JSON = 1024 * 1024
LINK = re.compile(r'(?:https?:|(?<=\]\()(?:[a-z][a-z0-9+.-]*:|//))[^\s<>"`\])]*', re.I)
# Never echo arbitrary text from a release, URL parameters or redirect destinations.
PUBLIC = re.compile(re.escape(REPO.removesuffix('/HecLoop')) +
                    rf'(?:/HecLoop(?:/security|/releases(?:/tag/{TAG}|/latest'
                    rf'(?:/download/HecLoop\.exe)?|/download/{TAG}/'
                    r'(?:HecLoop\.exe|TenKeyClicker\.exe|SHA256\.txt|update\.json(?:\.sig)?))?)?)?')


class StopRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def public_host(host):
    addresses = socket.getaddrinfo(host, 443, type=socket.SOCK_STREAM)
    if not addresses:
        raise socket.gaierror()
    return all(ipaddress.ip_address(a[4][0]).is_global for a in addresses)


def allowed(url, download=False):
    if (len(url) > 8192 or re.search(r'[\s\\\x00-\x1f\x7f]|%(?![a-fA-F0-9]{2})', url)
            or not url.isascii() or not url.startswith('https://')):
        return False
    u = urlsplit(url)
    if (u.scheme != 'https' or u.port not in (None, 443) or u.username is not None
            or not (u.hostname == HOST or download and u.hostname in DOWNLOADS)):
        return False
    path = unquote(u.path)
    if '\\' in path or '..' in path.split('/') or re.search(r'[\x00-\x1f\x7f]', path):
        return False
    if u.hostname == HOST:
        parts = path.split('/')
        if (parts[1:2] != ['hector-geek'] or len(parts) > 2 and parts[2] != 'HecLoop' and parts[2:] != ['']
                or u.query):
            return False
    return public_host(u.hostname)


def request(url, method):
    headers = {'User-Agent': 'HecLoop-link-check'}
    api = method == 'API'
    if api:
        # Only the fixed release endpoints receive the read-only Actions token.
        if url != LATEST and not re.fullmatch(re.escape(API) + r'[1-9]\d*', url):
            raise ValueError('invalid API endpoint')
        headers['Cache-Control'] = 'no-cache'
        if os.getenv('GITHUB_ACTIONS') == 'true' and os.getenv('GH_TOKEN'):
            headers['Authorization'] = 'Bearer ' + os.environ['GH_TOKEN']
    elif method == 'GET':
        headers['Range'] = 'bytes=0-65535'
    req = Request(url, method='GET' if api else method, headers=headers)
    try:
        response = build_opener(StopRedirect).open(req, timeout=8)
    except HTTPError as exc:
        response = exc
    with response:
        data = b''
        if response.status == 200 and api:
            data = response.read(MAX_JSON + 1)
        elif method == 'GET' and response.headers.get_content_type() == 'text/html':
            data = response.read(65536)
        return response.status, response.headers, data


def delay(headers, attempt):
    value = headers.get('Retry-After', '')
    try:
        seconds = (int(value) if value.isdigit() else
                   math.ceil(parsedate_to_datetime(value).timestamp() - time.time()))
    except (ValueError, TypeError, OverflowError):
        seconds = 0
    return max(2 ** attempt, seconds)


@dataclass(frozen=True)
class Result:
    reason: str
    retries: int = 0
    redirects: int = 0

    @property
    def level(self):
        if self.reason == 'OK':
            return 'SUCCESS'
        if self.reason in ('broken', 'HTTP 404', 'HTTP 410', 'invalid URL', 'redirect loop',
                           'too many redirects', 'disallowed destination', 'missing redirect',
                           'unexpected redirect', 'incorrect release URL', 'missing official asset',
                           'release verification incomplete', 'unexpected release entry',
                           'published release text differs', 'expected Stable release missing',
                           'unexpected Latest release'):
            return 'FAILURE'
        return 'WARNING'


class Session:
    def __init__(self):
        self.cache = {}
        self.deadline = time.monotonic() + 450
        self.html = set()

    def fetch(self, url, download=False, api=False):
        # Reuse redirect targets and pages with multiple fragments. Check the
        # destination in the context of each link, even on a cache hit.
        for attempt in range(3):
            if time.monotonic() + 8 >= self.deadline:
                return Result('time budget exhausted', attempt), None
            headers = {}
            try:
                if not (public_host('api.github.com') if api else allowed(url, download)):
                    return Result('disallowed destination', attempt), None
                if not api and url in self.cache:
                    return self.cache[url]
                method = 'API' if api else 'GET' if url in self.html else 'HEAD'
                response = request(url, method)
                if method == 'HEAD' and response[0] in (405, 501):
                    response = request(url, 'GET')
                code, headers, _ = response
                if 200 <= code < 300 or code in REDIRECT:
                    result = Result('OK', attempt), response
                    break
                reason = f'HTTP {code}'
                if code == 403 and headers.get('X-RateLimit-Remaining') == '0':
                    reason = 'API limit'
                if code not in (403, 408, 429) and not 500 <= code < 600:
                    result = Result(reason, attempt), None
                    break
            except (OSError, URLError, HTTPException) as exc:
                cause = getattr(exc, 'reason', exc)
                reason = ('DNS unavailable' if isinstance(cause, socket.gaierror)
                          else 'timeout' if isinstance(cause, TimeoutError) else 'network error')
            except (ValueError, UnicodeError):
                return Result('invalid URL', attempt), None
            pause = delay(headers, attempt)
            if attempt == 2 or pause > min(30, self.deadline - time.monotonic() - 8):
                result = Result(reason, attempt), None
                break
            time.sleep(pause)
        if not api:
            self.cache[url] = result
        return result

    def probe(self, link):
        seen = set()
        retries = 0
        try:
            url, fragment = urldefrag(link)
            download = '/download/' in urlsplit(url).path
            if fragment and not download:
                self.html.add(url)
            for hop in range(MAX_REDIRECTS + 1):
                if url in seen:
                    return Result('redirect loop', retries, hop)
                seen.add(url)
                result, response = self.fetch(url, download and hop > 0)
                retries += result.retries
                if response is None:
                    return Result(result.reason, retries, hop)
                code, headers, data = response
                if code not in REDIRECT:
                    if fragment and ('id="' + unquote(fragment) + '"').encode() not in data:
                        return Result('unconfirmed anchor', retries, hop)
                    return Result('OK', retries, hop)
                if not headers.get('Location'):
                    return Result('missing redirect', retries, hop)
                dest = urldefrag(urljoin(url, headers['Location'])).url
                if dest in seen:
                    return Result('redirect loop', retries, hop + 1)
                if download and dest.startswith(REPO + '/'):
                    filename = re.escape(urlsplit(link).path.rsplit('/', 1)[-1])
                    if not re.fullmatch(re.escape(REPO) + '/releases/download/' + TAG + '/' + filename, dest):
                        return Result('unexpected redirect', retries, hop + 1)
                if not download and not (url == REPO + '/releases/latest'
                                         and re.fullmatch(re.escape(REPO) + '/releases/tag/' + TAG, dest)):
                    return Result('unexpected redirect', retries, hop + 1)
                url = dest
            return Result('too many redirects', retries, MAX_REDIRECTS + 1)
        except ValueError:
            return Result('invalid URL', retries)


def probe(link):
    """Keep the original single-link API for local callers."""
    result = Session().probe(link)
    return {'HTTP 404': 'broken', 'HTTP 410': 'broken',
            'timeout': 'network error'}.get(result.reason, result.reason)


def collect(sources, name, text):
    for line, contents in enumerate(text.splitlines(), 1):
        for url in LINK.findall(contents):
            sources[url.rstrip('.,;')].add(f'{name}:{line}')


def release_data(session, endpoint):
    result, response = session.fetch(endpoint, api=True)
    if not response:
        return None, result
    code, _, data = response
    if code in REDIRECT:
        return None, Result('unexpected redirect')
    try:
        if code == 200 and len(data) <= MAX_JSON:
            return json.loads(data), None
    except (ValueError, RecursionError):
        pass
    return None, Result('invalid or incomplete response')


def release_snapshot(session):
    releases = []
    invalid = Result('invalid or incomplete response')
    for page in range(1, 51):
        batch, error = release_data(session, API + str(page))
        if error:
            return releases, '', error
        if not isinstance(batch, list) or not all(
                isinstance(r, dict) and isinstance(r.get('draft'), bool) for r in batch):
            return releases, '', invalid
        releases.extend(r for r in batch if r.get('draft') is False)
        if len(batch) < PAGE_SIZE:
            break
    else:
        return releases, '', Result('pagination limit')

    # GitHub's Latest designation is independent of the order of the pages.
    latest, error = release_data(session, LATEST)
    if error:
        return releases, '', error
    if (not isinstance(latest, dict) or latest.get('draft') is not False
            or latest.get('prerelease') is not False or not valid_tag(latest.get('tag_name'))):
        return releases, '', invalid
    return releases, latest['tag_name'], None


def valid_tag(tag):
    return isinstance(tag, str) and re.fullmatch(TAG, tag, re.ASCII) is not None


def published_notes(session, sources, issues, expected):
    # A just-published release may appear in the two API responses at different times.
    # Transport failures already have their own retry budget in Session.fetch.
    delays = (2, 5, 10)
    for attempt in range(len(delays) + 1):
        releases, latest, error = release_snapshot(session)
        found = any(r.get('tag_name') == expected and r.get('prerelease') is False
                    for r in releases)
        if not expected or (found and latest == expected) or attempt == len(delays):
            break
        if error and error.reason != 'HTTP 404':
            break
        pause = delays[attempt]
        if time.monotonic() + pause + 8 >= session.deadline:
            break
        print(f'Waiting for GitHub to list {expected} as Latest. Retrying in {pause} seconds.')
        time.sleep(pause)

    if error:
        issues.append(('GitHub Releases API', error))
        if expected:
            issues.append((expected, Result('release verification incomplete')))
    elif expected and (not found or latest != expected):
        reason = 'expected Stable release missing' if not found else 'unexpected Latest release'
        issues.append((expected, Result(reason, attempt)))
    elif not releases:
        issues.append(('GitHub Releases API', Result('no published releases returned')))

    checked = set()
    for r in releases:
        tag = r.get('tag_name')
        valid = valid_tag(tag)
        name = 'Release ' + tag if valid else 'Unrecognized release'
        body = r.get('body') if isinstance(r.get('body'), str) else ''
        # Always scan the live text, even if the source is absent or differs.
        collect(sources, name, body)
        if not valid:
            issues.append((name, Result('incorrect release URL')))
            continue
        url = REPO + '/releases/tag/' + tag
        sources[url].add(name)
        if tag[1:] in INTERMEDIATE_BUILDS or tag in checked:
            issues.append((name, Result('unexpected release entry')))
            continue
        checked.add(tag)
        if r.get('html_url') != url:
            issues.append((name, Result('incorrect release URL')))
        path = ROOT / 'docs/releases' / (tag[1:] + '.md')
        try:
            verify_published({**r, 'body': body}, path)
        except (ValueError, OSError, KeyError):
            reason = 'published release text differs' if expected else 'release text differs'
            issues.append((f'{url} vs docs/releases/{path.name}', Result(reason)))
        required = ({'TenKeyClicker.exe', 'SHA256.txt'} if tag == 'v3.0.1' else
                    {'HecLoop.exe', 'SHA256.txt', 'update.json', 'update.json.sig'})
        assets = r['assets'] if isinstance(r.get('assets'), list) else []
        uploaded = [a['name'] for a in assets if isinstance(a, dict)
                    and a.get('state') == 'uploaded' and isinstance(a.get('name'), str)]
        if any(uploaded.count(asset) != 1 for asset in required):
            issues.append((url, Result('missing official asset')))
    return checked, latest


def report(documents, releases, sources, results, issues, expected, latest):
    problems = list(issues)
    for link, r in results.items():
        if r.level == 'SUCCESS':
            continue
        base = re.split(r'[?#]', link, maxsplit=1)[0]
        safe = base if PUBLIC.fullmatch(base) else '[redacted URL]'
        problems.append((safe + ' · ' + ', '.join(sorted(sources[link])), r))
    verified = sum(r.level == 'SUCCESS' for r in results.values())
    failures = sum(r.level == 'FAILURE' for _, r in problems)
    warnings = len(problems) - failures
    unconfirmed = sum(r.level == 'WARNING' for r in results.values())
    broken = sum(r.level == 'FAILURE' for r in results.values())
    lines = ['## External Links', '', f'- Expected release: {expected or "Not specified"}',
             f'- Latest published release: {latest or "Unconfirmed"}',
             f'- Documents checked: {documents}', f'- Published releases checked: {len(releases)}',
             f'- Unique URLs: {len(results)}', f'- Verified URLs: {verified}',
             f'- Warnings: {warnings}', f'- Broken links: {broken}', f'- Release errors: {failures - broken}',
             f'- Redirects: {sum(r.redirects for r in results.values())}',
             f'- Unconfirmed links: {unconfirmed}']
    if releases:
        lines.append('- Checked tags: ' + ', '.join(sorted(releases)))
    if not verified or any(src == 'GitHub Releases API' for src, _ in issues):
        lines.append('- INCOMPLETE: not all sources could be checked.')
        print('::warning::Incomplete external link check')
    for source, r in problems:
        retry = f'still failing after {r.retries} retries' if r.retries else 'no retry'
        msg = f'{r.level} · {source} · {r.reason} · {retry}'
        print(('::error::' if r.level == 'FAILURE' else '::warning::') + msg)
        lines.append('- ' + msg)
    summary = '\n'.join(lines)
    print(summary)
    if os.getenv('GITHUB_STEP_SUMMARY'):
        with open(os.environ['GITHUB_STEP_SUMMARY'], 'a', encoding='utf8') as out:
            print(summary, file=out)
    if failures:
        raise ValueError('Review the release and link check summary')


def pending_heading(documents, version, latest, releases):
    if not valid_tag('v' + version) or version in INTERMEDIATE_BUILDS:
        return None
    versions = {m[1] for path in documents
                if (m := re.fullmatch(r'docs/releases/(\d+\.\d+\.\d+)\.md', str(path)))
                and valid_tag('v' + m[1]) and m[1] not in INTERMEDIATE_BUILDS}
    ordered = sorted(versions, key=version_key, reverse=True)
    if (len(ordered) < 2 or ordered[0] != version or latest != 'v' + ordered[1]
            or releases != {'v' + v for v in ordered[1:]}):
        return None
    for line, heading in enumerate(documents.get('CHANGELOG.md', '').splitlines(), 1):
        if heading.startswith('## '):
            if heading == '## ' + release_link(version):
                return f'CHANGELOG.md:{line}'
            break
    return None


def check(documents, published=False, expected='', pending=''):
    if expected and (not published or not valid_tag(expected) or expected[1:] in INTERMEDIATE_BUILDS):
        raise ValueError('Invalid expected Stable release')
    session = Session()
    sources = defaultdict(set)
    issues = []
    named = documents if isinstance(documents, dict) else dict(enumerate(documents, 1))
    for name, text in named.items():
        collect(sources, name, text)
    releases, latest = set(), ''
    if published:
        releases, latest = published_notes(session, sources, issues, expected)
        if expected and not any(name == 'GitHub Releases API' for name, _ in issues):
            # A successful API response can still omit a historical release.
            for path in named:
                source = re.fullmatch(r'docs/releases/(\d+\.\d+\.\d+)\.md', str(path))
                if source and source[1] not in INTERMEDIATE_BUILDS:
                    tag = 'v' + source[1]
                    if tag not in releases and tag != expected:
                        issues.append((tag, Result('expected Stable release missing')))
    for link in sources:
        if '#' in link and '/download/' not in link:
            session.html.add(link.split('#', 1)[0])
    results = {url: session.probe(url) for url in sorted(sources)}
    # Never excuse a broken URL also referenced outside the upcoming heading.
    if pending and published and not expected and not issues:
        url = REPO + '/releases/tag/v' + pending
        if (url in results and results[url].reason == 'HTTP 404' and not results[url].redirects
                and sources[url] == {pending_heading(named, pending, latest, releases)}):
            results[url] = Result('pending publication')
    report(len(named), releases, sources, results, issues, expected, latest)
    return {url: r.reason for url, r in results.items()}
