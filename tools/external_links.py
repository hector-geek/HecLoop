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

from release_preflight import ROOT, verify_published

HOST = 'github.com'
DOWNLOADS = {'release-assets.githubusercontent.com', 'objects.githubusercontent.com',
             'github-releases.githubusercontent.com'}
REPO = 'https://github.com/hector-geek/HecLoop'
API = 'https://api.github.com/repos/hector-geek/HecLoop/releases?per_page=20&page='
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
        # Only this fixed, paginated endpoint receives the read-only Actions token.
        if not re.fullmatch(re.escape(API) + r'[1-9]\d*', url):
            raise ValueError('invalid API endpoint')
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
                           'unexpected redirect', 'incorrect release URL', 'missing official asset'):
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
                if url in self.cache:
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


def published_notes(session, sources, issues):
    count = 0
    for page in range(1, 51):
        result, response = session.fetch(API + str(page), api=True)
        if not response:
            issues.append(('GitHub Releases API', result))
            return count
        code, _, data = response
        if code in REDIRECT:
            issues.append(('GitHub Releases API', Result('unexpected redirect')))
            return count
        try:
            if code != 200 or len(data) > MAX_JSON:
                raise ValueError()
            releases = json.loads(data)
            if not isinstance(releases, list) or not all(isinstance(r, dict) for r in releases):
                raise ValueError()
        except (ValueError, RecursionError):
            issues.append(('GitHub Releases API', Result('invalid or incomplete response')))
            return count
        for r in releases:
            if r.get('draft') is not False:
                continue
            count += 1
            tag = r.get('tag_name', '')
            valid = isinstance(tag, str) and re.fullmatch(TAG, tag)
            name = 'Release ' + tag if valid else 'Unrecognized release'
            body = r.get('body') or ''
            # Always scan the live text, even if the source is absent or differs.
            collect(sources, name, body)
            if not valid:
                issues.append((name, Result('incorrect release URL')))
                continue
            url = REPO + '/releases/tag/' + tag
            sources[url].add(name)
            if r.get('html_url') != url:
                issues.append((name, Result('incorrect release URL')))
            path = ROOT / 'docs/releases' / (tag[1:] + '.md')
            try:
                verify_published({**r, 'body': body}, path)
            except (ValueError, OSError, KeyError):
                issues.append((f'{url} vs docs/releases/{path.name}', Result('release text differs')))
            required = ({'TenKeyClicker.exe', 'SHA256.txt'} if tag == 'v3.0.1' else
                        {'HecLoop.exe', 'SHA256.txt', 'update.json', 'update.json.sig'})
            if 'assets' in r and not required <= {a['name'] for a in r['assets'] if a['state'] == 'uploaded'}:
                issues.append((url, Result('missing official asset')))
        if len(releases) < 20:
            if not count:
                issues.append(('GitHub Releases API', Result('no published releases returned')))
            return count
    issues.append(('GitHub Releases API', Result('pagination limit')))
    return count


def report(documents, releases, sources, results, issues):
    problems = list(issues)
    for link, r in results.items():
        if r.level == 'SUCCESS':
            continue
        base = re.split(r'[?#]', link, 1)[0]
        safe = base if PUBLIC.fullmatch(base) else '[redacted URL]'
        problems.append((safe + ' · ' + ', '.join(sorted(sources[link])), r))
    verified = sum(r.level == 'SUCCESS' for r in results.values())
    failures = sum(r.level == 'FAILURE' for _, r in problems)
    warnings = len(problems) - failures
    unconfirmed = sum(r.level == 'WARNING' for r in results.values())
    lines = ['## External Links', '', f'- Documents checked: {documents}',
             f'- Published releases checked: {releases}', f'- Unique URLs: {len(results)}',
             f'- Verified: {verified}', f'- Warnings: {warnings}', f'- Broken links: {failures}',
             f'- Redirects: {sum(r.redirects for r in results.values())}',
             f'- Unconfirmed links: {unconfirmed}']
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
        raise ValueError('Review external documentation links')


def check(documents, published=False):
    session = Session()
    sources = defaultdict(set)
    issues = []
    named = documents if isinstance(documents, dict) else dict(enumerate(documents, 1))
    for name, text in named.items():
        collect(sources, name, text)
    releases = published_notes(session, sources, issues) if published else 0
    for link in sources:
        if '#' in link and '/download/' not in link:
            session.html.add(link.split('#', 1)[0])
    results = {url: session.probe(url) for url in sorted(sources)}
    report(len(named), releases, sources, results, issues)
    return {url: r.reason for url, r in results.items()}
