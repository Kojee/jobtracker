//! Faithful ports of the `urllib.parse` functions the Python scraper used (CPython 3.12): `urljoin`,
//! `urlsplit`/`urlunsplit`, `parse_qsl` and `urlencode`. The `url` crate normalises (trailing slash on bare
//! hosts, percent-encoding, lowercase hosts), which would change every link in the rendered text, so the
//! string-level Python behaviour is reproduced here instead.

const USES_RELATIVE: &[&str] = &[
    "", "ftp", "http", "gopher", "nntp", "imap", "wais", "file", "https", "shttp", "mms", "prospero", "rtsp", "rtsps",
    "rtspu", "sftp", "svn", "svn+ssh", "ws", "wss",
];
const USES_NETLOC: &[&str] = &[
    "",
    "ftp",
    "http",
    "gopher",
    "nntp",
    "telnet",
    "imap",
    "wais",
    "file",
    "mms",
    "https",
    "shttp",
    "snews",
    "prospero",
    "rtsp",
    "rtsps",
    "rtspu",
    "rsync",
    "svn",
    "svn+ssh",
    "sftp",
    "nfs",
    "git",
    "git+ssh",
    "ws",
    "wss",
    "itms-services",
];
const USES_PARAMS: &[&str] = &[
    "", "ftp", "hdl", "prospero", "http", "imap", "https", "shttp", "rtsp", "rtsps", "rtspu", "sip", "sips", "mms",
    "sftp", "tel",
];

/// `urlsplit` result: scheme, netloc, path, query, fragment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Split {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    pub query: String,
    pub fragment: String,
}

fn is_c0_or_space(c: char) -> bool {
    c <= ' '
}

fn is_scheme_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.'
}

/// `urllib.parse.urlsplit`. Returns `None` where Python raises (unbalanced IPv6 brackets).
pub fn urlsplit(url: &str, default_scheme: &str) -> Option<Split> {
    let mut url: String = url.trim_start_matches(is_c0_or_space).to_string();
    let mut scheme: String = default_scheme.trim_matches(is_c0_or_space).to_string();
    url.retain(|c| !matches!(c, '\t' | '\r' | '\n'));
    scheme.retain(|c| !matches!(c, '\t' | '\r' | '\n'));
    let mut netloc = String::new();
    let mut query = String::new();
    let mut fragment = String::new();
    if let Some(i) = url.find(':') {
        let first = url.chars().next();
        if i > 0 && first.is_some_and(|c| c.is_ascii_alphabetic()) && url[..i].chars().all(is_scheme_char) {
            scheme = url[..i].to_lowercase();
            url = url[i + 1..].to_string();
        }
    }
    if url.starts_with("//") {
        let rest = &url[2..];
        let delim = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        netloc = rest[..delim].to_string();
        url = rest[delim..].to_string();
        if netloc.contains('[') != netloc.contains(']') {
            return None;
        }
    }
    if let Some(i) = url.find('#') {
        fragment = url[i + 1..].to_string();
        url.truncate(i);
    }
    if let Some(i) = url.find('?') {
        query = url[i + 1..].to_string();
        url.truncate(i);
    }
    Some(Split {
        scheme,
        netloc,
        path: url,
        query,
        fragment,
    })
}

/// `urllib.parse.urlunsplit` (3.12).
pub fn urlunsplit(s: &Split) -> String {
    let mut url = s.path.clone();
    if !s.netloc.is_empty() {
        if !url.is_empty() && !url.starts_with('/') {
            url = format!("/{url}");
        }
        url = format!("//{}{url}", s.netloc);
    } else if url.starts_with("//")
        || (!s.scheme.is_empty()
            && USES_NETLOC.contains(&s.scheme.as_str())
            && (url.is_empty() || url.starts_with('/')))
    {
        url = format!("//{url}");
    }
    if !s.scheme.is_empty() {
        url = format!("{}:{url}", s.scheme);
    }
    if !s.query.is_empty() {
        url = format!("{url}?{}", s.query);
    }
    if !s.fragment.is_empty() {
        url = format!("{url}#{}", s.fragment);
    }
    url
}

/// `urlparse`: like `urlsplit` but with `;params` split off the last path segment.
fn urlparse(url: &str, default_scheme: &str) -> Option<(Split, String)> {
    let mut s = urlsplit(url, default_scheme)?;
    let mut params = String::new();
    if USES_PARAMS.contains(&s.scheme.as_str()) && s.path.contains(';') {
        let i = match s.path.rfind('/') {
            Some(slash) => s.path[slash..].find(';').map(|j| slash + j),
            None => s.path.find(';'),
        };
        if let Some(i) = i {
            params = s.path[i + 1..].to_string();
            s.path.truncate(i);
        }
    }
    Some((s, params))
}

fn urlunparse(s: &Split, params: &str) -> String {
    if params.is_empty() {
        return urlunsplit(s);
    }
    let mut s = s.clone();
    s.path = format!("{};{params}", s.path);
    urlunsplit(&s)
}

/// `urllib.parse.urljoin(base, url)`. Where Python would raise (malformed IPv6 netloc) the reference is
/// returned unchanged.
pub fn urljoin(base: &str, url: &str) -> String {
    if base.is_empty() {
        return url.to_string();
    }
    if url.is_empty() {
        return base.to_string();
    }
    let Some((b, bparams)) = urlparse(base, "") else {
        return url.to_string();
    };
    let Some((mut u, mut params)) = urlparse(url, &b.scheme) else {
        return url.to_string();
    };
    if u.scheme != b.scheme || !USES_RELATIVE.contains(&u.scheme.as_str()) {
        return url.to_string();
    }
    if USES_NETLOC.contains(&u.scheme.as_str()) {
        if !u.netloc.is_empty() {
            return urlunparse(&u, &params);
        }
        u.netloc = b.netloc.clone();
    }
    if u.path.is_empty() && params.is_empty() {
        u.path = b.path.clone();
        params = bparams;
        if u.query.is_empty() {
            u.query = b.query.clone();
        }
        return urlunparse(&u, &params);
    }
    let mut base_parts: Vec<&str> = b.path.split('/').collect();
    if base_parts.last().is_some_and(|p| !p.is_empty()) {
        base_parts.pop();
    }
    let segments: Vec<&str> = if u.path.starts_with('/') {
        u.path.split('/').collect()
    } else {
        let mut segs: Vec<&str> = base_parts;
        segs.extend(u.path.split('/'));
        if segs.len() > 2 {
            let last = segs.len() - 1;
            let middle: Vec<&str> = segs[1..last].iter().copied().filter(|s| !s.is_empty()).collect();
            let mut out = vec![segs[0]];
            out.extend(middle);
            out.push(segs[last]);
            out
        } else {
            segs
        }
    };
    let mut resolved: Vec<&str> = Vec::new();
    for seg in &segments {
        match *seg {
            ".." => {
                resolved.pop();
            }
            "." => {}
            s => resolved.push(s),
        }
    }
    if matches!(segments.last(), Some(&".") | Some(&"..")) {
        resolved.push("");
    }
    let joined = resolved.join("/");
    u.path = if joined.is_empty() { "/".to_string() } else { joined };
    urlunparse(&u, &params)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// `urllib.parse.unquote` (UTF-8, errors="replace").
pub fn unquote(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `urllib.parse.parse_qsl(qs, keep_blank_values=True)`.
pub fn parse_qsl(qs: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for piece in qs.split('&') {
        if piece.is_empty() {
            continue;
        }
        let (k, v) = piece.split_once('=').unwrap_or((piece, ""));
        out.push((unquote(&k.replace('+', " ")), unquote(&v.replace('+', " "))));
    }
    out
}

/// `urllib.parse.quote(s, safe)`: UTF-8 bytes, unreserved characters and `safe` kept, the rest `%XX`.
pub fn quote(s: &str, safe: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        let c = b as char;
        if b.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '~') || (b.is_ascii() && safe.contains(c)) {
            out.push(c);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `urllib.parse.quote_plus(s)` (safe=""): spaces become `+`.
pub fn quote_plus(s: &str) -> String {
    if !s.contains(' ') {
        return quote(s, "");
    }
    quote(s, " ").replace(' ', "+")
}

/// `urllib.parse.urlencode(pairs)` with the default `quote_plus`.
pub fn urlencode_plus(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", quote_plus(k), quote_plus(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `urllib.parse.urlencode(pairs, safe=safe, quote_via=quote)`.
pub fn urlencode_quote(pairs: &[(String, String)], safe: &str) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", quote(k, safe), quote(v, safe)))
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urljoin_matches_python() {
        let cases = [
            ("https://a.com/x/y", "z", "https://a.com/x/z"),
            ("https://a.com/x/y/", "z", "https://a.com/x/y/z"),
            ("https://a.com/x/y", "/z", "https://a.com/z"),
            ("https://a.com/x/y", "../z", "https://a.com/z"),
            ("https://a.com/careers", "../index.html", "https://a.com/index.html"),
            ("https://a.com/x", "https://www.b.it", "https://www.b.it"),
            ("https://a.com/x?q=1", "?p=2", "https://a.com/x?p=2"),
            ("https://a.com/x?q=1", "#top", "https://a.com/x?q=1#top"),
            ("https://a.com/x", "//cdn.b.com/p", "https://cdn.b.com/p"),
            ("https://a.com/x", "tel:+39", "tel:+39"),
            ("https://a.com/a/b", ".", "https://a.com/a/"),
            ("https://a.com/a/b", "..", "https://a.com/"),
            ("https://a.com/a;p/b;q", "c", "https://a.com/a;p/c"),
            ("https://a.com/x", "  /y z", "https://a.com/y z"),
            ("", "rel", "rel"),
            ("https://a.com/x", "HTTPS://B.com", "https://B.com"),
            ("https://a.com", "x", "https://a.com/x"),
            ("https://a.com/x#frag", "", "https://a.com/x#frag"),
        ];
        for (base, url, want) in cases {
            assert_eq!(urljoin(base, url), want, "{base} + {url}");
        }
    }

    #[test]
    fn query_helpers() {
        assert_eq!(
            parse_qsl("a=1&b=&c&&d=x+y%20z"),
            vec![
                ("a".into(), "1".into()),
                ("b".into(), "".into()),
                ("c".into(), "".into()),
                ("d".into(), "x y z".into())
            ]
        );
        assert_eq!(quote("United Kingdom/{page}", "{}"), "United%20Kingdom%2F{page}");
        assert_eq!(quote_plus("a b*~"), "a+b%2A~");
    }
}
