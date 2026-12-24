"""Optional public-documentation checks. No credentials or release writes."""
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import urljoin, urlsplit, urldefrag, unquote
from urllib.request import Request, build_opener, HTTPRedirectHandler
from urllib.error import HTTPError, URLError
import ipaddress
import re
import socket

# Only the project and GitHub's download hosts are used in our documents.
HOST = 'github.com'
DOWNLOADS = {'release-assets.githubusercontent.com', 'objects.githubusercontent.com',
             'github-releases.githubusercontent.com'}


class StopRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def allowed(url, download=False):
    u = urlsplit(url)
    if (u.scheme != 'https' or u.port not in (None, 443) or u.username is not None
            or not (u.hostname == HOST or download and u.hostname in DOWNLOADS)):
        return False
    if u.hostname == HOST:
        parts = unquote(u.path).split('/')
        if (parts[1:2] != ['hector-geek'] or len(parts) > 2 and parts[2] not in ('', 'HecLoop')
                or '..' in parts or '\\' in u.path or u.query):
            return False
    addresses = socket.getaddrinfo(u.hostname, 443, type=socket.SOCK_STREAM)
    return bool(addresses) and all(ipaddress.ip_address(a[4][0]).is_global for a in addresses)


def request(url, method):
    req = Request(url, method=method, headers={'User-Agent': 'HecLoop-link-check',
                                              'Range': 'bytes=0-65535'} if method == 'GET' else {})
    try:
        response = build_opener(StopRedirect).open(req, timeout=8)
    except HTTPError as exc:
        response = exc
    with response:
        html = response.headers.get_content_type() == 'text/html'
        data = response.read(65536) if method == 'GET' and html else b''
        return response.status, response.headers, data


def probe(link):
    url, fragment = urldefrag(link)
    seen = set()
    download = '/download/' in urlsplit(url).path
    try:
        for _ in range(6):
            if url in seen:
                return 'redirect loop'
            if not allowed(url, download and bool(seen)):
                return 'disallowed destination'
            seen.add(url)
            code, headers, data = request(url, 'HEAD')
            if code in (405, 501) or (fragment and 200 <= code < 300 and not download):
                code, headers, data = request(url, 'GET')
            if code in (301, 302, 303, 307, 308):
                if not headers.get('Location'):
                    return 'missing redirect'
                dest = urljoin(url, headers['Location'])
                if not download and not (url.endswith('/releases/latest') and
                                         dest.startswith(url[:-6] + 'tag/v')):
                    return 'unexpected redirect'
                url = dest
                continue
            if code in (404, 410):
                return 'broken'
            if code == 403 and headers.get('X-RateLimit-Remaining') == '0':
                return 'API limit'
            if not 200 <= code < 300:
                return f'HTTP {code}'
            if fragment and ('id="' + unquote(fragment) + '"').encode() not in data:
                return 'unconfirmed anchor'
            return 'OK'
        return 'too many redirects'
    except (OSError, URLError) as exc:
        return 'DNS unavailable' if isinstance(getattr(exc, 'reason', exc), socket.gaierror) else 'network error'
    except (ValueError, UnicodeError):
        return 'invalid URL'


def check(documents):
    # Published notes are checked against these same Markdown sources at release time.
    urls = sorted({url.rstrip('.,;') for doc in documents for url in
                   re.findall(r'https?://[^\s<>"`\])]+', doc)})
    with ThreadPoolExecutor(max_workers=3) as pool:
        results = list(pool.map(probe, urls))
    for i, result in enumerate(results, 1):
        print(f'External link {i}/{len(urls)}: {result}')
    if any(r in {'broken', 'invalid URL', 'redirect loop', 'too many redirects',
                 'disallowed destination', 'missing redirect', 'unexpected redirect'} for r in results):
        raise ValueError('Review external documentation links')
    return dict(zip(urls, results))
