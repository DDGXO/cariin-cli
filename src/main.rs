mod json;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;

use json::JsonVal;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Default)]
struct Item {
    kind: String,
    label: String,
    href: String,
    name: String,
    value: String,
    input_type: String,
    form_action: String,
    form_method: String,
    attrs: String,
}

#[derive(Default)]
struct Session {
    url: String,
    title: String,
    items: Vec<Item>,
    history: Vec<String>,
    pos: usize,
    fills: Vec<(usize, String)>,
}

#[derive(Clone)]
struct Opts {
    headless: bool,
    json: bool,
    ua: String,
    session: String,
    headers: Vec<String>,
    proxy: String,
    retry: u32,
    allowed_domains: Vec<String>,
    max_output: usize,
    compact: bool,
    cursor: Option<bool>,
    trusted: bool,
}

fn cursor_env() -> bool {
    matches!(
        std::env::var("CARIIN_AGENT_CURSOR").ok().as_deref(),
        Some("1") | Some("true") | Some("yes") | Some("on")
    )
}

fn gui_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("CARIIN_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local/share/cariin")
}

fn cli_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("CARIIN_CLI_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local/share/cariin-cli")
}

fn print_help() {
    println!(
        "cariin-cli {VERSION} - agent CLI for Cariin\n\n\
Usage: cariin-cli [global flags] <command> [args]\n\n\
Without --headless, GUI commands go to the running Cariin window when\n\
it is up, and fall back to headless mode when it is not. Headless mode\n\
needs no display and no JavaScript engine.\n\n\
Global flags (before the command):\n  \
--headless            force headless mode\n  \
--json                JSON output where supported\n  \
--ua <agent>          user agent (or env CARIIN_CLI_UA)\n  \
--session <name>      isolated session state and cookies\n  \
--header 'Name: value'  extra request header, repeatable\n  \
--proxy <url>         HTTP or SOCKS proxy URL\n  \
--retry <n>           retry transient fetch failures n times\n  \
--allowed-domains a,b only navigate to these domains (subdomains ok)\n  \
--max-output <chars>  truncate stdout to at most this many chars\n  \
--compact             dedupe lines, drop short nav boilerplate,\n                        collapse whitespace (read/page/text)\n  \
--cursor              show the amber Agent cursor gliding to the\n                        click target (GUI only). Off by default:\n                        clicks fire immediately, no glide delay.\n                        Also click --cursor <ref>, or env\n                        CARIIN_AGENT_CURSOR=1. --no-cursor: off.\n\n\
Browse:\n  \
ping                  check GUI or headless mode\n  \
open <url|query>      open a page, print items with refs\n  \
open --agent <url>    open in agent mode in the GUI window\n                        (headless: normal open)\n  \
page | snapshot [-i] [-c]  items of the current page\n                        -i/--interactive: links, buttons, inputs only\n                        -c/--compact: drop short structural text\n  \
click [--cursor] [--trusted] <ref>\n                        click a ref like @p3. GUI clicks send a\n                        real native mouse event by default\n                        (trusted, event.isTrusted true), so\n                        strict players accept them (ad Skip).\n                        --no-trusted: plain DOM click instead.\n                        Agent cursor off unless --cursor given\n  \
back | forward        move through session history\n  \
reload                fetch the current page again\n  \
history               list session history\n  \
tabs                  list tabs (GUI) or current page (headless)\n  \
kill | stop | close   end the headless session and clear its state\n\n\
Read:\n  \
text                  readable text of the current page\n  \
read [url|file] [--outline] [--compact]\n                        agent-friendly read: markdown when the site\n                        offers it (Accept, .md, llms.txt), else text;\n                        PDF urls and local PDF files are extracted\n                        with pdftotext when present, else a fallback\n  \
markdown [url]        current page (or url) as markdown\n  \
readable [url]        main article text, boilerplate stripped\n  \
outline [url]         heading outline\n  \
get text|value|count <ref>   one field of one item\n  \
get attr <name> <ref>        one attribute of one item\n  \
links                 links only, with refs\n  \
images                images with alt text\n  \
meta                  title, description, Open Graph, canonical\n  \
find <words>          lines of page text matching the words\n  \
table [--csv|--json]  tables as pipe rows, CSV, or JSON\n  \
feed [url]            discover RSS/Atom/JSON feeds\n  \
sitemap <domain|url>  list URLs from sitemap.xml\n  \
stats                 word, link, image counts and page size\n  \
headers <url>         response status and headers\n  \
timing <url>          DNS/connect/TLS/TTFB/total timing breakdown\n  \
search <query>        web search, results as clickable refs\n  \
monitor <url|file> [--interval S] [--count N] [--timeout S]\n                        fetch periodically (default every 10s, 6\n                        checks), print one JSON line per check with\n                        changed true/false and a diff sample; exits\n                        0 on change or when the count is exhausted\n\n\
Act:\n  \
eval <js>             run JavaScript in the GUI page, print JSON result\n  \
screenshot [path]     save a PNG of the GUI page (default screenshot.png)\n  \
watch [url] [--frames N] [--interval secs] [--out folder]\n                        watch a video: play it in the GUI, save PNG\n                        frames at an interval, pull the caption\n                        transcript; no url watches the active page\n  \
fill <ref> <text>     fill a form input ref\n  \
submit [ref]          submit the filled form (GET or POST)\n  \
save <file>           save page HTML\n  \
save-text <file>      save readable text\n  \
record [--seconds N] [--interval S] [--out file.mp4|file.gif]\n                        capture GUI screenshots at an interval and\n                        combine them with ffmpeg when present;\n                        without ffmpeg the frame folder is left and\n                        the JSON output says so. Needs the GUI.\n  \
download <ref|url> [file]\n                        prints size and sha256; scans with clamscan\n                        when present, else says the scan was skipped\n  \
vault set <name> <username>\n                        store a password (from env\n                        CARIIN_VAULT_PASSWORD or stdin) encrypted in\n                        ~/.dgxo/cariin/vault.json, keyed by the local\n                        vault.key file (obfuscation-grade, see skills)\n  \
vault list            names and usernames only, never passwords\n  \
vault fill <name>     fill username/password on the active GUI page,\n                        or the headless session form fields\n  \
vault remove <name>   delete a vault entry\n  \
cookies list|clear    persistent cookie jar\n  \
bookmark add|list|open [n]\n  \
state save <file>     save session, page, and cookies to a file\n  \
state load <file>     restore a saved state file\n\n\
Agent:\n  \
batch \"cmd\" \"cmd\" ... run commands in order, stop on first error\n  \
assert text <words>   exit 1 unless page text contains the words\n  \
assert url <part>     exit 1 unless the current URL contains part\n  \
assert title <words>  exit 1 unless the title contains the words\n  \
wait --text <words> [--timeout <secs>] [--interval <secs>]\n                        reload until the text appears\n  \
wait --url <part> [--timeout <secs>]\n  \
doctor                diagnose curl, data dir, session, GUI socket\n  \
skills get core       usage instructions matched to this version\n  \
version               print version\n  \
help                  this help"
    );
}

fn gui_command(cmd: &str) -> Option<String> {
    let sock_path = gui_data_dir().join("agent.sock");
    let mut stream = UnixStream::connect(&sock_path).ok()?;
    writeln!(stream, "{cmd}").ok()?;
    stream.flush().ok()?;
    let mut resp = String::new();
    let mut reader = BufReader::new(&stream);
    reader.read_line(&mut resp).ok()?;
    let resp = resp.trim().to_string();
    if resp.is_empty() { None } else { Some(resp) }
}

fn gui_resp_ok(resp: &str) -> bool {
    json::parse(resp)
        .and_then(|v| v.as_obj().and_then(|o| o.get("ok").cloned()))
        .map(|v| matches!(v, JsonVal::Bool(true)))
        .unwrap_or(false)
}

fn print_gui_response(verb: &str, resp: &str, opts: &Opts) -> i32 {
    if opts.json {
        println!("{resp}");
        return 0;
    }
    if verb == "snapshot" || verb == "page" {
        let key = if verb == "snapshot" { "refs" } else { "items" };
        if let Some(val) = json::parse(resp) {
            if let Some(items) = val.as_obj().and_then(|o| o.get(key)).and_then(JsonVal::as_arr) {
                for item in items {
                    let Some(o) = item.as_obj() else { continue };
                    let r = o.get("ref").and_then(JsonVal::as_str).unwrap_or("");
                    let kind = o.get("kind").and_then(JsonVal::as_str).unwrap_or("");
                    let label = o.get("label").and_then(JsonVal::as_str).unwrap_or("");
                    let url = o
                        .get("url")
                        .and_then(JsonVal::as_str)
                        .or_else(|| o.get("href").and_then(JsonVal::as_str))
                        .unwrap_or("");
                    if url.is_empty() {
                        println!("{r} {kind} \"{label}\"");
                    } else {
                        println!("{r} {kind} \"{label}\" {url}");
                    }
                }
                return 0;
            }
        }
    }
    println!("{resp}");
    0
}

fn encode_query(q: &str) -> String {
    q.bytes()
        .map(|b| match b {
            b' ' => "+".to_string(),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn normalize_url(raw: &str) -> String {
    let t = raw.trim();
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("file://") {
        t.to_string()
    } else if t.contains('.') && !t.contains(' ') {
        format!("https://{t}")
    } else {
        format!("https://duckduckgo.com/?q={}", encode_query(t))
    }
}

fn cookie_jar() -> PathBuf {
    cli_data_dir().join("cookies.txt")
}

fn curl_base(opts: &Opts) -> Command {
    let dir = cli_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let jar = cookie_jar();
    let mut cmd = Command::new("curl");
    cmd.args(["-sSL", "--max-time", "25", "-A", &opts.ua, "--compressed"]);
    for header in &opts.headers {
        cmd.arg("-H").arg(header);
    }
    if !opts.proxy.is_empty() {
        cmd.arg("--proxy").arg(&opts.proxy);
    }
    if opts.retry > 0 {
        cmd.arg("--retry").arg(opts.retry.to_string());
        cmd.args(["--retry-delay", "1", "--retry-connrefused"]);
    }
    cmd.arg("-b").arg(&jar).arg("-c").arg(&jar);
    cmd
}

fn fetch(opts: &Opts, url: &str, post_data: Option<&str>) -> Result<(String, String), String> {
    let mut cmd = curl_base(opts);
    cmd.args(["-w", "\n__CARIIN_FINAL_URL__:%{url_effective}"]);
    if let Some(data) = post_data {
        cmd.args(["-d", data]);
    }
    cmd.arg(url);
    let out = cmd.output().map_err(|e| format!("curl failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "fetch failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let body = String::from_utf8_lossy(&out.stdout).to_string();
    if let Some(idx) = body.rfind("\n__CARIIN_FINAL_URL__:") {
        let final_url = body[idx + "\n__CARIIN_FINAL_URL__:".len()..].trim().to_string();
        Ok((body[..idx].to_string(), final_url))
    } else {
        Ok((body, url.to_string()))
    }
}

fn decode_entities(s: &str) -> String {
    let mut out = s
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&hellip;", "...")
        .replace("&mdash;", "-")
        .replace("&ndash;", "-")
        .replace("&rsquo;", "'")
        .replace("&lsquo;", "'")
        .replace("&rdquo;", "\"")
        .replace("&ldquo;", "\"");
    loop {
        let Some(start) = out.find("&#") else { break };
        let Some(rel_end) = out[start..].find(';') else { break };
        let num = &out[start + 2..start + rel_end];
        let ch = num
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .unwrap_or(' ');
        out.replace_range(start..start + rel_end + 1, &ch.to_string());
    }
    out
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn remove_blocks(html: &str, names: &[&str]) -> String {
    let mut out = html.to_string();
    for name in names {
        loop {
            let lower = out.to_lowercase();
            let start = [format!("<{name}>"), format!("<{name} "), format!("<{name}/")]
                .iter()
                .filter_map(|pat| lower.find(pat))
                .min();
            let Some(start) = start else { break };
            let close = format!("</{name}>");
            match lower[start..].find(&close) {
                Some(pos) => out.replace_range(start..start + pos + close.len(), " "),
                None => {
                    out.truncate(start);
                    break;
                }
            }
        }
    }
    out
}

fn readable_text(html: &str) -> String {
    let cleaned = remove_blocks(html, &["script", "style", "noscript", "svg", "head"]);
    let mut spaced = cleaned.clone();
    for tag in [
        "</p>", "</div>", "</li>", "</tr>", "</h1>", "</h2>", "</h3>", "</h4>", "<br>", "<br/>",
        "</section>", "</article>", "</header>", "</footer>",
    ] {
        spaced = spaced.replace(tag, "\u{1}");
        spaced = spaced.replace(&tag.to_uppercase(), "\u{1}");
    }
    let stripped = strip_tags(&spaced);
    let mut lines: Vec<String> = Vec::new();
    for chunk in stripped.split('\u{1}') {
        let line = chunk.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() && lines.last() != Some(&line) {
            lines.push(line);
        }
    }
    lines.join("\n")
}

fn attr(tag: &str, name: &str) -> String {
    let lower = tag.to_lowercase();
    let needle = format!("{name}=");
    let mut search_from = 0usize;
    loop {
        let Some(rel) = lower[search_from..].find(&needle) else {
            return String::new();
        };
        let start = search_from + rel;
        let before_ok = start == 0
            || matches!(lower.as_bytes()[start - 1], b' ' | b'\t' | b'\n' | b'<');
        if before_ok {
            let rest = tag[start + needle.len()..].trim_start();
            if let Some(q) = rest.chars().next() {
                if q == '"' || q == '\'' {
                    if let Some(end) = rest[1..].find(q) {
                        return decode_entities(&rest[1..1 + end]);
                    }
                }
            }
            return rest
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('>')
                .trim_matches(|c| c == '"' || c == '\'')
                .to_string();
        }
        search_from = start + needle.len();
    }
}

fn parse_attrs(tag: &str) -> String {
    let bytes = tag.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && !matches!(bytes[i], b' ' | b'\t' | b'\n') {
        i += 1;
    }
    let mut parts: Vec<String> = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'/') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b'_' | b':' | b'.'))
        {
            i += 1;
        }
        if i == name_start {
            i += 1;
            continue;
        }
        let name = tag[name_start..i].to_lowercase();
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
            i += 1;
        }
        let mut value = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
                i += 1;
            }
            if i < bytes.len() && matches!(bytes[i], b'"' | b'\'') {
                let quote = bytes[i];
                i += 1;
                let value_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                value = decode_entities(&tag[value_start..i]);
                i += 1;
            } else {
                let value_start = i;
                while i < bytes.len() && !matches!(bytes[i], b' ' | b'\t' | b'\n' | b'>') {
                    i += 1;
                }
                value = decode_entities(&tag[value_start..i]);
            }
        }
        parts.push(format!("{}:{}", json::escape(&name), json::escape(&value)));
    }
    format!("{{{}}}", parts.join(","))
}

fn resolve_url(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.is_empty()
        || href.starts_with('#')
        || href.starts_with("javascript:")
        || href.starts_with("mailto:")
        || href.starts_with("data:")
    {
        return String::new();
    }
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.to_string();
    }
    let Some(scheme_end) = base.find("://") else {
        return href.to_string();
    };
    let scheme = &base[..scheme_end];
    let rest = &base[scheme_end + 3..];
    let host = rest.split('/').next().unwrap_or("");
    if let Some(stripped) = href.strip_prefix("//") {
        return format!("{scheme}://{stripped}");
    }
    if href.starts_with('/') {
        return format!("{scheme}://{host}{href}");
    }
    if href.starts_with('?') {
        let path = rest.split('?').next().unwrap_or("");
        return format!("{scheme}://{path}{href}");
    }
    let path = rest.split('/').skip(1).collect::<Vec<_>>().join("/");
    let path = path.split('?').next().unwrap_or("");
    let dir = match path.rfind('/') {
        Some(i) => &path[..i + 1],
        None => "",
    };
    format!("{scheme}://{host}/{dir}{href}")
}

struct Tag {
    name: String,
    full: String,
    start: usize,
    end: usize,
    closing: bool,
}

fn scan_tags(html: &str) -> Vec<Tag> {
    let lower = html.to_lowercase();
    let bytes = html.as_bytes();
    let mut tags = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if !html.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let Some(rel_end) = html[i..].find('>') else { break };
        let end = i + rel_end + 1;
        let full = html[i..end].to_string();
        let tag_lower = lower[i..end].to_string();
        let closing = tag_lower.starts_with("</");
        let name: String = tag_lower
            .trim_start_matches('<')
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !closing && matches!(name.as_str(), "script" | "style" | "noscript" | "svg") {
            let close = format!("</{name}>");
            if let Some(pos) = lower[end..].find(&close) {
                i = end + pos + close.len();
                continue;
            }
        }
        tags.push(Tag { name, full, start: i, end, closing });
        i = end;
    }
    tags
}

fn inner_text(html: &str, lower: &str, tag: &Tag) -> String {
    let close = format!("</{}>", tag.name);
    match lower[tag.end..].find(&close) {
        Some(pos) => strip_tags(&html[tag.end..tag.end + pos]),
        None => String::new(),
    }
}

fn parse_page(html: &str, base_url: &str) -> (String, Vec<Item>) {
    let lower = html.to_lowercase();
    let title = match (lower.find("<title"), lower.find("</title>")) {
        (Some(a), Some(b)) if b > a => {
            let open_end = html[a..].find('>').map(|i| a + i + 1).unwrap_or(a);
            strip_tags(&html[open_end..b])
        }
        _ => String::new(),
    };

    let mut items = Vec::new();
    let mut form_action = String::new();
    let mut form_method = String::new();
    for tag in scan_tags(html) {
        if tag.name == "form" {
            if tag.closing {
                form_action.clear();
                form_method.clear();
            } else {
                let action = attr(&tag.full, "action");
                form_action = if action.is_empty() {
                    base_url.to_string()
                } else {
                    resolve_url(base_url, &action)
                };
                form_method = attr(&tag.full, "method").to_lowercase();
                if form_method.is_empty() {
                    form_method = "get".into();
                }
            }
            continue;
        }
        if tag.closing
            || !matches!(
                tag.name.as_str(),
                "h1" | "h2" | "h3" | "a" | "button" | "input" | "textarea" | "select" | "p" | "li" | "img"
            )
        {
            continue;
        }
        let kind = match tag.name.as_str() {
            "h1" | "h2" | "h3" => "heading",
            "a" => "link",
            "input" | "textarea" | "select" => "input",
            "p" | "li" => "text",
            "img" => "image",
            _ => "button",
        };
        let href = if tag.name == "img" {
            resolve_url(base_url, &attr(&tag.full, "src"))
        } else if tag.name == "a" {
            let raw = attr(&tag.full, "href");
            let resolved = resolve_url(base_url, &raw);
            if resolved.contains("duckduckgo.com/l/?") || resolved.contains("uddg=") {
                match resolved.split("uddg=").nth(1) {
                    Some(enc) => percent_decode(enc.split('&').next().unwrap_or(enc)),
                    None => resolved,
                }
            } else {
                resolved
            }
        } else {
            String::new()
        };
        let input_type = if tag.name == "input" {
            let t = attr(&tag.full, "type").to_lowercase();
            if t.is_empty() { "text".into() } else { t }
        } else {
            String::new()
        };
        let mut label = String::new();
        if tag.name == "input" {
            label = attr(&tag.full, "placeholder");
            if label.is_empty() {
                label = attr(&tag.full, "aria-label");
            }
            if label.is_empty() {
                label = attr(&tag.full, "name");
            }
            if label.is_empty() {
                label = input_type.clone();
            }
        } else if tag.name == "img" {
            label = attr(&tag.full, "alt");
            if label.is_empty() { label = "image".into(); }
        } else {
            label = inner_text(html, &lower, &tag);
            if label.is_empty() {
                label = attr(&tag.full, "aria-label");
            }
            if label.is_empty() {
                label = attr(&tag.full, "title");
            }
        }
        if label.is_empty() || ((kind == "link" || kind == "image") && href.is_empty()) {
            continue;
        }
        if kind == "text" && label.chars().count() < 3 {
            continue;
        }
        let label: String = if kind == "text" {
            label
        } else {
            label.chars().take(300).collect()
        };
        items.push(Item {
            kind: kind.into(),
            label,
            href,
            name: attr(&tag.full, "name"),
            value: attr(&tag.full, "value"),
            input_type,
            form_action: form_action.clone(),
            form_method: form_method.clone(),
            attrs: parse_attrs(&tag.full),
        });
    }
    (title, items)
}

fn items_json_indexed(items: &[(usize, &Item)]) -> String {
    let parts: Vec<String> = items
        .iter()
        .map(|(i, it)| {
            format!(
                r#"{{"ref":"@p{}","kind":{},"label":{},"href":{}}}"#,
                i + 1,
                json::escape(&it.kind),
                json::escape(&it.label),
                json::escape(&it.href)
            )
        })
        .collect();
    format!("[{}]", parts.join(","))
}

fn items_json(items: &[Item]) -> String {
    let parts: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            format!(
                r#"{{"ref":"@p{}","kind":{},"label":{},"href":{}}}"#,
                i + 1,
                json::escape(&it.kind),
                json::escape(&it.label),
                json::escape(&it.href)
            )
        })
        .collect();
    format!("[{}]", parts.join(","))
}

fn save_session(s: &Session) {
    let dir = cli_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let items: Vec<String> = s
        .items
        .iter()
        .map(|it| {
            format!(
                r#"{{"kind":{},"label":{},"href":{},"name":{},"value":{},"input_type":{},"form_action":{},"form_method":{},"attrs":{}}}"#,
                json::escape(&it.kind),
                json::escape(&it.label),
                json::escape(&it.href),
                json::escape(&it.name),
                json::escape(&it.value),
                json::escape(&it.input_type),
                json::escape(&it.form_action),
                json::escape(&it.form_method),
                if it.attrs.is_empty() { "{}".to_string() } else { it.attrs.clone() }
            )
        })
        .collect();
    let history: Vec<String> = s.history.iter().map(|u| json::escape(u)).collect();
    let fills: Vec<String> = s
        .fills
        .iter()
        .map(|(i, v)| format!(r#"{{"index":{},"value":{}}}"#, i, json::escape(v)))
        .collect();
    let body = format!(
        r#"{{"url":{},"title":{},"items":[{}],"history":[{}],"pos":{},"fills":[{}]}}"#,
        json::escape(&s.url),
        json::escape(&s.title),
        items.join(","),
        history.join(","),
        s.pos,
        fills.join(",")
    );
    let _ = std::fs::write(dir.join("session.json"), body);
}

fn load_session() -> Option<Session> {
    let raw = std::fs::read_to_string(cli_data_dir().join("session.json")).ok()?;
    let val = json::parse(&raw)?;
    let obj = val.as_obj()?;
    let mut s = Session {
        url: obj.get("url").and_then(JsonVal::as_str)?.to_string(),
        title: obj.get("title").and_then(JsonVal::as_str).unwrap_or("").into(),
        pos: obj.get("pos").and_then(JsonVal::as_u64).unwrap_or(0) as usize,
        ..Default::default()
    };
    if let Some(arr) = obj.get("items").and_then(JsonVal::as_arr) {
        for it in arr {
            if let Some(o) = it.as_obj() {
                let get = |k: &str| o.get(k).and_then(JsonVal::as_str).unwrap_or("").to_string();
                s.items.push(Item {
                    kind: get("kind"),
                    label: get("label"),
                    href: get("href"),
                    name: get("name"),
                    value: get("value"),
                    input_type: get("input_type"),
                    form_action: get("form_action"),
                    form_method: get("form_method"),
                    attrs: match o.get("attrs").and_then(JsonVal::as_obj) {
                        Some(map) => {
                            let parts: Vec<String> = map
                                .iter()
                                .filter_map(|(k, v)| {
                                    v.as_str()
                                        .map(|val| format!("{}:{}", json::escape(k), json::escape(val)))
                                })
                                .collect();
                            format!("{{{}}}", parts.join(","))
                        }
                        None => "{}".into(),
                    },
                });
            }
        }
    }
    if let Some(arr) = obj.get("history").and_then(JsonVal::as_arr) {
        s.history = arr.iter().filter_map(|v| v.as_str().map(String::from)).collect();
    }
    if let Some(arr) = obj.get("fills").and_then(JsonVal::as_arr) {
        for f in arr {
            if let Some(o) = f.as_obj() {
                if let (Some(i), Some(v)) = (
                    o.get("index").and_then(JsonVal::as_u64),
                    o.get("value").and_then(JsonVal::as_str),
                ) {
                    s.fills.push((i as usize, v.to_string()));
                }
            }
        }
    }
    Some(s)
}

fn load_html() -> Option<String> {
    std::fs::read_to_string(cli_data_dir().join("page.html")).ok()
}

fn print_items(items: &[Item], opts: &Opts) {
    if opts.json {
        println!("{{\"ok\":true,\"items\":{}}}", items_json(items));
        return;
    }
    for (i, it) in items.iter().enumerate() {
        if it.href.is_empty() {
            println!("@p{} {} \"{}\"", i + 1, it.kind, it.label);
        } else {
            println!("@p{} {} \"{}\" {}", i + 1, it.kind, it.label, it.href);
        }
    }
}

fn print_items_filtered(items: &[Item], opts: &Opts, interactive: bool, compact: bool) {
    let mut seen: Vec<String> = Vec::new();
    let kept: Vec<(usize, &Item)> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| {
            if interactive {
                return matches!(it.kind.as_str(), "link" | "button" | "input");
            }
            if compact {
                if it.kind == "text" && it.label.split_whitespace().count() < 4 {
                    return false;
                }
                let key = format!(
                    "{}|{}|{}",
                    it.kind,
                    it.label.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase(),
                    it.href
                );
                if seen.contains(&key) {
                    return false;
                }
                seen.push(key);
            }
            true
        })
        .collect();
    if opts.json {
        let parts: Vec<String> = kept
            .iter()
            .map(|(i, it)| {
                format!(
                    r#"{{"ref":"@p{}","kind":{},"label":{},"href":{}}}"#,
                    i + 1,
                    json::escape(&it.kind),
                    json::escape(&it.label),
                    json::escape(&it.href)
                )
            })
            .collect();
        println!("{{\"ok\":true,\"items\":[{}]}}", parts.join(","));
        return;
    }
    for (i, it) in kept {
        if it.href.is_empty() {
            println!("@p{} {} \"{}\"", i + 1, it.kind, it.label);
        } else {
            println!("@p{} {} \"{}\" {}", i + 1, it.kind, it.label, it.href);
        }
    }
}

fn js_string_literals(js: &str) -> Vec<String> {
    let bytes = js.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let q = bytes[i];
        if q != b'"' && q != b'\'' && q != b'`' {
            i += 1;
            continue;
        }
        let mut value = String::new();
        i += 1;
        while i < bytes.len() && bytes[i] != q {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                let esc = bytes[i + 1];
                match esc {
                    b'n' => value.push('\n'),
                    b't' => value.push('\t'),
                    b'r' => value.push('\r'),
                    b'u' if i + 5 < bytes.len() => {
                        let hex = &js[i + 2..i + 6];
                        if let Ok(n) = u32::from_str_radix(hex, 16) {
                            if let Some(ch) = char::from_u32(n) {
                                value.push(ch);
                            }
                        }
                        i += 4;
                    }
                    _ => value.push(esc as char),
                }
                i += 2;
            } else {
                let ch_len = js[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                value.push_str(&js[i..i + ch_len]);
                i += ch_len;
            }
        }
        i += 1;
        let lower = value.to_lowercase();
        let has_content_tag = ["<p", "<a ", "<a>", "<li", "<h1", "<h2", "<h3", "<button", "<div"]
            .iter()
            .any(|t| lower.contains(t));
        if has_content_tag && value.len() < 262_144 {
            out.push(value);
        }
    }
    out
}

fn expand_script_html(opts: &Opts, html: &str, base_url: &str) -> String {
    if html.len() > 262_144 {
        return html.to_string();
    }
    let lower = html.to_lowercase();
    let mut fragments: Vec<String> = Vec::new();
    let mut search_from = 0usize;
    let mut external_count = 0usize;
    while let Some(rel) = lower[search_from..].find("<script") {
        let start = search_from + rel;
        let Some(rel_end) = html[start..].find('>') else { break };
        let tag_end = start + rel_end + 1;
        let tag = &html[start..tag_end];
        let close = lower[tag_end..]
            .find("</script>")
            .map(|p| tag_end + p)
            .unwrap_or(html.len());
        let src = attr(tag, "src");
        if src.is_empty() {
            fragments.extend(js_string_literals(&html[tag_end..close]));
        } else if external_count < 5 {
            external_count += 1;
            let script_url = resolve_url(base_url, &src);
            if !script_url.is_empty() {
                if let Ok((js, _)) = fetch(opts, &script_url, None) {
                    if js.len() < 262_144 {
                        fragments.extend(js_string_literals(&js));
                    }
                }
            }
        }
        search_from = close + "</script>".len().min(html.len() - close);
        if search_from >= html.len() {
            break;
        }
    }
    if fragments.is_empty() {
        return html.to_string();
    }
    let injected = fragments.join("\n");
    match lower.rfind("</body>") {
        Some(pos) => format!("{}{injected}{}", &html[..pos], &html[pos..]),
        None => format!("{html}{injected}"),
    }
}

fn navigate(opts: &Opts, url: &str, post_data: Option<&str>, push_history: bool) -> i32 {
    navigate_impl(opts, url, post_data, push_history, false)
}

fn navigate_quiet(opts: &Opts, url: &str) -> i32 {
    navigate_impl(opts, url, None, true, true)
}

fn navigate_impl(
    opts: &Opts,
    url: &str,
    post_data: Option<&str>,
    push_history: bool,
    quiet: bool,
) -> i32 {
    if let Err(e) = check_allowed(opts, url) {
        eprintln!("cariin-cli: {e}");
        return 1;
    }
    match fetch(opts, url, post_data) {
        Ok((raw_html, final_url)) => {
            let html = expand_script_html(opts, &raw_html, &final_url);
            let (title, items) = parse_page(&html, &final_url);
            let mut session = load_session().unwrap_or_default();
            if push_history {
                session.history.truncate(session.pos + 1);
                if session.history.last() != Some(&final_url) {
                    session.history.push(final_url.clone());
                }
                session.pos = session.history.len().saturating_sub(1);
            }
            session.url = final_url.clone();
            session.title = title.clone();
            session.items = items;
            session.fills.clear();
            let dir = cli_data_dir();
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("page.html"), &html);
            save_session(&session);
            if quiet {
                return 0;
            }
            if opts.json {
                println!(
                    "{{\"ok\":true,\"mode\":\"headless\",\"url\":{},\"title\":{},\"items\":{}}}",
                    json::escape(&final_url),
                    json::escape(&title),
                    items_json(&session.items)
                );
            } else {
                println!(
                    "{{\"ok\":true,\"mode\":\"headless\",\"url\":{},\"title\":{}}}",
                    json::escape(&final_url),
                    json::escape(&title)
                );
                if opts.compact {
                    print_items_filtered(&session.items, opts, false, true);
                } else {
                    print_items(&session.items, opts);
                }
            }
            0
        }
        Err(e) => {
            eprintln!("cariin-cli: {e}");
            1
        }
    }
}

fn no_page() -> i32 {
    eprintln!("cariin-cli: no headless page yet, run open <url> first");
    1
}

fn ref_index(arg: &str) -> Option<usize> {
    arg.trim()
        .trim_start_matches("@p")
        .trim_start_matches("@e")
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
}

fn host_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host_port = rest.split('/').next().unwrap_or("");
    let host = host_port.rsplit('@').next().unwrap_or(host_port);
    host.split(':').next().unwrap_or("").to_lowercase()
}

fn check_allowed(opts: &Opts, url: &str) -> Result<(), String> {
    if opts.allowed_domains.is_empty() {
        return Ok(());
    }
    let host = host_of(url);
    let allowed = opts.allowed_domains.iter().any(|domain| {
        let domain = domain.trim().trim_start_matches('.').to_lowercase();
        host == domain || host.ends_with(&format!(".{domain}"))
    });
    if allowed {
        Ok(())
    } else {
        Err(format!(
            "navigation to {host} blocked by --allowed-domains {}",
            opts.allowed_domains.join(",")
        ))
    }
}

struct Fetched {
    body: String,
    final_url: String,
    status: u32,
    content_type: String,
}

fn fetch_full(opts: &Opts, url: &str, accept: Option<&str>) -> Result<Fetched, String> {
    check_allowed(opts, url)?;
    let mut cmd = curl_base(opts);
    if let Some(accept) = accept {
        cmd.arg("-H").arg(format!("Accept: {accept}"));
    }
    cmd.args([
        "-w",
        "\n__CARIIN_META__:%{url_effective}\t%{http_code}\t%{content_type}",
    ]);
    cmd.arg(url);
    let out = cmd.output().map_err(|e| format!("curl failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "fetch failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let body = String::from_utf8_lossy(&out.stdout).to_string();
    if let Some(idx) = body.rfind("\n__CARIIN_META__:") {
        let meta = &body[idx + "\n__CARIIN_META__:".len()..];
        let fields: Vec<&str> = meta.trim().split('\t').collect();
        return Ok(Fetched {
            body: body[..idx].to_string(),
            final_url: fields.first().copied().unwrap_or(url).to_string(),
            status: fields.get(1).and_then(|v| v.parse().ok()).unwrap_or(0),
            content_type: fields.get(2).copied().unwrap_or("").to_string(),
        });
    }
    Ok(Fetched {
        body,
        final_url: url.to_string(),
        status: 0,
        content_type: String::new(),
    })
}

fn origin_of(url: &str) -> String {
    match url.find("://") {
        Some(i) => {
            let rest = &url[i + 3..];
            let host = rest.split('/').next().unwrap_or("");
            format!("{}://{host}", &url[..i])
        }
        None => url.to_string(),
    }
}

fn looks_like_html(body: &str) -> bool {
    let head: String = body.chars().take(512).collect::<String>().to_lowercase();
    let head = head.trim_start();
    head.starts_with("<!doctype html")
        || head.starts_with("<html")
        || head.contains("<head")
        || head.contains("<body")
}

fn inner_html(html: &str, lower: &str, tag: &Tag) -> String {
    let close = format!("</{}>", tag.name);
    match lower[tag.end..].find(&close) {
        Some(pos) => html[tag.end..tag.end + pos].to_string(),
        None => String::new(),
    }
}

fn inline_markdown(fragment: &str, base_url: &str) -> String {
    let lower = fragment.to_lowercase();
    let mut out = String::new();
    let mut cursor = 0usize;
    for tag in scan_tags(fragment) {
        if tag.start < cursor || tag.closing {
            continue;
        }
        if tag.name == "a" {
            let href = resolve_url(base_url, &attr(&tag.full, "href"));
            let label = inner_text(fragment, &lower, &tag);
            out.push_str(&strip_tags(&fragment[cursor..tag.start]));
            if href.is_empty() || label.is_empty() {
                out.push_str(&label);
            } else {
                out.push_str(&format!("[{label}]({href})"));
            }
            let close = "</a>";
            cursor = lower[tag.end..]
                .find(close)
                .map(|pos| tag.end + pos + close.len())
                .unwrap_or(tag.end);
        } else if tag.name == "img" {
            let src = resolve_url(base_url, &attr(&tag.full, "src"));
            out.push_str(&strip_tags(&fragment[cursor..tag.start]));
            if !src.is_empty() {
                out.push_str(&format!("![{}]({src})", attr(&tag.full, "alt")));
            }
            cursor = tag.end;
        } else if tag.name == "br" {
            out.push_str(&strip_tags(&fragment[cursor..tag.start]));
            out.push('\n');
            cursor = tag.end;
        }
    }
    out.push_str(&strip_tags(&fragment[cursor..]));
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn table_rows(html: &str) -> Vec<Vec<String>> {
    let lower = html.to_lowercase();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut rest = html;
    let mut rest_lower = lower.as_str();
    while let Some(tr) = rest_lower.find("<tr") {
        let after = &rest[tr..];
        let after_lower = &rest_lower[tr..];
        let row_end = after_lower.find("</tr>").unwrap_or(after.len());
        let row_html = &after[..row_end];
        let row_lower = &after_lower[..row_end];
        let mut cells = Vec::new();
        for tag in scan_tags(row_html) {
            if !tag.closing && (tag.name == "td" || tag.name == "th") {
                cells.push(inner_text(row_html, row_lower, &tag));
            }
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
        let adv = tr + row_end + 5;
        if adv >= rest.len() {
            break;
        }
        rest = &rest[adv..];
        rest_lower = &rest_lower[adv..];
    }
    rows
}

fn markdown_of(html: &str, base_url: &str, title: &str) -> String {
    let cleaned = remove_blocks(
        html,
        &["script", "style", "noscript", "svg", "head", "nav", "footer", "form"],
    );
    let lower = cleaned.to_lowercase();
    let mut blocks: Vec<String> = Vec::new();
    if !title.is_empty() {
        blocks.push(format!("# {title}"));
    }
    let mut skip_until = 0usize;
    for tag in scan_tags(&cleaned) {
        if tag.closing || tag.start < skip_until {
            continue;
        }
        let level = match tag.name.as_str() {
            "h1" => 1,
            "h2" => 2,
            "h3" => 3,
            "h4" => 4,
            "h5" => 5,
            "h6" => 6,
            _ => 0,
        };
        if level > 0 {
            let text = inline_markdown(&inner_html(&cleaned, &lower, &tag), base_url);
            if !text.is_empty() && text != title {
                blocks.push(format!("{} {text}", "#".repeat(level)));
            }
            skip_until = lower[tag.end..]
                .find(&format!("</{}>", tag.name))
                .map(|pos| tag.end + pos)
                .unwrap_or(tag.end);
        } else if matches!(tag.name.as_str(), "p" | "li" | "blockquote" | "pre") {
            let fragment = inner_html(&cleaned, &lower, &tag);
            let text = if tag.name == "pre" {
                strip_tags(&fragment)
            } else {
                inline_markdown(&fragment, base_url)
            };
            if text.chars().count() >= 2 {
                let block = match tag.name.as_str() {
                    "li" => format!("- {text}"),
                    "blockquote" => format!("> {text}"),
                    "pre" => format!("```\n{text}\n```"),
                    _ => text,
                };
                if blocks.last() != Some(&block) {
                    blocks.push(block);
                }
            }
            skip_until = lower[tag.end..]
                .find(&format!("</{}>", tag.name))
                .map(|pos| tag.end + pos)
                .unwrap_or(tag.end);
        } else if tag.name == "table" {
            let fragment = inner_html(&cleaned, &lower, &tag);
            let rows = table_rows(&fragment);
            if !rows.is_empty() {
                let mut lines: Vec<String> = Vec::new();
                for (i, row) in rows.iter().enumerate() {
                    lines.push(format!("| {} |", row.join(" | ")));
                    if i == 0 {
                        lines.push(format!("|{}|", " --- |".repeat(row.len())));
                    }
                }
                blocks.push(lines.join("\n"));
            }
            skip_until = lower[tag.end..]
                .find("</table>")
                .map(|pos| tag.end + pos)
                .unwrap_or(tag.end);
        } else if tag.name == "img" {
            let src = resolve_url(base_url, &attr(&tag.full, "src"));
            if !src.is_empty() {
                blocks.push(format!("![{}]({src})", attr(&tag.full, "alt")));
            }
        }
    }
    if blocks.len() <= 1 {
        let text = readable_text(html);
        if !text.is_empty() {
            blocks.push(text);
        }
    }
    blocks.join("\n\n")
}

fn readable_of(html: &str) -> String {
    let lower = html.to_lowercase();
    let mut best: Option<String> = None;
    for name in ["main", "article"] {
        let mut search_from = 0usize;
        while let Some(rel) = lower[search_from..].find(&format!("<{name}")) {
            let start = search_from + rel;
            let Some(rel_end) = html[start..].find('>') else { break };
            let open_end = start + rel_end + 1;
            let close = format!("</{name}>");
            let Some(rel_close) = lower[open_end..].find(&close) else { break };
            let fragment = &html[open_end..open_end + rel_close];
            let text = readable_text(fragment);
            if best.as_ref().map(|b| text.len() > b.len()).unwrap_or(true)
                && text.chars().count() >= 200
            {
                best = Some(text);
            }
            search_from = open_end + rel_close + close.len();
        }
        if best.is_some() {
            break;
        }
    }
    if let Some(text) = best {
        return text;
    }
    let cleaned = remove_blocks(
        html,
        &[
            "script", "style", "noscript", "svg", "head", "nav", "header", "footer", "aside",
            "form",
        ],
    );
    readable_text(&cleaned)
}

fn outline_of(html: &str) -> Vec<(usize, String)> {
    let lower = html.to_lowercase();
    let mut out: Vec<(usize, String)> = Vec::new();
    for tag in scan_tags(html) {
        if tag.closing {
            continue;
        }
        let level = match tag.name.as_str() {
            "h1" => 1,
            "h2" => 2,
            "h3" => 3,
            "h4" => 4,
            "h5" => 5,
            "h6" => 6,
            _ => continue,
        };
        let text = inner_text(html, &lower, &tag);
        if !text.is_empty() {
            out.push((level, text));
        }
    }
    out
}

fn ensure_page(opts: &Opts, args: &[String]) -> Result<(Session, String), i32> {
    let url_arg = args.iter().find(|a| !a.starts_with('-'));
    if let Some(url) = url_arg {
        let code = navigate_quiet(opts, &normalize_url(url));
        if code != 0 {
            return Err(code);
        }
    }
    match (load_session(), load_html()) {
        (Some(session), Some(html)) => Ok((session, html)),
        _ => Err(no_page()),
    }
}

fn print_text_result(opts: &Opts, key: &str, text: &str, source: &str) {
    let compacted;
    let text = if opts.compact {
        compacted = compact_text(text);
        &compacted
    } else {
        text
    };
    if opts.json {
        println!(
            "{{\"ok\":true,\"source\":{},\"{}\":{}}}",
            json::escape(source),
            key,
            json::escape(text)
        );
    } else {
        println!("{text}");
    }
}

fn cmd_read(opts: &Opts, args: &[String]) -> i32 {
    let outline = args.iter().any(|a| a == "--outline");
    let url_arg = args.iter().find(|a| !a.starts_with('-')).cloned();
    if let Some(raw) = &url_arg {
        let local = if let Some(path) = raw.strip_prefix("file://") {
            Some(PathBuf::from(path))
        } else if !raw.starts_with("http://") && !raw.starts_with("https://") {
            let path = PathBuf::from(raw);
            if path.exists() || is_pdf_target(raw) {
                Some(path)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(path) = local {
            if !path.exists() {
                eprintln!("cariin-cli: file not found: {}", path.display());
                return 1;
            }
            let head = std::fs::read(&path).unwrap_or_default();
            if head.starts_with(b"%PDF-") || is_pdf_target(raw) {
                return read_pdf_file(opts, &path);
            }
            let raw_text = String::from_utf8_lossy(&head).to_string();
            let text = if looks_like_html(&raw_text) {
                readable_text(&raw_text)
            } else {
                raw_text.trim().to_string()
            };
            print_text_result(opts, "text", &text, "local-file");
            return 0;
        }
    }
    let target = match &url_arg {
        Some(url) => normalize_url(url),
        None => match load_session() {
            Some(s) if !s.url.is_empty() => s.url.clone(),
            _ => return no_page(),
        },
    };
    if let Err(e) = check_allowed(opts, &target) {
        eprintln!("cariin-cli: {e}");
        return 1;
    }
    if is_pdf_target(&target) {
        return read_pdf_url(opts, &target);
    }
    if !outline {
        let mut candidates: Vec<(String, Option<&str>, &str)> =
            vec![(target.clone(), Some("text/markdown"), "accept-markdown")];
        let path_part = target.split('?').next().unwrap_or(&target);
        let has_path = target
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split_once('/'))
            .map(|(_, path)| !path.is_empty() && path != "/")
            .unwrap_or(false);
        if has_path && !path_part.ends_with(".md") {
            let md_url = match target.split_once('?') {
                Some((path, query)) => format!("{path}.md?{query}"),
                None => format!("{target}.md"),
            };
            candidates.push((md_url, None, "markdown-url"));
        }
        let after_host = target
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split_once('/'))
            .map(|(_, path)| path)
            .unwrap_or("");
        if after_host.is_empty() || after_host == "/" {
            candidates.push((
                format!("{}/llms.txt", origin_of(&target)),
                None,
                "llms-txt",
            ));
        }
        for (url, accept, source) in candidates {
            if let Ok(fetched) = fetch_full(opts, &url, accept) {
                if fetched.status == 200
                    && (fetched.content_type.to_lowercase().contains("application/pdf")
                        || fetched.body.starts_with("%PDF-"))
                {
                    return read_pdf_url(opts, &url);
                }
                let is_markdown = fetched.content_type.contains("markdown")
                    || source != "accept-markdown";
                if fetched.status == 200
                    && is_markdown
                    && !fetched.body.trim().is_empty()
                    && !looks_like_html(&fetched.body)
                {
                    print_text_result(opts, "text", fetched.body.trim(), source);
                    return 0;
                }
            }
        }
    }
    let page_args: Vec<String> = url_arg.into_iter().collect();
    match ensure_page(opts, &page_args) {
        Ok((session, html)) => {
            if outline {
                print_outline(opts, &html);
            } else {
                let text = readable_of(&html);
                let _ = session;
                print_text_result(opts, "text", &text, "readable");
            }
            0
        }
        Err(code) => code,
    }
}

fn print_outline(opts: &Opts, html: &str) {
    let outline = outline_of(html);
    if opts.json {
        let parts: Vec<String> = outline
            .iter()
            .map(|(level, text)| {
                format!("{{\"level\":{},\"text\":{}}}", level, json::escape(text))
            })
            .collect();
        println!("{{\"ok\":true,\"outline\":[{}]}}", parts.join(","));
    } else if outline.is_empty() {
        println!("no headings on this page");
    } else {
        for (level, text) in &outline {
            println!("{}{}", "  ".repeat(level - 1), text);
        }
    }
}

fn cmd_get(opts: &Opts, args: &[String]) -> i32 {
    let Some(field) = args.first().map(|a| a.to_lowercase()) else {
        eprintln!("cariin-cli: usage get text|value|count <ref> | get attr <name> <ref>");
        return 1;
    };
    let Some(session) = load_session() else {
        return no_page();
    };
    if field == "count" {
        let target = args.get(1).cloned().unwrap_or_default();
        let count = if target.is_empty() {
            session.items.len()
        } else if let Some(idx) = ref_index(&target) {
            usize::from(idx < session.items.len())
        } else {
            session
                .items
                .iter()
                .filter(|it| it.kind == target.to_lowercase())
                .count()
        };
        if opts.json {
            println!("{{\"ok\":true,\"count\":{count}}}");
        } else {
            println!("{count}");
        }
        return 0;
    }
    let (attr_name, ref_arg) = if field == "attr" {
        match (args.get(1), args.get(2)) {
            (Some(name), Some(r)) => (name.to_lowercase(), r.clone()),
            _ => {
                eprintln!("cariin-cli: usage get attr <name> <ref>");
                return 1;
            }
        }
    } else {
        match args.get(1) {
            Some(r) => (String::new(), r.clone()),
            None => {
                eprintln!("cariin-cli: usage get {field} <ref>");
                return 1;
            }
        }
    };
    let Some(idx) = ref_index(&ref_arg) else {
        eprintln!("cariin-cli: unknown ref {ref_arg}");
        return 1;
    };
    let Some(item) = session.items.get(idx) else {
        eprintln!("cariin-cli: unknown ref {ref_arg}");
        return 1;
    };
    let value = match field.as_str() {
        "text" | "label" => item.label.clone(),
        "value" => session
            .fills
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| item.value.clone()),
        "kind" => item.kind.clone(),
        "href" | "url" => item.href.clone(),
        "attr" => {
            let from_attrs = json::parse(&item.attrs)
                .and_then(|v| {
                    v.as_obj()
                        .and_then(|o| o.get(&attr_name))
                        .and_then(JsonVal::as_str)
                        .map(String::from)
                })
                .unwrap_or_default();
            if !from_attrs.is_empty() {
                from_attrs
            } else {
                match attr_name.as_str() {
                    "href" => item.href.clone(),
                    "name" => item.name.clone(),
                    "value" => item.value.clone(),
                    "type" => item.input_type.clone(),
                    _ => String::new(),
                }
            }
        }
        _ => {
            eprintln!("cariin-cli: usage get text|value|count <ref> | get attr <name> <ref>");
            return 1;
        }
    };
    if opts.json {
        println!(
            "{{\"ok\":true,\"ref\":\"@p{}\",\"{}\":{}}}",
            idx + 1,
            if field == "attr" { attr_name.as_str() } else { field.as_str() },
            json::escape(&value)
        );
    } else {
        println!("{value}");
    }
    0
}

fn cmd_feed(opts: &Opts, args: &[String]) -> i32 {
    let (session, html) = match ensure_page(opts, args) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let mut feeds: Vec<(String, String, String)> = Vec::new();
    let mut push_feed = |kind: &str, title: &str, url: String, feeds: &mut Vec<(String, String, String)>| {
        if !url.is_empty() && !feeds.iter().any(|(_, _, u)| *u == url) {
            feeds.push((kind.to_string(), title.to_string(), url));
        }
    };
    for tag in scan_tags(&html) {
        if tag.closing {
            continue;
        }
        if tag.name == "link" {
            let rel = attr(&tag.full, "rel").to_lowercase();
            let mime = attr(&tag.full, "type").to_lowercase();
            if rel.contains("alternate")
                && (mime.contains("rss")
                    || mime.contains("atom")
                    || mime.contains("feed+json")
                    || mime.contains("xml"))
            {
                let kind = if mime.contains("atom") {
                    "atom"
                } else if mime.contains("json") {
                    "json"
                } else {
                    "rss"
                };
                push_feed(
                    kind,
                    &attr(&tag.full, "title"),
                    resolve_url(&session.url, &attr(&tag.full, "href")),
                    &mut feeds,
                );
            }
        } else if tag.name == "a" {
            let href = attr(&tag.full, "href").to_lowercase();
            if href.ends_with("/feed")
                || href.ends_with("/feed/")
                || href.ends_with("rss.xml")
                || href.ends_with("atom.xml")
                || href.ends_with("feed.xml")
                || href.ends_with(".rss")
            {
                push_feed(
                    "feed",
                    "",
                    resolve_url(&session.url, &attr(&tag.full, "href")),
                    &mut feeds,
                );
            }
        }
    }
    if feeds.is_empty() {
        for path in ["/feed", "/rss.xml", "/atom.xml", "/feed.xml"] {
            let url = format!("{}{path}", origin_of(&session.url));
            if let Ok(fetched) = fetch_full(opts, &url, None) {
                let head: String = fetched
                    .body
                    .chars()
                    .take(1024)
                    .collect::<String>()
                    .to_lowercase();
                if fetched.status == 200
                    && (head.contains("<rss")
                        || head.contains("<feed")
                        || fetched.content_type.contains("xml"))
                {
                    push_feed("feed", "", fetched.final_url.clone(), &mut feeds);
                    break;
                }
            }
        }
    }
    if opts.json {
        let parts: Vec<String> = feeds
            .iter()
            .map(|(kind, title, url)| {
                format!(
                    "{{\"type\":{},\"title\":{},\"url\":{}}}",
                    json::escape(kind),
                    json::escape(title),
                    json::escape(url)
                )
            })
            .collect();
        println!("{{\"ok\":true,\"feeds\":[{}]}}", parts.join(","));
    } else if feeds.is_empty() {
        println!("no feeds found on this page");
    } else {
        for (kind, title, url) in &feeds {
            if title.is_empty() {
                println!("{kind} {url}");
            } else {
                println!("{kind} \"{title}\" {url}");
            }
        }
    }
    0
}

fn sitemap_locs(body: &str) -> Vec<String> {
    let lower = body.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find("<loc>") {
        let start = search_from + rel + "<loc>".len();
        let Some(rel_end) = lower[start..].find("</loc>") else {
            break;
        };
        let loc = decode_entities(body[start..start + rel_end].trim());
        if !loc.is_empty() && !out.contains(&loc) {
            out.push(loc);
        }
        search_from = start + rel_end + "</loc>".len();
    }
    out
}

fn cmd_sitemap(opts: &Opts, args: &[String]) -> i32 {
    let Some(target) = args.first() else {
        eprintln!("cariin-cli: usage sitemap <domain|url>");
        return 1;
    };
    let normalized = normalize_url(target);
    let sitemap_url = if normalized.contains("sitemap") || normalized.ends_with(".xml") {
        normalized.clone()
    } else {
        format!("{}/sitemap.xml", origin_of(&normalized))
    };
    let fetched = match fetch_full(opts, &sitemap_url, None) {
        Ok(f) if f.status == 200 => f,
        Ok(f) => {
            eprintln!(
                "cariin-cli: sitemap fetch failed with status {} for {}",
                f.status, sitemap_url
            );
            return 1;
        }
        Err(e) => {
            eprintln!("cariin-cli: {e}");
            return 1;
        }
    };
    let mut urls = sitemap_locs(&fetched.body);
    let is_index = fetched.body.to_lowercase().contains("<sitemapindex");
    if is_index {
        let children = urls.clone();
        urls.clear();
        for child in children.iter().take(10) {
            if let Ok(child_fetched) = fetch_full(opts, child, None) {
                if child_fetched.status == 200 {
                    for loc in sitemap_locs(&child_fetched.body) {
                        if !urls.contains(&loc) {
                            urls.push(loc);
                        }
                    }
                }
            }
        }
    }
    if opts.json {
        let parts: Vec<String> = urls.iter().map(|u| json::escape(u)).collect();
        println!(
            "{{\"ok\":true,\"sitemap\":{},\"count\":{},\"urls\":[{}]}}",
            json::escape(&sitemap_url),
            urls.len(),
            parts.join(",")
        );
    } else if urls.is_empty() {
        println!("no URLs found in {sitemap_url}");
    } else {
        for url in &urls {
            println!("{url}");
        }
    }
    0
}

fn cmd_timing(opts: &Opts, args: &[String]) -> i32 {
    let Some(target) = args.first() else {
        eprintln!("cariin-cli: usage timing <url>");
        return 1;
    };
    let url = normalize_url(target);
    if let Err(e) = check_allowed(opts, &url) {
        eprintln!("cariin-cli: {e}");
        return 1;
    }
    let mut cmd = curl_base(opts);
    cmd.args([
        "-o",
        "/dev/null",
        "-w",
        "%{time_namelookup}\t%{time_connect}\t%{time_appconnect}\t%{time_starttransfer}\t%{time_total}\t%{http_code}\t%{size_download}\t%{num_redirects}\t%{url_effective}",
        &url,
    ]);
    match cmd.output() {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            let fields: Vec<&str> = text.trim().split('\t').collect();
            let seconds = |i: usize| fields.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let dns = seconds(0);
            let connect = seconds(1);
            let tls = seconds(2);
            let ttfb = seconds(3);
            let total = seconds(4);
            if opts.json {
                println!(
                    "{{\"ok\":true,\"url\":{},\"status\":{},\"dns_ms\":{:.1},\"connect_ms\":{:.1},\"tls_ms\":{:.1},\"ttfb_ms\":{:.1},\"total_ms\":{:.1},\"bytes\":{},\"redirects\":{}}}",
                    json::escape(fields.get(8).copied().unwrap_or(&url)),
                    fields.get(5).copied().unwrap_or("0"),
                    dns * 1000.0,
                    connect * 1000.0,
                    tls * 1000.0,
                    ttfb * 1000.0,
                    total * 1000.0,
                    fields.get(6).copied().unwrap_or("0"),
                    fields.get(7).copied().unwrap_or("0")
                );
            } else {
                println!("url: {}", fields.get(8).copied().unwrap_or(&url));
                println!("status: {}", fields.get(5).copied().unwrap_or("0"));
                println!("dns: {:.1} ms", dns * 1000.0);
                println!("connect: {:.1} ms", connect * 1000.0);
                println!("tls: {:.1} ms", tls * 1000.0);
                println!("ttfb: {:.1} ms", ttfb * 1000.0);
                println!("total: {:.1} ms", total * 1000.0);
                println!("bytes: {}", fields.get(6).copied().unwrap_or("0"));
                println!("redirects: {}", fields.get(7).copied().unwrap_or("0"));
            }
            0
        }
        Ok(out) => {
            eprintln!(
                "cariin-cli: timing failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
            1
        }
        Err(e) => {
            eprintln!("cariin-cli: curl failed: {e}");
            1
        }
    }
}

fn cmd_doctor(opts: &Opts) -> i32 {
    let mut checks: Vec<(String, bool, String)> = Vec::new();
    checks.push(("version".into(), true, VERSION.to_string()));
    match Command::new("curl").arg("--version").output() {
        Ok(out) if out.status.success() => {
            let first = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("curl")
                .to_string();
            checks.push(("curl".into(), true, first));
        }
        _ => checks.push(("curl".into(), false, "curl not found in PATH".into())),
    }
    let dir = cli_data_dir();
    let writable = std::fs::create_dir_all(&dir).is_ok()
        && std::fs::write(dir.join(".doctor-probe"), "ok").is_ok();
    let _ = std::fs::remove_file(dir.join(".doctor-probe"));
    checks.push((
        "data-dir".into(),
        writable,
        dir.display().to_string(),
    ));
    checks.push((
        "session".into(),
        true,
        if opts.session.is_empty() {
            "default".into()
        } else {
            opts.session.clone()
        },
    ));
    match load_session() {
        Some(s) => checks.push((
            "page".into(),
            true,
            format!("{} ({} items)", s.url, s.items.len()),
        )),
        None => checks.push(("page".into(), true, "no headless page yet".into())),
    }
    let sock = gui_data_dir().join("agent.sock");
    let gui_up = sock.exists();
    checks.push((
        "gui-socket".into(),
        true,
        if gui_up {
            format!("present at {}", sock.display())
        } else {
            "GUI not running, headless fallback applies".into()
        },
    ));
    let cookies = cookie_jar();
    checks.push((
        "cookies".into(),
        true,
        if cookies.exists() {
            format!("jar at {}", cookies.display())
        } else {
            "no cookie jar yet".into()
        },
    ));
    let hard_ok = checks.iter().all(|(_, ok, _)| *ok);
    if opts.json {
        let parts: Vec<String> = checks
            .iter()
            .map(|(name, ok, detail)| {
                format!(
                    "{{\"name\":{},\"ok\":{},\"detail\":{}}}",
                    json::escape(name),
                    ok,
                    json::escape(detail)
                )
            })
            .collect();
        println!("{{\"ok\":{},\"checks\":[{}]}}", hard_ok, parts.join(","));
    } else {
        for (name, ok, detail) in &checks {
            println!("{} {name}: {detail}", if *ok { "ok  " } else { "FAIL" });
        }
    }
    if hard_ok {
        0
    } else {
        1
    }
}

fn cmd_skills(opts: &Opts, args: &[String]) -> i32 {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "list" => {
            if opts.json {
                println!("{{\"ok\":true,\"skills\":[\"core\"]}}");
            } else {
                println!("core");
            }
            0
        }
        "get" => {
            let name = args.get(1).map(String::as_str).unwrap_or("core");
            if name != "core" {
                eprintln!("cariin-cli: unknown skill {name}, available: core");
                return 1;
            }
            let body = format!(
                "cariin-cli {VERSION} core skill\n\n\
Browse headless (no JS engine): open <url|query>, open --agent <url>\n\
(agent mode in the GUI window, normal open headless), page|snapshot [-i] [-c],\n\
click @pN, back, forward, reload, history, tabs, kill.\n\
Refs like @p3 come from open/page/snapshot output and stay stable for the\n\
current page; -i shows only links, buttons, and inputs, -c drops short\n\
structural text. Refs keep their original numbers when filtered.\n\n\
Read: text, read [url|file] (markdown from the site when offered, else\n\
readable text; PDF urls and local PDF files are extracted with pdftotext\n\
when present, else a fallback that may miss layout, columns, scanned\n\
pages, and some encoded fonts, and says so), markdown [url],\n\
readable [url], outline [url], links, images, meta,\n\
--compact (global, or after read/page/text) dedupes repeated lines and\n\
items, drops short navigation boilerplate, and collapses whitespace.\n\
monitor <url|file> [--interval S] [--count N] [--timeout S] fetches\n\
periodically (default 10s, 6 checks incl. the baseline), prints one JSON\n\
line per check with changed true/false, the sha256 of the normalized\n\
text, and added/removed line samples; it exits 0 on change or when the\n\
count is exhausted.\n\
find <words>, table [--csv|--json], feed [url], sitemap <domain>,\n\
get text|value|count @pN, get attr <name> @pN, stats, headers <url>,\n\
timing <url>, search <query>.\n\n\
Act: fill @pN <text>, submit [ref], save <file>, save-text <file>,\n\
eval <js> and screenshot [path] run in the GUI window only; headless\n\
watch [url] [--frames N] [--interval secs] [--out folder] plays a video\n\
in the GUI, saves PNG frames to look at one by one, and writes the\n\
caption transcript to transcript.txt in the out folder.\n\
mode has no JavaScript engine and no rendered page, so both fail with\n\
an explicit error there.\n\
record [--seconds N] [--interval S] [--out file.mp4|file.gif] captures\n\
GUI screenshots at an interval and combines them with ffmpeg when\n\
present; without ffmpeg it leaves the frame folder and says so in its\n\
JSON output. record needs the GUI and errors explicitly headless.\n\
download <ref|url> [file] prints size and sha256 and scans the file with\n\
clamscan when present; when clamav is not installed it says the scan\n\
was skipped instead of claiming the file is clean.\n\
vault set <name> <username> reads the password from env\n\
CARIIN_VAULT_PASSWORD or stdin (no echo on a tty) and stores it in\n\
~/.dgxo/cariin/vault.json, encrypted with a SHA-256 keystream keyed by\n\
the machine-local ~/.dgxo/cariin/vault.key file (mode 0600, random\n\
nonce per entry). That is local obfuscation-grade encryption tied to\n\
the key file: anyone who can read both files can decrypt. vault list\n\
shows names and usernames only. vault fill <name> fills the username\n\
and password fields on the active GUI page, or the headless session\n\
form fields when there is no GUI. Passwords are never printed.\n\
cookies list|clear, bookmark add|list|open [n],\n\
state save <file>, state load <file>.\n\n\
Agent: batch \"open <url>\" \"snapshot -i\" runs in order and stops on the\n\
first error. assert text|url|title <part> exits 1 on mismatch.\n\
wait --text <words> [--timeout <secs>] reloads until the text appears.\n\
doctor diagnoses the install. skills get core prints this text.\n\n\
Global flags go before the command: --headless, --json, --ua <agent>,\n\
--session <name> (isolated state and cookies), --header 'Name: value'\n\
(repeatable), --proxy <url>, --retry <n>, --allowed-domains a,b,\n\
--max-output <chars>, --compact, --cursor. The amber Agent cursor\
is off by default so GUI clicks fire immediately; pass --cursor\
(global or click --cursor @pN) or set CARIIN_AGENT_CURSOR=1 to\
show it gliding to the target. --no-cursor forces it off.\n\n\
Limits: pages that need JavaScript to render content will be sparse;\n\
click only follows links, fill/submit only handle plain HTML forms."
            );
            if opts.json {
                println!(
                    "{{\"ok\":true,\"skill\":\"core\",\"version\":{},\"text\":{}}}",
                    json::escape(VERSION),
                    json::escape(&body)
                );
            } else {
                println!("{body}");
            }
            0
        }
        _ => {
            eprintln!("cariin-cli: usage skills list | skills get core");
            1
        }
    }
}

fn cmd_state(opts: &Opts, args: &[String]) -> i32 {
    let sub = args.first().map(String::as_str).unwrap_or("");
    let Some(file) = args.get(1) else {
        eprintln!("cariin-cli: usage state save <file> | state load <file>");
        return 1;
    };
    let dir = cli_data_dir();
    match sub {
        "save" => {
            let session_raw =
                std::fs::read_to_string(dir.join("session.json")).unwrap_or_else(|_| "null".into());
            let session_json = if json::parse(&session_raw).is_some() {
                session_raw
            } else {
                "null".to_string()
            };
            let page_html = std::fs::read_to_string(dir.join("page.html")).unwrap_or_default();
            let cookies = std::fs::read_to_string(cookie_jar()).unwrap_or_default();
            let body = format!(
                "{{\"version\":1,\"cli_version\":{},\"session\":{},\"page_html\":{},\"cookies\":{}}}",
                json::escape(VERSION),
                session_json,
                json::escape(&page_html),
                json::escape(&cookies)
            );
            match std::fs::write(file, &body) {
                Ok(()) => {
                    println!(
                        "{{\"ok\":true,\"saved\":{},\"bytes\":{}}}",
                        json::escape(file),
                        body.len()
                    );
                    0
                }
                Err(e) => {
                    eprintln!("cariin-cli: state save failed: {e}");
                    1
                }
            }
        }
        "load" => {
            let raw = match std::fs::read_to_string(file) {
                Ok(raw) => raw,
                Err(e) => {
                    eprintln!("cariin-cli: state load failed: {e}");
                    return 1;
                }
            };
            let Some(val) = json::parse(&raw) else {
                eprintln!("cariin-cli: state file is not valid JSON");
                return 1;
            };
            let Some(obj) = val.as_obj() else {
                eprintln!("cariin-cli: state file has no state object");
                return 1;
            };
            let _ = std::fs::create_dir_all(&dir);
            match obj.get("session") {
                Some(JsonVal::Obj(_)) => {
                    let start = raw.find("\"session\":").map(|i| i + "\"session\":".len());
                    let written = start.and_then(|start| {
                        let rest = raw[start..].trim_start();
                        let mut depth = 0i32;
                        let mut in_str = false;
                        let mut escaped = false;
                        for (i, ch) in rest.char_indices() {
                            if in_str {
                                if escaped {
                                    escaped = false;
                                } else if ch == '\\' {
                                    escaped = true;
                                } else if ch == '"' {
                                    in_str = false;
                                }
                                continue;
                            }
                            match ch {
                                '"' => in_str = true,
                                '{' | '[' => depth += 1,
                                '}' | ']' => {
                                    depth -= 1;
                                    if depth == 0 {
                                        return Some(rest[..i + ch.len_utf8()].to_string());
                                    }
                                }
                                _ => {}
                            }
                        }
                        None
                    });
                    match written {
                        Some(session_json) => {
                            let _ = std::fs::write(dir.join("session.json"), session_json);
                        }
                        None => {
                            eprintln!("cariin-cli: state file session could not be read");
                            return 1;
                        }
                    }
                }
                _ => {
                    let _ = std::fs::remove_file(dir.join("session.json"));
                }
            }
            if let Some(page_html) = obj.get("page_html").and_then(JsonVal::as_str) {
                if page_html.is_empty() {
                    let _ = std::fs::remove_file(dir.join("page.html"));
                } else {
                    let _ = std::fs::write(dir.join("page.html"), page_html);
                }
            }
            if let Some(cookies) = obj.get("cookies").and_then(JsonVal::as_str) {
                if cookies.is_empty() {
                    let _ = std::fs::remove_file(cookie_jar());
                } else {
                    let _ = std::fs::write(cookie_jar(), cookies);
                }
            }
            let url = load_session().map(|s| s.url).unwrap_or_default();
            if opts.json {
                println!(
                    "{{\"ok\":true,\"loaded\":{},\"url\":{}}}",
                    json::escape(file),
                    json::escape(&url)
                );
            } else {
                println!("{{\"ok\":true,\"loaded\":{},\"url\":{}}}", json::escape(file), json::escape(&url));
            }
            0
        }
        _ => {
            eprintln!("cariin-cli: usage state save <file> | state load <file>");
            1
        }
    }
}

fn split_command_line(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut has_token = false;
    for ch in line.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            has_token = true;
            continue;
        }
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else if ch == '\\' && q == '"' {
                    escaped = true;
                } else {
                    current.push(ch);
                }
            }
            None => match ch {
                '"' | '\'' => {
                    quote = Some(ch);
                    has_token = true;
                }
                '\\' => escaped = true,
                c if c.is_whitespace() => {
                    if has_token || !current.is_empty() {
                        out.push(std::mem::take(&mut current));
                        has_token = false;
                    }
                }
                c => {
                    current.push(c);
                    has_token = true;
                }
            },
        }
    }
    if has_token || !current.is_empty() {
        out.push(current);
    }
    out
}

fn gui_active_tab() -> Option<(String, String)> {
    let resp = gui_command("tabs")?;
    let val = json::parse(&resp)?;
    let tabs = val.as_obj()?.get("tabs")?.as_arr()?;
    for t in tabs {
        let o = t.as_obj()?;
        let active = matches!(o.get("active"), Some(JsonVal::Bool(true)));
        if active || tabs.len() == 1 {
            return Some((
                o.get("url").and_then(JsonVal::as_str).unwrap_or("").into(),
                o.get("title").and_then(JsonVal::as_str).unwrap_or("").into(),
            ));
        }
    }
    None
}

fn gui_agent_tab() -> Option<(String, String)> {
    let resp = gui_command("tabs")?;
    let val = json::parse(&resp)?;
    let tabs = val.as_obj()?.get("tabs")?.as_arr()?;
    for t in tabs {
        let o = t.as_obj()?;
        if matches!(o.get("agent"), Some(JsonVal::Bool(true))) {
            return Some((
                o.get("url").and_then(JsonVal::as_str).unwrap_or("").into(),
                o.get("title").and_then(JsonVal::as_str).unwrap_or("").into(),
            ));
        }
    }
    None
}

fn gui_page_items() -> Option<Vec<(String, String, String, String)>> {
    let resp = gui_command("page")?;
    let val = json::parse(&resp)?;
    let obj = val.as_obj()?;
    if !matches!(obj.get("ok"), Some(JsonVal::Bool(true))) {
        return None;
    }
    let items = obj.get("items")?.as_arr()?;
    Some(
        items
            .iter()
            .filter_map(|it| {
                let o = it.as_obj()?;
                Some((
                    o.get("ref").and_then(JsonVal::as_str).unwrap_or("").into(),
                    o.get("kind").and_then(JsonVal::as_str).unwrap_or("").into(),
                    o.get("label").and_then(JsonVal::as_str).unwrap_or("").into(),
                    o.get("href").and_then(JsonVal::as_str).unwrap_or("").into(),
                ))
            })
            .collect(),
    )
}

// Wait until the GUI page has actually loaded: active URL/title known,
// page items readable, and the same URL+item count seen on consecutive
// polls. Returns the settled (url, title).
fn gui_wait_settled_agent(prev_url: &str, target: &str, agent: bool) -> Option<(String, String)> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let mut last: Option<(String, usize)> = None;
    let mut stable = 0u32;
    loop {
        let tab_now = if agent { gui_agent_tab() } else { gui_active_tab() };
        if let Some((url, title)) = tab_now {
            let on_target = target.is_empty()
                || url == target
                || url.starts_with(target)
                || (!prev_url.is_empty() && url != prev_url);
            if on_target && !url.is_empty() && url != "cariin://newtab" {
                if let Some(items) = gui_page_items() {
                    let key = (url.clone(), items.len());
                    if last.as_ref() == Some(&key) {
                        stable += 1;
                    } else {
                        stable = 0;
                        last = Some(key);
                    }
                    if stable >= 2 {
                        return Some((url, title));
                    }
                }
            }
        }
        if std::time::Instant::now() >= deadline {
            return if agent { gui_agent_tab() } else { gui_active_tab() };
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

fn gui_wait_settled(prev_url: &str, target: &str) -> Option<(String, String)> {
    gui_wait_settled_agent(prev_url, target, false)
}

fn gui_items_signature(items: &[(String, String, String, String)]) -> String {
    items
        .iter()
        .map(|(r, k, l, h)| format!("{r}|{k}|{l}|{h}"))
        .collect::<Vec<_>>()
        .join("\n")
}

// Destination URL a click is expected to navigate to, when it is known
// before clicking: a page link href, or a window tab/essential URL.
// Window buttons and page buttons return None.
fn gui_click_expected(
    click_ref: &str,
    prev_url: &str,
    prev_items: &[(String, String, String, String)],
) -> Option<String> {
    if click_ref.starts_with("@p") {
        let (_, kind, _, href) = prev_items.iter().find(|(r, _, _, _)| r == click_ref)?;
        if kind == "link"
            && (href.starts_with("http://") || href.starts_with("https://"))
            && href.split('#').next() != prev_url.split('#').next()
        {
            return Some(href.clone());
        }
        return None;
    }
    if click_ref.starts_with("@e") {
        let resp = gui_command("snapshot")?;
        let val = json::parse(&resp)?;
        let refs = val.as_obj()?.get("refs")?.as_arr()?;
        for item in refs {
            let o = item.as_obj()?;
            if o.get("ref").and_then(JsonVal::as_str) == Some(click_ref) {
                let kind = o.get("kind").and_then(JsonVal::as_str).unwrap_or("");
                let url = o.get("url").and_then(JsonVal::as_str).unwrap_or("");
                if matches!(kind, "tab" | "essential")
                    && !url.is_empty()
                    && url != prev_url
                    && url != "cariin://newtab"
                {
                    return Some(url.to_string());
                }
                return None;
            }
        }
    }
    None
}

// Wait after a GUI click. A click that navigates must not return until
// the destination URL/title is active and its page items are readable
// and stable across consecutive polls, so `page` right after the click
// shows the destination, never an empty or origin page. A click that
// does not navigate (window button, toggle) returns after a short
// grace period with no change instead of waiting out the timeout.
fn gui_wait_click(
    prev_url: &str,
    prev_title: &str,
    prev_sig: &str,
    expected: Option<&str>,
) -> Option<(String, String)> {
    let start = std::time::Instant::now();
    let deadline = start + std::time::Duration::from_secs(15);
    let grace = start + std::time::Duration::from_millis(1200);
    let mut last: Option<(String, String)> = None;
    let mut stable = 0u32;
    loop {
        let now = std::time::Instant::now();
        if let Some((url, title)) = gui_active_tab() {
            let items = gui_page_items();
            let sig = items
                .as_ref()
                .map(|it| gui_items_signature(it))
                .unwrap_or_default();
            let item_count = items.as_ref().map(|it| it.len()).unwrap_or(0);
            let changed = url != prev_url
                || title != prev_title
                || sig != prev_sig
                || (item_count == 0 && !prev_sig.is_empty());
            let navigated = match expected {
                Some(target) => {
                    url == target || url.starts_with(target) || url != prev_url
                }
                None => changed,
            };
            if navigated {
                if !url.is_empty() && url != "cariin://newtab" && item_count > 0 {
                    let key = (url.clone(), sig);
                    if last.as_ref() == Some(&key) {
                        stable += 1;
                    } else {
                        stable = 0;
                        last = Some(key);
                    }
                    if stable >= 2 {
                        return Some((url, title));
                    }
                } else {
                    stable = 0;
                    last = None;
                }
            } else if expected.is_none() && now >= grace {
                return Some((url, title));
            }
        } else if expected.is_none() && now >= grace {
            return gui_active_tab();
        }
        if now >= deadline {
            return gui_active_tab();
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

// Read verbs served from the live GUI page. Never falls back to the
// headless session: if the GUI is up but has no page, that is an error.
fn gui_read(opts: &Opts, verb: &str, rest: &[String]) -> Option<i32> {
    gui_command("ping")?;
    let items = match gui_page_items() {
        Some(items) => items,
        None => {
            eprintln!("cariin-cli: GUI is running but no web page is loaded");
            return Some(1);
        }
    };
    let (url, title) = gui_active_tab().unwrap_or_default();
    let arg = rest.join(" ");
    let text_lines: Vec<String> = items
        .iter()
        .filter(|(_, k, _, _)| matches!(k.as_str(), "heading" | "text" | "link" | "button"))
        .map(|(_, _, l, _)| l.clone())
        .collect();
    match verb {
        "text" | "read" | "readable" => {
            let text = maybe_compact(opts, &text_lines.join("\n"));
            if opts.json {
                println!(
                    "{{\"ok\":true,\"mode\":\"gui\",\"url\":{},\"title\":{},\"text\":{}}}",
                    json::escape(&url),
                    json::escape(&title),
                    json::escape(&text)
                );
            } else {
                println!("{text}");
            }
            Some(0)
        }
        "markdown" => {
            let mut out = format!("# {title}\n\n");
            for (_, kind, label, href) in &items {
                match kind.as_str() {
                    "heading" => out.push_str(&format!("## {label}\n\n")),
                    "link" => out.push_str(&format!("[{label}]({href})\n\n")),
                    "image" => out.push_str(&format!("![{label}]({href})\n\n")),
                    "text" => out.push_str(&format!("{label}\n\n")),
                    _ => {}
                }
            }
            let out = maybe_compact(opts, out.trim());
            if opts.json {
                println!(
                    "{{\"ok\":true,\"mode\":\"gui\",\"url\":{},\"markdown\":{}}}",
                    json::escape(&url),
                    json::escape(&out)
                );
            } else {
                println!("{out}");
            }
            Some(0)
        }
        "outline" => {
            for (r, kind, label, _) in &items {
                if kind == "heading" {
                    println!("{r} heading \"{label}\"");
                }
            }
            Some(0)
        }
        "links" | "images" => {
            let want = if verb == "links" { "link" } else { "image" };
            let kept: Vec<_> = items.iter().filter(|(_, k, _, _)| k == want).collect();
            if opts.json {
                let parts: Vec<String> = kept
                    .iter()
                    .map(|(r, k, l, h)| {
                        format!(
                            "{{\"ref\":{},\"kind\":{},\"label\":{},\"href\":{}}}",
                            json::escape(r),
                            json::escape(k),
                            json::escape(l),
                            json::escape(h)
                        )
                    })
                    .collect();
                println!("{{\"ok\":true,\"mode\":\"gui\",\"items\":[{}]}}", parts.join(","));
            } else {
                for (r, k, l, h) in kept {
                    println!("{r} {k} \"{l}\" {h}");
                }
            }
            Some(0)
        }
        "meta" => {
            if opts.json {
                println!(
                    "{{\"ok\":true,\"mode\":\"gui\",\"meta\":{{\"title\":{},\"url\":{}}}}}",
                    json::escape(&title),
                    json::escape(&url)
                );
            } else {
                println!("title: {title}");
                println!("url: {url}");
            }
            Some(0)
        }
        "find" => {
            let needle = arg.to_lowercase();
            let hits: Vec<&String> = text_lines
                .iter()
                .filter(|l| l.to_lowercase().contains(&needle))
                .collect();
            if hits.is_empty() {
                println!("no match for \"{arg}\"");
            } else {
                for h in hits {
                    println!("{h}");
                }
            }
            Some(0)
        }
        "get" => {
            let field = rest.first().map(String::as_str).unwrap_or("");
            if field == "count" {
                let kind = rest.get(1).map(String::as_str).unwrap_or("");
                let n = items.iter().filter(|(_, k, _, _)| k == kind).count();
                println!("{n}");
                return Some(0);
            }
            let want_ref = rest.last().map(String::as_str).unwrap_or("");
            match items.iter().find(|(r, _, _, _)| r == want_ref) {
                Some((_, _, label, href)) => {
                    println!("{}", if field == "href" { href } else { label });
                    Some(0)
                }
                None => {
                    eprintln!("cariin-cli: unknown ref {want_ref}");
                    Some(1)
                }
            }
        }
        "stats" => {
            let words: usize = text_lines.iter().map(|l| l.split_whitespace().count()).sum();
            let links = items.iter().filter(|(_, k, _, _)| k == "link").count();
            let images = items.iter().filter(|(_, k, _, _)| k == "image").count();
            println!(
                "{{\"ok\":true,\"mode\":\"gui\",\"url\":{},\"words\":{},\"links\":{},\"images\":{},\"items\":{}}}",
                json::escape(&url),
                words,
                links,
                images,
                items.len()
            );
            Some(0)
        }
        _ => None,
    }
}


// Watch a video the way an agent can: open the page in the GUI, play
// the video, capture PNG frames at an interval for the agent to look
// at one by one, and pull the caption track as a timestamped
// transcript. No caption track: fall back to yt-dlp/ffmpeg audio plus
// a local whisper.cpp binary when they exist, and say so plainly when
// they do not.
fn gui_eval(js: &str) -> Option<JsonVal> {
    let resp = gui_command(&format!("eval {js}"))?;
    let val = json::parse(&resp)?;
    let obj = val.as_obj()?;
    if !matches!(obj.get("ok"), Some(JsonVal::Bool(true))) {
        return None;
    }
    obj.get("result").cloned()
}

fn which(bin: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {bin}"))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn clean_captions(raw: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut stamp = String::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t == "WEBVTT" || t.starts_with("NOTE") || t.starts_with("Kind:") || t.starts_with("Language:") {
            continue;
        }
        if t.contains("-->") {
            let start = t.split("-->").next().unwrap_or("").trim().replace(',', ".");
            stamp = start.trim_start_matches("00:").to_string();
            continue;
        }
        if t.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let mut text = String::new();
        let mut in_tag = false;
        for c in t.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => text.push(c),
                _ => {}
            }
        }
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        let entry = if stamp.is_empty() {
            text
        } else {
            format!("[{stamp}] {text}")
        };
        if out.last().map(|l: &String| l.rsplit("] ").next().unwrap_or(l)) != Some(entry.rsplit("] ").next().unwrap_or(&entry)) {
            out.push(entry);
        }
    }
    out.join("\n")
}

fn download_to(opts: &Opts, url: &str, dest: &std::path::Path) -> bool {
    let mut cmd = curl_base(opts);
    cmd.arg("-o").arg(dest).arg(url);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
        && std::fs::metadata(dest).map(|m| m.len() > 0).unwrap_or(false)
}

fn whisper_transcribe(audio: &std::path::Path, out_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let bin = ["whisper-cli", "whisper-cpp", "whisper"]
        .into_iter()
        .find(|b| which(b))?;
    let model = std::env::var("WHISPER_MODEL").ok()?;
    let prefix = out_dir.join("transcript");
    let ok = Command::new(bin)
        .arg("-m").arg(&model)
        .arg("-f").arg(audio)
        .arg("-otxt")
        .arg("-of").arg(&prefix)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let txt = out_dir.join("transcript.txt");
    if ok && txt.exists() { Some(txt) } else { None }
}

fn watch_json(
    mode: &str,
    url: &str,
    title: &str,
    duration: f64,
    frames: &[String],
    transcript: Option<&std::path::Path>,
    transcript_status: &str,
    audio: Option<&std::path::Path>,
) -> String {
    let frames_json: Vec<String> = frames.iter().map(|f| json::escape(f)).collect();
    let transcript_json = transcript
        .map(|p| json::escape(&p.display().to_string()))
        .unwrap_or_else(|| "null".into());
    let audio_json = audio
        .map(|p| json::escape(&p.display().to_string()))
        .unwrap_or_else(|| "null".into());
    format!(
        "{{\"ok\":true,\"mode\":{},\"url\":{},\"title\":{},\"duration\":{},\"frames\":[{}],\"transcript\":{},\"transcript_status\":{},\"audio\":{}}}",
        json::escape(mode),
        json::escape(url),
        json::escape(title),
        if duration.is_finite() && duration > 0.0 { format!("{duration:.1}") } else { "null".into() },
        frames_json.join(","),
        transcript_json,
        json::escape(transcript_status),
        audio_json
    )
}

fn cmd_watch(opts: &Opts, args: &[String]) -> i32 {
    let mut url = String::new();
    let mut frames_n: usize = 6;
    let mut interval: f64 = 2.0;
    let mut out_dir = PathBuf::from("watch-frames");
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--frames" => { i += 1; frames_n = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(6).clamp(1, 120); }
            "--interval" => { i += 1; interval = args.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(2.0).clamp(0.2, 120.0); }
            "--out" => { i += 1; if let Some(v) = args.get(i) { out_dir = PathBuf::from(v); } }
            a if a.starts_with("--frames=") => frames_n = a[9..].parse().unwrap_or(6),
            a if a.starts_with("--interval=") => interval = a[11..].parse().unwrap_or(2.0),
            a if a.starts_with("--out=") => out_dir = PathBuf::from(&a[6..]),
            a => { if url.is_empty() { url = a.to_string(); } }
        }
        i += 1;
    }
    if !out_dir.is_absolute() {
        out_dir = std::env::current_dir().unwrap_or_default().join(&out_dir);
    }
    if std::fs::create_dir_all(&out_dir).is_err() {
        eprintln!("cariin-cli: cannot create {}", out_dir.display());
        return 1;
    }
    let media_ext = [".mp4", ".webm", ".mov", ".mkv", ".mp3", ".wav", ".m4a", ".ogg"];
    let is_media = media_ext.iter().any(|e| url.to_lowercase().split('?').next().unwrap_or("").ends_with(e));

    if opts.headless {
        if !(is_media && which("ffmpeg")) {
            eprintln!("cariin-cli: watch needs the GUI window to play the video and capture frames; headless only works for a direct media URL when ffmpeg is installed. Start cariin-linux and run without --headless");
            return 1;
        }
        let ext = url.to_lowercase().rsplit('.').next().unwrap_or("mp4").split('?').next().unwrap_or("mp4").to_string();
        let media = out_dir.join(format!("media.{ext}"));
        if !download_to(opts, &normalize_url(&url), &media) {
            eprintln!("cariin-cli: could not download {url}");
            return 1;
        }
        let pattern = out_dir.join("frame-%03d.png");
        let _ = Command::new("ffmpeg")
            .args(["-y", "-i"]).arg(&media)
            .args(["-vf", &format!("fps=1/{interval}"), "-frames:v", &frames_n.to_string()])
            .arg(&pattern)
            .output();
        let mut frames: Vec<String> = Vec::new();
        for n in 1..=frames_n {
            let p = out_dir.join(format!("frame-{n:03}.png"));
            if p.exists() { frames.push(p.display().to_string()); }
        }
        let audio = out_dir.join("audio.wav");
        let has_audio = Command::new("ffmpeg")
            .args(["-y", "-i"]).arg(&media)
            .args(["-vn", "-ar", "16000", "-ac", "1"]).arg(&audio)
            .output().map(|o| o.status.success()).unwrap_or(false) && audio.exists();
        let transcript = if has_audio { whisper_transcribe(&audio, &out_dir) } else { None };
        let status = if transcript.is_some() {
            "transcribed locally with whisper.cpp"
        } else if has_audio {
            "no caption track; audio saved, local transcription needs a whisper.cpp binary and WHISPER_MODEL"
        } else {
            "no caption track and no audio stream"
        };
        println!("{}", watch_json("headless", &url, "", 0.0, &frames, transcript.as_deref(), status, if has_audio { Some(&audio) } else { None }));
        return 0;
    }

    if gui_command("ping").is_none() {
        eprintln!("cariin-cli: watch needs the GUI window, but Cariin is not running; start cariin-linux first");
        return 1;
    }
    if !url.is_empty() {
        let target = normalize_url(&url);
        let (prev_url, _) = gui_active_tab().unwrap_or_default();
        if gui_command(&format!("open-agent {target}")).is_none() {
            eprintln!("cariin-cli: could not open {target}");
            return 1;
        }
        gui_wait_settled(&prev_url, &target);
    }
    let probe = "(()=>{const v=document.querySelector('video');const tracks=[...document.querySelectorAll('track')].map(t=>({src:t.src,kind:t.kind,srclang:t.srclang||'',label:t.label||''}));const links=[...document.querySelectorAll('a[href]')].map(a=>a.href).filter(h=>/\\.(vtt|srt)(\\?|$)/i.test(h));if(!v)return{found:false,title:document.title,url:location.href,tracks,links};try{if(isFinite(v.duration)&&v.duration>1&&v.currentTime>1)v.currentTime=0;}catch(e){}v.muted=true;const p=v.play();if(p&&p.catch)p.catch(()=>{});return{found:true,title:document.title,url:location.href,duration:isFinite(v.duration)?v.duration:0,rs:v.readyState,src:v.currentSrc||v.src||'',tracks,links};})()";
    let (mut page_url, mut title, mut duration, mut media_src) = (String::new(), String::new(), 0.0f64, String::new());
    let mut caption_urls: Vec<String> = Vec::new();
    let mut found = false;
    // The tab state flips to the target URL before the page commits,
    // so a single probe can still read the previous page. Keep
    // probing until the active page is the target (or a video is
    // ready on it) and take title/duration from that page.
    let target_url = if url.is_empty() { String::new() } else { normalize_url(&url) };
    let probe_deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if let Some(v) = gui_eval(probe) {
            if let Some(o) = v.as_obj() {
                let got_url = o.get("url").and_then(JsonVal::as_str).unwrap_or("").to_string();
                let got_title = o.get("title").and_then(JsonVal::as_str).unwrap_or("").to_string();
                let got_found = matches!(o.get("found"), Some(JsonVal::Bool(true)));
                let got_dur = match o.get("duration") { Some(JsonVal::Num(n)) => *n, _ => 0.0 };
                let on_target = target_url.is_empty()
                    || got_url == target_url
                    || got_url.starts_with(&target_url)
                    || target_url.starts_with(&got_url) && !got_url.is_empty();
                if on_target && !got_url.is_empty() {
                    found = got_found;
                    page_url = got_url;
                    if !got_title.is_empty() { title = got_title; }
                    if got_dur > 0.0 { duration = got_dur; }
                    media_src = o.get("src").and_then(JsonVal::as_str).unwrap_or("").into();
                    caption_urls.clear();
                    if let Some(tracks) = o.get("tracks").and_then(JsonVal::as_arr) {
                        for t in tracks {
                            if let Some(src) = t.as_obj().and_then(|m| m.get("src")).and_then(JsonVal::as_str) {
                                if !src.is_empty() { caption_urls.push(src.to_string()); }
                            }
                        }
                    }
                    if let Some(links) = o.get("links").and_then(JsonVal::as_arr) {
                        for l in links {
                            if let Some(h) = l.as_str() { caption_urls.push(h.to_string()); }
                        }
                    }
                    // Done when the video is there with a real title,
                    // or the target page settled without a video.
                    let title_ready = !title.is_empty() && title != "- YouTube";
                    if (found && (title_ready || duration > 0.0)) || std::time::Instant::now() >= probe_deadline {
                        break;
                    }
                }
            }
        }
        if std::time::Instant::now() >= probe_deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    if page_url.is_empty() {
        let (u, t) = gui_active_tab().unwrap_or_default();
        page_url = u;
        if title.is_empty() { title = t; }
    }
    // Wait for the video to actually load and start playing before
    // capturing, so frames are not identical loading screens.
    if found {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let wait_start = std::time::Instant::now();
        let mut stable_title = 0u32;
        let mut last_title = String::new();
        loop {
            let state = gui_eval("(()=>{const v=document.querySelector('video');if(!v)return{rs:-1,title:document.title,url:location.href};if(v.paused){v.muted=true;const p=v.play();if(p&&p.catch)p.catch(()=>{});}return{rs:v.readyState,dur:isFinite(v.duration)?v.duration:0,ct:v.currentTime,paused:v.paused,title:document.title,url:location.href};})()");
            let mut ready = false;
            if let Some(o) = state.as_ref().and_then(|v| v.as_obj()) {
                let rs = match o.get("rs") { Some(JsonVal::Num(n)) => *n, _ => 0.0 };
                if let Some(JsonVal::Num(d)) = o.get("dur") {
                    if *d > 0.0 { duration = *d; }
                }
                if let Some(t) = o.get("title").and_then(JsonVal::as_str) {
                    if !t.is_empty() && t != "- YouTube" { title = t.to_string(); }
                }
                if let Some(u) = o.get("url").and_then(JsonVal::as_str) {
                    if !u.is_empty() { page_url = u.to_string(); }
                }
                ready = rs >= 2.0;
            }
            // Placeholder titles flip to the real one shortly after
            // load; require the same title on consecutive polls.
            if title == last_title && !title.is_empty() && title != "- YouTube" {
                stable_title += 1;
            } else {
                stable_title = 0;
                last_title = title.clone();
            }
            if (ready && stable_title >= 3 && wait_start.elapsed() >= std::time::Duration::from_secs(3)) || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
    // Final metadata refresh from the page the first frame shows.
    if let Some(v) = gui_eval("(()=>{const v=document.querySelector('video');return{title:document.title,url:location.href,dur:v&&isFinite(v.duration)?v.duration:0};})()") {
        if let Some(o) = v.as_obj() {
            if let Some(t) = o.get("title").and_then(JsonVal::as_str) {
                if !t.is_empty() && t != "- YouTube" { title = t.to_string(); }
            }
            if let Some(u) = o.get("url").and_then(JsonVal::as_str) {
                if !u.is_empty() { page_url = u.to_string(); }
            }
            if let Some(JsonVal::Num(d)) = o.get("dur") {
                if *d > 0.0 { duration = *d; }
            }
        }
    }
    // Capture frames while the video plays. Snapshots of a playing
    // video are the heavy part, so keep at least a second between
    // them, retry a failed snapshot once, and stop plainly if the
    // GUI process died instead of reporting empty success.
    let capture_interval = interval.max(1.0);
    let mut frames: Vec<String> = Vec::new();
    for n in 1..=frames_n {
        if gui_command("ping").is_none() {
            eprintln!("cariin-cli: GUI process died during watch after {} frame(s)", frames.len());
            return 1;
        }
        let path = out_dir.join(format!("frame-{n:03}.png"));
        let mut ok = false;
        for attempt in 0..2 {
            let resp = gui_command(&format!("screenshot {}", path.display()));
            ok = resp.as_deref().map(|r| gui_resp_ok(r)).unwrap_or(false) && path.exists();
            if ok { break; }
            if attempt == 0 {
                std::thread::sleep(std::time::Duration::from_millis(600));
            }
        }
        if ok {
            frames.push(path.display().to_string());
        } else {
            eprintln!("cariin-cli: screenshot failed for frame {n}");
        }
        if n < frames_n {
            std::thread::sleep(std::time::Duration::from_secs_f64(capture_interval));
        }
    }
    if frames.is_empty() {
        eprintln!("cariin-cli: watch captured no frames; the GUI page could not be snapshotted");
        return 1;
    }
    let _ = gui_eval("(()=>{const v=document.querySelector('video');if(v)v.pause();return true;})()");

    // Transcript: caption track first, then yt-dlp subtitles, then
    // audio plus local whisper.cpp. Never invent a transcript.
    let mut transcript: Option<PathBuf> = None;
    let mut audio: Option<PathBuf> = None;
    let mut status = String::new();
    for cap in &caption_urls {
        let raw_path = out_dir.join("captions.vtt");
        if download_to(opts, cap, &raw_path) {
            if let Ok(raw) = std::fs::read_to_string(&raw_path) {
                let cleaned = clean_captions(&raw);
                if !cleaned.trim().is_empty() {
                    let tp = out_dir.join("transcript.txt");
                    if std::fs::write(&tp, format!("{cleaned}\n")).is_ok() {
                        transcript = Some(tp);
                        status = "caption track from the page".into();
                        break;
                    }
                }
            }
        }
    }
    if transcript.is_none() && which("yt-dlp") && !page_url.is_empty() {
        let _ = Command::new("yt-dlp")
            .args(["--write-auto-subs", "--write-subs", "--sub-format", "vtt", "--skip-download", "-o"])
            .arg(out_dir.join("sub"))
            .arg(&page_url)
            .output();
        if let Ok(entries) = std::fs::read_dir(&out_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().map(|x| x == "vtt").unwrap_or(false) {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        let cleaned = clean_captions(&raw);
                        if !cleaned.trim().is_empty() {
                            let tp = out_dir.join("transcript.txt");
                            if std::fs::write(&tp, format!("{cleaned}\n")).is_ok() {
                                transcript = Some(tp);
                                status = "subtitles fetched with yt-dlp".into();
                            }
                        }
                    }
                    break;
                }
            }
        }
    }
    if transcript.is_none() {
        let audio_path = out_dir.join("audio.wav");
        let mut got_audio = false;
        if which("yt-dlp") && !page_url.is_empty() {
            got_audio = Command::new("yt-dlp")
                .args(["-x", "--audio-format", "wav", "-o"])
                .arg(out_dir.join("audio.%(ext)s"))
                .arg(&page_url)
                .output().map(|o| o.status.success()).unwrap_or(false) && audio_path.exists();
        }
        if !got_audio && which("ffmpeg") && !media_src.is_empty() && !media_src.starts_with("blob:") {
            got_audio = Command::new("ffmpeg")
                .args(["-y", "-i", &media_src, "-vn", "-ar", "16000", "-ac", "1"])
                .arg(&audio_path)
                .output().map(|o| o.status.success()).unwrap_or(false) && audio_path.exists();
        }
        if got_audio {
            audio = Some(audio_path.clone());
            transcript = whisper_transcribe(&audio_path, &out_dir);
            status = if transcript.is_some() {
                "transcribed locally with whisper.cpp".into()
            } else {
                "no caption track; audio saved, local transcription needs a whisper.cpp binary and WHISPER_MODEL".into()
            };
        } else {
            status = if found {
                "no caption track found, and audio could not be extracted (needs yt-dlp or ffmpeg with a direct media source)".into()
            } else {
                "no video element found on the page; frames show the page as-is".into()
            };
        }
    }
    println!("{}", watch_json("gui", &page_url, &title, duration, &frames, transcript.as_deref(), &status, audio.as_deref()));
    0
}


// ---------------------------------------------------------------------
// SHA-256 (pure Rust, no dependencies), compact output, record, PDF
// reading, credential vault, and page monitoring.
// ---------------------------------------------------------------------

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_encode(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

fn random_bytes(n: usize) -> Vec<u8> {
    use std::io::Read;
    let mut buf = vec![0u8; n];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        if f.read_exact(&mut buf).is_ok() {
            return buf;
        }
    }
    // Fallback only if /dev/urandom is unavailable: mix time and pid.
    let seed = format!(
        "{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        std::process::id()
    );
    let mut out = Vec::new();
    let mut counter = 0u64;
    while out.len() < n {
        out.extend_from_slice(&sha256(format!("{seed}-{counter}").as_bytes()));
        counter += 1;
    }
    out.truncate(n);
    out
}

// Compact text: collapse whitespace, drop repeated lines, and drop
// short boilerplate navigation lines. Markdown headings are kept.
fn compact_text(text: &str) -> String {
    const BOILERPLATE: &[&str] = &[
        "home", "menu", "login", "log in", "sign in", "sign up", "register", "search",
        "next", "previous", "prev", "back", "skip to content", "skip to main content",
        "privacy", "privacy policy", "terms", "terms of service", "cookies", "cookie policy",
        "subscribe", "share", "follow us", "contact", "about", "about us", "sitemap",
        "all rights reserved", "read more", "learn more", "click here", "advertisement",
        "close", "open menu", "toggle navigation", "main menu", "navigation",
    ];
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            continue;
        }
        let lower = line.to_lowercase();
        let bare = lower.trim_matches(|c: char| !c.is_alphanumeric() && c != ' ');
        if BOILERPLATE.contains(&bare) {
            continue;
        }
        let words = line.split_whitespace().count();
        let heading = line.starts_with('#');
        if !heading
            && words <= 3
            && line.chars().count() <= 32
            && !line.ends_with(['.', '!', '?', ':', ';'])
        {
            continue;
        }
        if !seen.insert(lower) {
            continue;
        }
        out.push(line);
    }
    out.join("\n")
}

fn maybe_compact(opts: &Opts, text: &str) -> String {
    if opts.compact {
        compact_text(text)
    } else {
        text.to_string()
    }
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            return args.get(i + 1).cloned();
        }
        if let Some(v) = args[i].strip_prefix(&format!("{name}=")) {
            return Some(v.to_string());
        }
        i += 1;
    }
    None
}

fn positional_args(args: &[String], value_flags: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if value_flags.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with("--") && a.contains('=') {
            i += 1;
            continue;
        }
        if a.starts_with('-') && a.len() > 1 {
            i += 1;
            continue;
        }
        out.push(a.clone());
        i += 1;
    }
    out
}

// Record the GUI page: periodic screenshots combined into mp4 or gif
// with ffmpeg when present. Without ffmpeg the frame folder is left
// in place and the JSON output says so plainly.
fn cmd_record(opts: &Opts, args: &[String]) -> i32 {
    let seconds: f64 = flag_value(args, "--seconds")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(5.0)
        .clamp(0.1, 600.0);
    let interval: f64 = flag_value(args, "--interval")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.0)
        .clamp(0.1, 60.0);
    let out_raw = flag_value(args, "--out").unwrap_or_else(|| "recording.mp4".into());
    let mut out_path = PathBuf::from(&out_raw);
    if !out_path.is_absolute() {
        out_path = std::env::current_dir().unwrap_or_default().join(&out_path);
    }
    let ext = out_path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "mp4" && ext != "gif" {
        out_path.set_extension("mp4");
    }
    let format = out_path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "mp4".into());
    if opts.headless {
        let msg = "record needs the GUI window to capture frames; headless mode has no rendered page. Start cariin-linux and run without --headless";
        println!(
            "{{\"ok\":false,\"error\":{}}}",
            json::escape(msg)
        );
        eprintln!("cariin-cli: {msg}");
        return 1;
    }
    if gui_command("ping").is_none() {
        let msg = "record needs the GUI window, but Cariin is not running; start cariin-linux first";
        println!("{{\"ok\":false,\"error\":{}}}", json::escape(msg));
        eprintln!("cariin-cli: {msg}");
        return 1;
    }
    let stem = out_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "recording".into());
    let frames_dir = out_path.with_file_name(format!("{stem}-frames"));
    if std::fs::create_dir_all(&frames_dir).is_err() {
        eprintln!(
            "cariin-cli: cannot create {}",
            frames_dir.display()
        );
        return 1;
    }
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let frame_count = ((seconds / interval).ceil() as usize + 1).clamp(1, 600);
    let mut frames: Vec<String> = Vec::new();
    for n in 1..=frame_count {
        if gui_command("ping").is_none() {
            eprintln!(
                "cariin-cli: GUI process died during record after {} frame(s)",
                frames.len()
            );
            return 1;
        }
        let path = frames_dir.join(format!("frame-{n:04}.png"));
        let mut ok = false;
        for attempt in 0..2 {
            let resp = gui_command(&format!("screenshot {}", path.display()));
            ok = resp
                .as_deref()
                .map(|r| gui_resp_ok(r))
                .unwrap_or(false)
                && path.exists();
            if ok {
                break;
            }
            if attempt == 0 {
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        }
        if ok {
            frames.push(path.display().to_string());
        } else {
            eprintln!("cariin-cli: screenshot failed for frame {n}");
        }
        if n < frame_count {
            std::thread::sleep(std::time::Duration::from_secs_f64(interval));
        }
    }
    if frames.is_empty() {
        let msg = "record captured no frames; the GUI page could not be snapshotted";
        println!("{{\"ok\":false,\"error\":{}}}", json::escape(msg));
        eprintln!("cariin-cli: {msg}");
        return 1;
    }
    let frames_json: Vec<String> = frames.iter().map(|f| json::escape(f)).collect();
    if !which("ffmpeg") {
        println!(
            "{{\"ok\":true,\"mode\":\"gui\",\"video\":null,\"format\":{},\"frames_dir\":{},\"frames\":[{}],\"frame_count\":{},\"seconds\":{},\"interval\":{},\"note\":{}}}",
            json::escape(&format),
            json::escape(&frames_dir.display().to_string()),
            frames_json.join(","),
            frames.len(),
            seconds,
            interval,
            json::escape("ffmpeg not installed, no video created; frames left in the frames folder")
        );
        return 0;
    }
    let pattern = frames_dir.join("frame-%04d.png");
    let framerate = format!("{:.4}", 1.0 / interval);
    let mut built = false;
    if format == "gif" {
        built = Command::new("ffmpeg")
            .args(["-y", "-framerate", &framerate, "-i"])
            .arg(&pattern)
            .arg(&out_path)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
            && out_path.exists();
    } else {
        for codec in ["libx264", "mpeg4"] {
            built = Command::new("ffmpeg")
                .args(["-y", "-framerate", &framerate, "-i"])
                .arg(&pattern)
                .args(["-c:v", codec, "-pix_fmt", "yuv420p", "-r", "30"])
                .arg(&out_path)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
                && out_path.exists();
            if built {
                break;
            }
        }
    }
    if built {
        let bytes = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
        println!(
            "{{\"ok\":true,\"mode\":\"gui\",\"video\":{},\"format\":{},\"bytes\":{},\"frames_dir\":{},\"frames\":[{}],\"frame_count\":{},\"seconds\":{},\"interval\":{},\"note\":{}}}",
            json::escape(&out_path.display().to_string()),
            json::escape(&format),
            bytes,
            json::escape(&frames_dir.display().to_string()),
            frames_json.join(","),
            frames.len(),
            seconds,
            interval,
            json::escape("video built with ffmpeg; source frames kept in the frames folder")
        );
        0
    } else {
        println!(
            "{{\"ok\":true,\"mode\":\"gui\",\"video\":null,\"format\":{},\"frames_dir\":{},\"frames\":[{}],\"frame_count\":{},\"seconds\":{},\"interval\":{},\"note\":{}}}",
            json::escape(&format),
            json::escape(&frames_dir.display().to_string()),
            frames_json.join(","),
            frames.len(),
            seconds,
            interval,
            json::escape("ffmpeg failed to build the video; frames left in the frames folder")
        );
        0
    }
}

// PDF reading. pdftotext when present; otherwise a fallback that
// inflates FlateDecode streams with python3 zlib when available and
// pulls text-showing strings out of the content streams. The
// fallback misses layout, columns, scanned pages, and some encoded
// fonts, and the output says so.
const PDF_FALLBACK_NOTE: &str = "pdftotext not installed; fallback extraction used, which may miss layout, columns, scanned or image text, and some encoded fonts";

fn pdf_fallback_python(path: &std::path::Path) -> Option<String> {
    if !which("python3") {
        return None;
    }
    let script = r#"
import re, sys, zlib
data = open(sys.argv[1], 'rb').read()
chunks = []
for m in re.finditer(rb'stream\r?\n(.*?)\r?\nendstream', data, re.S):
    raw = m.group(1)
    try:
        chunks.append(zlib.decompress(raw))
    except Exception:
        chunks.append(raw)
if not chunks:
    chunks = [data]
def unescape(s):
    out = bytearray(); i = 0
    while i < len(s):
        c = s[i]
        if c == 92 and i + 1 < len(s):
            n = s[i+1]
            if n in b'nrtbf':
                out.append({110:10,114:13,116:9,98:8,102:12}[n]); i += 2
            elif 48 <= n <= 55:
                j = i + 1; oct_digits = b''
                while j < len(s) and j < i + 4 and 48 <= s[j] <= 55:
                    oct_digits += bytes([s[j]]); j += 1
                out.append(int(oct_digits, 8) & 255); i = j
            elif n in (10, 13):
                i += 2
                if n == 13 and i < len(s) and s[i] == 10: i += 1
            else:
                out.append(n); i += 2
        else:
            out.append(c); i += 1
    return bytes(out)
def decode_text(b):
    if b.startswith(b'\xfe\xff'):
        return b[2:].decode('utf-16-be', 'replace')
    return b.decode('latin-1', 'replace')
lines = []
for chunk in chunks:
    if b'Tj' not in chunk and b'TJ' not in chunk:
        continue
    cur = []
    token_re = re.compile(rb'\((?:\\.|[^\\()])*\)|<([0-9A-Fa-f\s]+)>|\b(Tj|TJ|Td|TD|T\*)\b|(\')|(")')
    pending = []
    for m in token_re.finditer(chunk):
        tok = m.group(0)
        if tok.startswith(b'('):
            pending.append(decode_text(unescape(tok[1:-1])))
        elif tok.startswith(b'<'):
            hexs = re.sub(rb'\s', b'', m.group(1) or b'')
            if len(hexs) % 2: hexs += b'0'
            try: pending.append(decode_text(bytes.fromhex(hexs.decode())))
            except Exception: pass
        elif m.group(2) in (b'Tj', b'TJ') or m.group(3) or m.group(4):
            if pending:
                cur.append(''.join(pending)); pending = []
        elif m.group(2) in (b'Td', b'TD', b'T*'):
            if cur:
                lines.append(' '.join(cur)); cur = []
    if pending:
        cur.append(''.join(pending))
    if cur:
        lines.append(' '.join(cur))
print('\n'.join(l.strip() for l in lines if l.strip()))
"#;
    let out = Command::new("python3")
        .arg("-c")
        .arg(script)
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn pdf_fallback_raw(path: &std::path::Path) -> String {
    let data = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&data).to_string();
    let bytes = text.as_bytes();
    let mut lines: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'(' {
            i += 1;
            continue;
        }
        let mut value = String::new();
        let mut depth = 1i32;
        i += 1;
        while i < bytes.len() && depth > 0 {
            match bytes[i] {
                b'\\' if i + 1 < bytes.len() => {
                    let esc = bytes[i + 1];
                    value.push(match esc {
                        b'n' | b'r' => '\n',
                        b't' => '\t',
                        other => other as char,
                    });
                    i += 2;
                }
                b'(' => {
                    depth += 1;
                    value.push('(');
                    i += 1;
                }
                b')' => {
                    depth -= 1;
                    if depth > 0 {
                        value.push(')');
                    }
                    i += 1;
                }
                c => {
                    value.push(c as char);
                    i += 1;
                }
            }
        }
        let tail: String = text[i..].chars().take(12).collect();
        if tail.contains("Tj") || tail.contains("TJ") {
            let clean = value.split_whitespace().collect::<Vec<_>>().join(" ");
            if !clean.is_empty() {
                lines.push(clean);
            }
        }
    }
    lines.join("\n")
}

// Returns (text, source, note). Source is pdf-pdftotext or
// pdf-fallback; note is set for the fallback path.
fn extract_pdf_text(path: &std::path::Path) -> (String, &'static str, Option<&'static str>) {
    if which("pdftotext") {
        if let Ok(out) = Command::new("pdftotext")
            .args(["-layout"])
            .arg(path)
            .arg("-")
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !text.is_empty() {
                    return (text, "pdf-pdftotext", None);
                }
            }
        }
    }
    if let Some(text) = pdf_fallback_python(path) {
        return (text, "pdf-fallback", Some(PDF_FALLBACK_NOTE));
    }
    let text = pdf_fallback_raw(path);
    (text, "pdf-fallback", Some(PDF_FALLBACK_NOTE))
}

fn print_pdf_result(opts: &Opts, text: &str, source: &str, note: Option<&str>) {
    let text = maybe_compact(opts, text.trim());
    if let Some(note) = note {
        eprintln!("cariin-cli: note: {note}");
    }
    if opts.json {
        let note_json = note.map(json::escape).unwrap_or_else(|| "null".into());
        println!(
            "{{\"ok\":true,\"source\":{},\"note\":{},\"text\":{}}}",
            json::escape(source),
            note_json,
            json::escape(&text)
        );
    } else {
        println!("{text}");
    }
}

fn read_pdf_file(opts: &Opts, path: &std::path::Path) -> i32 {
    let (text, source, note) = extract_pdf_text(path);
    if text.trim().is_empty() {
        eprintln!(
            "cariin-cli: no text could be extracted from {} (scanned or image-only PDF?)",
            path.display()
        );
        if let Some(note) = note {
            eprintln!("cariin-cli: note: {note}");
        }
        return 1;
    }
    print_pdf_result(opts, &text, source, note);
    0
}

fn download_binary(opts: &Opts, url: &str, dest: &std::path::Path) -> Result<String, String> {
    check_allowed(opts, url)?;
    let mut cmd = curl_base(opts);
    cmd.args(["-fL", "-o"]).arg(dest).args([
        "-w",
        "%{content_type}",
        url,
    ]);
    let out = cmd.output().map_err(|e| format!("curl failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "fetch failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn read_pdf_url(opts: &Opts, url: &str) -> i32 {
    let dir = cli_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join("read-download.pdf");
    match download_binary(opts, url, &dest) {
        Ok(_) => {
            let code = read_pdf_file(opts, &dest);
            let _ = std::fs::remove_file(&dest);
            code
        }
        Err(e) => {
            eprintln!("cariin-cli: {e}");
            1
        }
    }
}

fn is_pdf_target(raw: &str) -> bool {
    let path = raw.split(['?', '#']).next().unwrap_or(raw);
    path.to_lowercase().ends_with(".pdf")
}

// Credential vault. Passwords are encrypted with a SHA-256 keystream
// keyed by a machine-local secret file (vault.key, mode 0600) and a
// random nonce per entry. This is local obfuscation-grade encryption
// tied to the key file: anyone who can read both vault.json and
// vault.key can decrypt. Passwords are never printed.
fn vault_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("CARIIN_VAULT_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".dgxo/cariin")
}

fn vault_key() -> Result<Vec<u8>, String> {
    let dir = vault_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join("vault.key");
    if let Ok(existing) = std::fs::read(&path) {
        if existing.len() >= 16 {
            return Ok(existing);
        }
    }
    let key = random_bytes(32);
    std::fs::write(&path, &key).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(key)
}

struct VaultEntry {
    name: String,
    username: String,
    nonce: String,
    ciphertext: String,
    mac: String,
}

fn vault_load() -> Vec<VaultEntry> {
    let path = vault_dir().join("vault.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Some(val) = json::parse(&raw) else {
        return Vec::new();
    };
    let Some(entries) = val
        .as_obj()
        .and_then(|o| o.get("entries"))
        .and_then(JsonVal::as_arr)
    else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|e| {
            let o = e.as_obj()?;
            let get = |k: &str| o.get(k).and_then(JsonVal::as_str).unwrap_or("").to_string();
            Some(VaultEntry {
                name: get("name"),
                username: get("username"),
                nonce: get("nonce"),
                ciphertext: get("ciphertext"),
                mac: get("mac"),
            })
        })
        .filter(|e| !e.name.is_empty())
        .collect()
}

fn vault_save(entries: &[VaultEntry]) -> Result<(), String> {
    let dir = vault_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let parts: Vec<String> = entries
        .iter()
        .map(|e| {
            format!(
                "{{\"name\":{},\"username\":{},\"nonce\":{},\"ciphertext\":{},\"mac\":{}}}",
                json::escape(&e.name),
                json::escape(&e.username),
                json::escape(&e.nonce),
                json::escape(&e.ciphertext),
                json::escape(&e.mac)
            )
        })
        .collect();
    let body = format!(
        "{{\"version\":1,\"note\":{},\"entries\":[{}]}}\n",
        json::escape(
            "local obfuscation-grade encryption tied to vault.key; anyone with both files can decrypt"
        ),
        parts.join(",")
    );
    let path = dir.join("vault.json");
    std::fs::write(&path, body).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn vault_crypt(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut counter = 0u64;
    while out.len() < data.len() {
        let mut block_input = Vec::new();
        block_input.extend_from_slice(key);
        block_input.extend_from_slice(nonce);
        block_input.extend_from_slice(&counter.to_be_bytes());
        let block = sha256(&block_input);
        for b in block {
            if out.len() < data.len() {
                out.push(data[out.len()] ^ b);
            }
        }
        counter += 1;
    }
    out
}

fn vault_mac(key: &[u8], nonce: &[u8], plaintext: &[u8]) -> String {
    let mut input = Vec::new();
    input.extend_from_slice(b"cariin-vault-mac");
    input.extend_from_slice(key);
    input.extend_from_slice(nonce);
    input.extend_from_slice(plaintext);
    sha256_hex(&input)
}

fn read_password_input() -> Option<String> {
    if let Ok(pw) = std::env::var("CARIIN_VAULT_PASSWORD") {
        if !pw.is_empty() {
            return Some(pw);
        }
    }
    use std::io::IsTerminal;
    let tty = std::io::stdin().is_terminal();
    if tty {
        eprint!("Password: ");
        let _ = std::io::stderr().flush();
        let _ = Command::new("stty").arg("-echo").status();
    }
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line);
    if tty {
        let _ = Command::new("stty").arg("echo").status();
        eprintln!();
    }
    if read.is_err() {
        return None;
    }
    let pw = line.trim_end_matches(['\r', '\n']).to_string();
    if pw.is_empty() {
        None
    } else {
        Some(pw)
    }
}

fn cmd_vault(opts: &Opts, args: &[String]) -> i32 {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "set" => {
            let (Some(name), Some(username)) = (args.get(1), args.get(2)) else {
                eprintln!("cariin-cli: usage vault set <name> <username> (password from CARIIN_VAULT_PASSWORD or stdin)");
                return 1;
            };
            let Some(password) = read_password_input() else {
                eprintln!("cariin-cli: no password given (set CARIIN_VAULT_PASSWORD or pipe it on stdin)");
                return 1;
            };
            let key = match vault_key() {
                Ok(k) => k,
                Err(e) => {
                    eprintln!("cariin-cli: {e}");
                    return 1;
                }
            };
            let nonce = random_bytes(16);
            let ciphertext = vault_crypt(&key, &nonce, password.as_bytes());
            let entry = VaultEntry {
                name: name.clone(),
                username: username.clone(),
                nonce: hex_encode(&nonce),
                ciphertext: hex_encode(&ciphertext),
                mac: vault_mac(&key, &nonce, password.as_bytes()),
            };
            let mut entries = vault_load();
            entries.retain(|e| e.name != entry.name);
            entries.push(entry);
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            match vault_save(&entries) {
                Ok(()) => {
                    if opts.json {
                        println!(
                            "{{\"ok\":true,\"vault\":{},\"username\":{},\"stored\":true}}",
                            json::escape(name),
                            json::escape(username)
                        );
                    } else {
                        println!("stored vault entry {name} for {username}");
                    }
                    0
                }
                Err(e) => {
                    eprintln!("cariin-cli: {e}");
                    1
                }
            }
        }
        "list" => {
            let mut entries = vault_load();
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            if opts.json {
                let parts: Vec<String> = entries
                    .iter()
                    .map(|e| {
                        format!(
                            "{{\"name\":{},\"username\":{}}}",
                            json::escape(&e.name),
                            json::escape(&e.username)
                        )
                    })
                    .collect();
                println!("{{\"ok\":true,\"entries\":[{}]}}", parts.join(","));
            } else if entries.is_empty() {
                println!("vault is empty");
            } else {
                for e in &entries {
                    println!("{} {}", e.name, e.username);
                }
            }
            0
        }
        "remove" | "delete" => {
            let Some(name) = args.get(1) else {
                eprintln!("cariin-cli: usage vault remove <name>");
                return 1;
            };
            let mut entries = vault_load();
            let before = entries.len();
            entries.retain(|e| &e.name != name);
            if entries.len() == before {
                eprintln!("cariin-cli: no vault entry named {name}");
                return 1;
            }
            match vault_save(&entries) {
                Ok(()) => {
                    println!("{{\"ok\":true,\"removed\":{}}}", json::escape(name));
                    0
                }
                Err(e) => {
                    eprintln!("cariin-cli: {e}");
                    1
                }
            }
        }
        "fill" => {
            let Some(name) = args.get(1) else {
                eprintln!("cariin-cli: usage vault fill <name>");
                return 1;
            };
            let entries = vault_load();
            let Some(entry) = entries.iter().find(|e| &e.name == name) else {
                eprintln!("cariin-cli: no vault entry named {name}");
                return 1;
            };
            let key = match vault_key() {
                Ok(k) => k,
                Err(e) => {
                    eprintln!("cariin-cli: {e}");
                    return 1;
                }
            };
            let (Some(nonce), Some(ciphertext)) =
                (hex_decode(&entry.nonce), hex_decode(&entry.ciphertext))
            else {
                eprintln!("cariin-cli: vault entry {name} is corrupt");
                return 1;
            };
            let plain = vault_crypt(&key, &nonce, &ciphertext);
            if vault_mac(&key, &nonce, &plain) != entry.mac {
                eprintln!(
                    "cariin-cli: vault entry {name} failed its integrity check (wrong vault.key?)"
                );
                return 1;
            }
            let password = String::from_utf8_lossy(&plain).to_string();
            let username = entry.username.clone();
            if !opts.headless && gui_command("ping").is_some() {
                let js = format!(
                    "(()=>{{const u={},p={};const set=(el,v)=>{{if(!el)return false;const proto=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;const d=Object.getOwnPropertyDescriptor(proto,'value');if(d&&d.set)d.set.call(el,v);else el.value=v;el.dispatchEvent(new Event('input',{{bubbles:true}}));el.dispatchEvent(new Event('change',{{bubbles:true}}));return true;}};const pass=document.querySelector('input[type=\"password\"]');let user=document.querySelector('input[autocomplete=\"username\"],input[autocomplete=\"email\"],input[type=\"email\"]');if(!user){{const inputs=[...document.querySelectorAll('input')].filter(el=>['text','email','tel',''].includes((el.type||'').toLowerCase()));user=inputs.find(el=>/user|email|login|account/i.test((el.name||'')+' '+(el.id||'')+' '+(el.placeholder||'')))||inputs[0]||null;}}return{{filled_user:set(user,u),filled_pass:set(pass,p)}};}})()",
                    json::escape(&username),
                    json::escape(&password)
                );
                match gui_eval(&js) {
                    Some(val) => {
                        let obj = val.as_obj();
                        let filled_user = obj
                            .and_then(|o| o.get("filled_user"))
                            .map(|v| matches!(v, JsonVal::Bool(true)))
                            .unwrap_or(false);
                        let filled_pass = obj
                            .and_then(|o| o.get("filled_pass"))
                            .map(|v| matches!(v, JsonVal::Bool(true)))
                            .unwrap_or(false);
                        if filled_pass {
                            println!(
                                "{{\"ok\":true,\"mode\":\"gui\",\"vault\":{},\"filled_user\":{},\"filled_pass\":true}}",
                                json::escape(name),
                                filled_user
                            );
                            return 0;
                        }
                        eprintln!(
                            "cariin-cli: no password field found on the active GUI page for vault entry {name}"
                        );
                        return 1;
                    }
                    None => {
                        eprintln!(
                            "cariin-cli: could not fill the active GUI page for vault entry {name}"
                        );
                        return 1;
                    }
                }
            }
            // Headless: fill the session form fields so submit can send
            // them. The password goes into the session state file only,
            // never to stdout or stderr.
            let Some(mut session) = load_session() else {
                eprintln!(
                    "cariin-cli: vault fill needs the GUI window or a headless page with a login form; run open <url> first or start cariin-linux"
                );
                return 1;
            };
            let pass_idx = session
                .items
                .iter()
                .position(|it| it.kind == "input" && it.input_type == "password");
            let Some(pass_idx) = pass_idx else {
                eprintln!(
                    "cariin-cli: no password field on the current headless page for vault entry {name}"
                );
                return 1;
            };
            let user_idx = session.items.iter().position(|it| {
                it.kind == "input"
                    && it.input_type != "password"
                    && (it.input_type == "email"
                        || ["user", "email", "login", "account"]
                            .iter()
                            .any(|w| {
                                it.name.to_lowercase().contains(w)
                                    || it.label.to_lowercase().contains(w)
                            }))
            });
            session.fills.retain(|(i, _)| *i != pass_idx && Some(*i) != user_idx);
            if let Some(idx) = user_idx {
                session.fills.push((idx, username.clone()));
            }
            session.fills.push((pass_idx, password));
            save_session(&session);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(
                    cli_data_dir().join("session.json"),
                    std::fs::Permissions::from_mode(0o600),
                );
            }
            println!(
                "{{\"ok\":true,\"mode\":\"headless\",\"vault\":{},\"filled_user\":{},\"filled_pass\":true,\"note\":\"session form fields filled; run submit to send\"}}",
                json::escape(name),
                user_idx.is_some()
            );
            0
        }
        _ => {
            eprintln!("cariin-cli: usage vault set <name> <username> | vault list | vault fill <name> | vault remove <name>");
            1
        }
    }
}

// Monitor a page or local file: fetch periodically, hash the
// normalized text, and print one JSON line per check. Exits 0 when a
// change is detected or the check count is exhausted.
fn normalize_monitor_text(text: &str) -> String {
    text.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn fetch_monitor_text(opts: &Opts, target: &str) -> Result<String, String> {
    let local_path = if let Some(p) = target.strip_prefix("file://") {
        Some(PathBuf::from(p))
    } else if !target.starts_with("http://") && !target.starts_with("https://") {
        let p = PathBuf::from(target);
        if p.exists() {
            Some(p)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(path) = local_path {
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let text = if looks_like_html(&raw) {
            readable_text(&raw)
        } else {
            raw
        };
        return Ok(normalize_monitor_text(&text));
    }
    let url = normalize_url(target);
    let fetched = fetch_full(opts, &url, None)?;
    if fetched.status >= 400 {
        return Err(format!("fetch failed with HTTP {}", fetched.status));
    }
    let text = if looks_like_html(&fetched.body) {
        readable_text(&fetched.body)
    } else {
        fetched.body.clone()
    };
    Ok(normalize_monitor_text(&text))
}

fn diff_sample(old: &str, new: &str) -> (Vec<String>, Vec<String>, usize, usize) {
    let old_lines: std::collections::HashSet<&str> = old.lines().collect();
    let new_lines: std::collections::HashSet<&str> = new.lines().collect();
    let truncate = |l: &str| -> String {
        if l.chars().count() > 200 {
            format!("{}...", l.chars().take(200).collect::<String>())
        } else {
            l.to_string()
        }
    };
    let added: Vec<String> = new
        .lines()
        .filter(|l| !old_lines.contains(l))
        .map(truncate)
        .collect();
    let removed: Vec<String> = old
        .lines()
        .filter(|l| !new_lines.contains(l))
        .map(truncate)
        .collect();
    let added_count = added.len();
    let removed_count = removed.len();
    (
        added.into_iter().take(5).collect(),
        removed.into_iter().take(5).collect(),
        added_count,
        removed_count,
    )
}

fn cmd_monitor(opts: &Opts, args: &[String]) -> i32 {
    let interval: f64 = flag_value(args, "--interval")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(10.0)
        .clamp(0.0, 3600.0);
    let count: usize = flag_value(args, "--count")
        .and_then(|v| v.parse().ok())
        .unwrap_or(6)
        .clamp(1, 10000);
    let timeout: f64 = flag_value(args, "--timeout")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.0)
        .clamp(0.0, 86400.0);
    let positional = positional_args(args, &["--interval", "--count", "--timeout"]);
    let Some(target) = positional.first() else {
        eprintln!("cariin-cli: usage monitor <url> [--interval S] [--count N] [--timeout S]");
        return 1;
    };
    let started = std::time::Instant::now();
    let mut baseline: Option<(String, String)> = None;
    let mut successes = 0usize;
    for check in 1..=count {
        if check > 1 {
            if timeout > 0.0 && started.elapsed().as_secs_f64() + interval > timeout {
                println!(
                    "{{\"ok\":true,\"url\":{},\"check\":{},\"count\":{},\"changed\":false,\"timeout\":true,\"note\":\"overall timeout reached before the next check\"}}",
                    json::escape(target),
                    check - 1,
                    count
                );
                return 0;
            }
            std::thread::sleep(std::time::Duration::from_secs_f64(interval));
        }
        match fetch_monitor_text(opts, target) {
            Ok(text) => {
                successes += 1;
                let hash = sha256_hex(text.as_bytes());
                match &baseline {
                    None => {
                        println!(
                            "{{\"ok\":true,\"url\":{},\"check\":{},\"count\":{},\"changed\":false,\"baseline\":true,\"hash\":{},\"added\":[],\"removed\":[],\"added_count\":0,\"removed_count\":0}}",
                            json::escape(target),
                            check,
                            count,
                            json::escape(&hash)
                        );
                        baseline = Some((text, hash));
                    }
                    Some((old_text, old_hash)) => {
                        if &hash == old_hash {
                            println!(
                                "{{\"ok\":true,\"url\":{},\"check\":{},\"count\":{},\"changed\":false,\"hash\":{},\"previous_hash\":{},\"added\":[],\"removed\":[],\"added_count\":0,\"removed_count\":0}}",
                                json::escape(target),
                                check,
                                count,
                                json::escape(&hash),
                                json::escape(old_hash)
                            );
                        } else {
                            let (added, removed, added_count, removed_count) =
                                diff_sample(old_text, &text);
                            let added_json: Vec<String> =
                                added.iter().map(|l| json::escape(l)).collect();
                            let removed_json: Vec<String> =
                                removed.iter().map(|l| json::escape(l)).collect();
                            println!(
                                "{{\"ok\":true,\"url\":{},\"check\":{},\"count\":{},\"changed\":true,\"hash\":{},\"previous_hash\":{},\"added\":[{}],\"removed\":[{}],\"added_count\":{},\"removed_count\":{}}}",
                                json::escape(target),
                                check,
                                count,
                                json::escape(&hash),
                                json::escape(old_hash),
                                added_json.join(","),
                                removed_json.join(","),
                                added_count,
                                removed_count
                            );
                            return 0;
                        }
                    }
                }
            }
            Err(e) => {
                println!(
                    "{{\"ok\":false,\"url\":{},\"check\":{},\"count\":{},\"changed\":false,\"error\":{}}}",
                    json::escape(target),
                    check,
                    count,
                    json::escape(&e)
                );
                if baseline.is_none() && check == count {
                    return 1;
                }
            }
        }
        let _ = std::io::stdout().flush();
    }
    if successes == 0 {
        1
    } else {
        0
    }
}


fn dispatch(opts: &Opts, verb: &str, rest: &[String]) -> i32 {
    let mut owned_opts = opts.clone();
    let mut owned_rest: Vec<String> = rest.to_vec();
    if matches!(
        verb,
        "read" | "page" | "text" | "snapshot" | "markdown" | "readable"
    ) && owned_rest.iter().any(|a| a == "--compact")
    {
        owned_opts.compact = true;
        owned_rest.retain(|a| a != "--compact");
    }
    if matches!(verb, "record" | "monitor" | "vault") {
        owned_rest.retain(|a| {
            if a == "--json" {
                owned_opts.json = true;
                false
            } else if a == "--headless" {
                owned_opts.headless = true;
                false
            } else if a == "--compact" {
                owned_opts.compact = true;
                false
            } else {
                true
            }
        });
    }
    if verb == "click" {
        owned_rest.retain(|a| {
            if a == "--cursor" {
                owned_opts.cursor = Some(true);
                false
            } else if a == "--no-cursor" {
                owned_opts.cursor = Some(false);
                false
            } else if a == "--trusted" {
                owned_opts.trusted = true;
                false
            } else if a == "--no-trusted" {
                owned_opts.trusted = false;
                false
            } else {
                true
            }
        });
    }
    let opts = &owned_opts;
    let rest: &[String] = &owned_rest;
    if verb == "watch" {
        return cmd_watch(opts, rest);
    }
    if verb == "record" {
        return cmd_record(opts, rest);
    }
    if verb == "monitor" {
        return cmd_monitor(opts, rest);
    }
    if verb == "vault" {
        return cmd_vault(opts, rest);
    }
    // GUI open always lands in the agent tab; --agent is accepted
    // for compatibility but no longer changes anything.
    if verb == "open" {
        let parts: Vec<String> = rest
            .iter()
            .filter(|a| a.as_str() != "--agent")
            .cloned()
            .collect();
        if parts.is_empty() {
            eprintln!("cariin-cli: usage open --agent <url>");
            return 1;
        }
        let target = normalize_url(&parts.join(" "));
        if let Err(e) = check_allowed(opts, &target) {
            eprintln!("cariin-cli: {e}");
            return 1;
        }
        if opts.headless || gui_command("ping").is_none() {
            return headless(opts, "open", &parts);
        }
        let (prev_url, _) = gui_active_tab().unwrap_or_default();
        let Some(resp) = gui_command(&format!("open-agent {target}")) else {
            eprintln!("cariin-cli: GUI stopped responding to open-agent");
            return 1;
        };
        let ok = json::parse(&resp)
            .and_then(|v| v.as_obj().and_then(|o| o.get("ok").cloned()))
            .map(|v| matches!(v, JsonVal::Bool(true)))
            .unwrap_or(false);
        if !ok {
            let err = json::parse(&resp)
                .and_then(|v| {
                    v.as_obj()
                        .and_then(|o| o.get("error"))
                        .and_then(JsonVal::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| resp.clone());
            eprintln!("cariin-cli: open-agent failed: {err}");
            return 1;
        }
        let (url, title) = gui_wait_settled_agent("", &target, true)
            .unwrap_or_else(|| (target.clone(), String::new()));
        println!(
            "{{\"ok\":true,\"mode\":\"gui\",\"agent\":true,\"url\":{},\"title\":{}}}",
            json::escape(&url),
            json::escape(&title)
        );
        return 0;
    }
    if matches!(verb, "eval" | "screenshot") {
        if opts.headless {
            eprintln!(
                "cariin-cli: {verb} needs the GUI window, headless mode has no JavaScript engine or rendered page; start cariin-linux and run without --headless"
            );
            return 1;
        }
        let cmd = if verb == "eval" {
            if rest.is_empty() {
                eprintln!("cariin-cli: usage eval <js>");
                return 1;
            }
            format!("eval {}", rest.join(" "))
        } else {
            let raw = rest.first().map(String::as_str).unwrap_or("screenshot.png");
            let path = std::path::Path::new(raw);
            let abs = if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir().unwrap_or_default().join(path)
            };
            format!("screenshot {}", abs.display())
        };
        let Some(resp) = gui_command(&cmd) else {
            eprintln!(
                "cariin-cli: {verb} needs the GUI window, but Cariin is not running; start cariin-linux first"
            );
            return 1;
        };
        let ok = json::parse(&resp)
            .and_then(|v| v.as_obj().and_then(|o| o.get("ok").cloned()))
            .map(|v| matches!(v, JsonVal::Bool(true)))
            .unwrap_or(false);
        if ok {
            println!("{resp}");
            return 0;
        }
        let err = json::parse(&resp)
            .and_then(|v| {
                v.as_obj()
                    .and_then(|o| o.get("error"))
                    .and_then(JsonVal::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| resp.clone());
        eprintln!("cariin-cli: {err}");
        return 1;
    }
    let gui_verbs = ["ping", "open", "snapshot", "page", "click", "tabs"];
    let filtered_snapshot = matches!(verb, "snapshot" | "page")
        && (opts.compact
            || rest.iter().any(|a| matches!(a.as_str(), "-i" | "-c" | "--interactive" | "--compact" | "-ic" | "-ci")));
    let network_opts = !opts.session.is_empty()
        || !opts.headers.is_empty()
        || !opts.proxy.is_empty()
        || opts.retry > 0
        || !opts.allowed_domains.is_empty();
    if verb == "open" && !opts.allowed_domains.is_empty() {
        if let Err(e) = check_allowed(opts, &normalize_url(&rest.join(" "))) {
            eprintln!("cariin-cli: {e}");
            return 1;
        }
    }
    if !opts.headless && filtered_snapshot && !network_opts {
        if let Some(resp) = gui_command("snapshot") {
            let interactive = rest
                .iter()
                .any(|a| matches!(a.as_str(), "-i" | "--interactive" | "-ic" | "-ci"));
            let compact = opts.compact
                || rest
                    .iter()
                    .any(|a| matches!(a.as_str(), "-c" | "--compact" | "-ic" | "-ci"));
            if let Some(val) = json::parse(&resp) {
                if let Some(items) = val
                    .as_obj()
                    .and_then(|o| o.get("refs").or_else(|| o.get("items")))
                    .and_then(JsonVal::as_arr)
                {
                    let mut kept: Vec<String> = Vec::new();
                    let mut seen_items: Vec<String> = Vec::new();
                    for item in items {
                        let Some(o) = item.as_obj() else { continue };
                        let kind = o.get("kind").and_then(JsonVal::as_str).unwrap_or("");
                        let label = o.get("label").and_then(JsonVal::as_str).unwrap_or("");
                        if interactive && !matches!(kind, "link" | "button" | "input") {
                            continue;
                        }
                        if compact && kind == "text" && label.split_whitespace().count() < 4 {
                            continue;
                        }
                        if compact {
                            let url0 = o
                                .get("url")
                                .and_then(JsonVal::as_str)
                                .or_else(|| o.get("href").and_then(JsonVal::as_str))
                                .unwrap_or("");
                            let key = format!(
                                "{kind}|{}|{url0}",
                                label
                                    .split_whitespace()
                                    .collect::<Vec<_>>()
                                    .join(" ")
                                    .to_lowercase()
                            );
                            if seen_items.contains(&key) {
                                continue;
                            }
                            seen_items.push(key);
                        }
                        let r = o.get("ref").and_then(JsonVal::as_str).unwrap_or("");
                        let url = o
                            .get("url")
                            .and_then(JsonVal::as_str)
                            .or_else(|| o.get("href").and_then(JsonVal::as_str))
                            .unwrap_or("");
                        if opts.json {
                            kept.push(format!(
                                "{{\"ref\":{},\"kind\":{},\"label\":{},\"href\":{}}}",
                                json::escape(r),
                                json::escape(kind),
                                json::escape(label),
                                json::escape(url)
                            ));
                        } else if url.is_empty() {
                            kept.push(format!("{r} {kind} \"{label}\""));
                        } else {
                            kept.push(format!("{r} {kind} \"{label}\" {url}"));
                        }
                    }
                    if opts.json {
                        println!("{{\"ok\":true,\"items\":[{}]}}", kept.join(","));
                    } else {
                        for line in kept {
                            println!("{line}");
                        }
                    }
                    return 0;
                }
            }
        }
    }
    if !opts.headless && !filtered_snapshot && !network_opts {
        let read_verbs = [
            "text", "links", "images", "meta", "find", "get", "stats", "outline",
        ];
        let read_no_url = matches!(verb, "read" | "markdown" | "readable")
            && rest.iter().all(|a| a.starts_with('-'));
        if read_verbs.contains(&verb) || read_no_url {
            if let Some(code) = gui_read(opts, verb, rest) {
                return code;
            }
        }
    }
    if !opts.headless && !filtered_snapshot && !network_opts && gui_verbs.contains(&verb) {
        let cmd = if verb == "click" && !rest.is_empty() {
            format!(
                "click {}{}{}",
                match opts.cursor { Some(true) => "--cursor ", Some(false) => "--no-cursor ", None => "" },
                if opts.trusted { "--trusted " } else { "--no-trusted " },
                rest.join(" ")
            )
        } else if rest.is_empty() {
            verb.to_string()
        } else {
            format!("{verb} {}", rest.join(" "))
        };
        let (prev_url, prev_title) = gui_active_tab().unwrap_or_default();
        let click_prev_items = if verb == "click" {
            gui_page_items().unwrap_or_default()
        } else {
            Vec::new()
        };
        let click_expected = if verb == "click" {
            gui_click_expected(rest.first().map(String::as_str).unwrap_or(""), &prev_url, &click_prev_items)
        } else {
            None
        };
        if let Some(resp) = gui_command(&cmd) {
            let ok = json::parse(&resp)
                .and_then(|v| v.as_obj().and_then(|o| o.get("ok").cloned()))
                .map(|v| matches!(v, JsonVal::Bool(true)))
                .unwrap_or(false);
            if ok && (verb == "open" || verb == "click") {
                let settled = if verb == "open" {
                    gui_wait_settled(&prev_url, &normalize_url(&rest.join(" ")))
                } else {
                    gui_wait_click(
                        &prev_url,
                        &prev_title,
                        &gui_items_signature(&click_prev_items),
                        click_expected.as_deref(),
                    )
                };
                if let Some((url, title)) = settled {
                    let extra = if verb == "click" {
                        let parsed = json::parse(&resp);
                        let trusted = parsed.as_ref()
                            .and_then(|v| v.as_obj().and_then(|o| o.get("trusted").cloned()))
                            .map(|v| matches!(v, JsonVal::Bool(true)));
                        let via = parsed.as_ref()
                            .and_then(|v| v.as_obj().and_then(|o| o.get("via").cloned()))
                            .and_then(|v| v.as_str().map(str::to_string));
                        match (trusted, via) {
                            (Some(t), Some(v)) => format!(",\"trusted\":{},\"via\":{}", t, json::escape(&v)),
                            _ => String::new(),
                        }
                    } else { String::new() };
                    println!("{{\"ok\":true,\"mode\":\"gui\",\"url\":{},\"title\":{}{}}}",
                        json::escape(&url), json::escape(&title), extra);
                    return 0;
                }
            }
            return print_gui_response(verb, &resp, opts);
        }
    }
    headless(opts, verb, rest)
}

fn cmd_batch(opts: &Opts, args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("cariin-cli: usage batch \"cmd\" \"cmd\" ...");
        return 1;
    }
    for line in args {
        let parts = split_command_line(line);
        let Some((verb, rest)) = parts.split_first() else {
            continue;
        };
        if verb == "batch" {
            eprintln!("cariin-cli: batch cannot nest inside batch");
            return 1;
        }
        let mut sub_opts = opts.clone();
        let mut sub_args: Vec<String> = Vec::new();
        let mut i = 0usize;
        let mut seen_verb = false;
        let mut sub_verb = verb.clone();
        let raw: Vec<String> = std::iter::once(verb.clone())
            .chain(rest.iter().cloned())
            .collect();
        while i < raw.len() {
            let a = &raw[i];
            if !seen_verb {
                match a.as_str() {
                    "--headless" => sub_opts.headless = true,
                    "--json" => sub_opts.json = true,
                    "--compact" | "-c" => sub_opts.compact = true,
                    "--cursor" => sub_opts.cursor = Some(true),
                    "--no-cursor" => sub_opts.cursor = Some(false),
                    "--trusted" => sub_opts.trusted = true,
                    "--no-trusted" => sub_opts.trusted = false,
                    "--ua" | "--session" | "--header" | "--proxy" | "--retry"
                    | "--allowed-domains" | "--max-output" => {
                        if let Some(value) = raw.get(i + 1) {
                            apply_global_flag(&mut sub_opts, a, value);
                            i += 1;
                        }
                    }
                    _ if a.contains('=') && a.starts_with("--") => {
                        let (flag, value) = a.split_once('=').unwrap();
                        apply_global_flag(&mut sub_opts, flag, value);
                    }
                    _ => {
                        seen_verb = true;
                        sub_verb = a.clone();
                    }
                }
            } else {
                sub_args.push(a.clone());
            }
            i += 1;
        }
        let code = dispatch(&sub_opts, &sub_verb, &sub_args);
        if code != 0 {
            eprintln!("cariin-cli: batch stopped at: {line}");
            return code;
        }
    }
    0
}

fn apply_global_flag(opts: &mut Opts, flag: &str, value: &str) {
    match flag {
        "--ua" => opts.ua = value.to_string(),
        "--session" => {
            opts.session = value.to_string();
            set_session_dir(value);
        }
        "--header" => opts.headers.push(value.to_string()),
        "--proxy" => opts.proxy = value.to_string(),
        "--retry" => opts.retry = value.parse().unwrap_or(0),
        "--allowed-domains" => {
            opts.allowed_domains = value
                .split(',')
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty())
                .collect()
        }
        "--max-output" => opts.max_output = value.parse().unwrap_or(0),
        _ => {}
    }
}

fn set_session_dir(name: &str) {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let safe = safe.trim_matches('.');
    if safe.is_empty() || safe == ".." {
        return;
    }
    let base = match std::env::var("CARIIN_CLI_BASE_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            PathBuf::from(home).join(".local/share/cariin-cli")
        }
    };
    std::env::set_var("CARIIN_CLI_DATA_DIR", base.join("sessions").join(safe));
}

fn cmd_assert(opts: &Opts, args: &[String]) -> i32 {
    let Some(kind) = args.first().map(|a| a.to_lowercase()) else {
        eprintln!("cariin-cli: usage assert text|url|title <part>");
        return 1;
    };
    let needle = args[1..].join(" ");
    if needle.is_empty() {
        eprintln!("cariin-cli: usage assert text|url|title <part>");
        return 1;
    }
    let haystack = match kind.as_str() {
        "text" => match load_html() {
            Some(html) => readable_text(&html),
            None => return no_page(),
        },
        "url" => match load_session() {
            Some(s) => s.url,
            None => return no_page(),
        },
        "title" => match load_session() {
            Some(s) => s.title,
            None => return no_page(),
        },
        _ => {
            eprintln!("cariin-cli: usage assert text|url|title <part>");
            return 1;
        }
    };
    let ok = haystack.to_lowercase().contains(&needle.to_lowercase());
    if opts.json {
        println!(
            "{{\"ok\":{},\"assert\":{},\"needle\":{}}}",
            ok,
            json::escape(&kind),
            json::escape(&needle)
        );
    } else if ok {
        println!("ok assert {kind} contains \"{needle}\"");
    } else {
        eprintln!("cariin-cli: assert {kind} failed, \"{needle}\" not found");
    }
    if ok {
        0
    } else {
        1
    }
}

fn cmd_wait(opts: &Opts, args: &[String]) -> i32 {
    let mut text_needle = String::new();
    let mut url_needle = String::new();
    let mut timeout_secs: u64 = 10;
    let mut interval_secs: u64 = 1;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--text" => {
                i += 1;
                text_needle = args.get(i).cloned().unwrap_or_default();
            }
            "--url" => {
                i += 1;
                url_needle = args.get(i).cloned().unwrap_or_default();
            }
            "--timeout" => {
                i += 1;
                timeout_secs = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(10);
            }
            "--interval" => {
                i += 1;
                interval_secs = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
            }
            other if text_needle.is_empty() && !other.starts_with('-') => {
                text_needle = args[i..].join(" ");
                break;
            }
            _ => {}
        }
        i += 1;
    }
    if text_needle.is_empty() && url_needle.is_empty() {
        eprintln!("cariin-cli: usage wait --text <words> [--timeout <secs>]");
        return 1;
    }
    let started = std::time::Instant::now();
    loop {
        let text_ok = if text_needle.is_empty() {
            true
        } else {
            load_html()
                .map(|html| {
                    readable_text(&html)
                        .to_lowercase()
                        .contains(&text_needle.to_lowercase())
                })
                .unwrap_or(false)
        };
        let url_ok = if url_needle.is_empty() {
            true
        } else {
            load_session()
                .map(|s| s.url.to_lowercase().contains(&url_needle.to_lowercase()))
                .unwrap_or(false)
        };
        if text_ok && url_ok {
            if opts.json {
                println!(
                    "{{\"ok\":true,\"waited_ms\":{}}}",
                    started.elapsed().as_millis()
                );
            } else {
                println!("ok wait matched after {} ms", started.elapsed().as_millis());
            }
            return 0;
        }
        if started.elapsed().as_secs() >= timeout_secs {
            eprintln!(
                "cariin-cli: wait timed out after {timeout_secs} s"
            );
            return 1;
        }
        std::thread::sleep(std::time::Duration::from_secs(interval_secs));
        if let Some(session) = load_session() {
            if !session.url.is_empty() {
                let url = session.url.clone();
                let _ = navigate_impl(opts, &url, None, false, true);
            }
        }
    }
}

fn csv_escape(cell: &str) -> String {
    if cell.contains(',') || cell.contains('"') || cell.contains('\n') {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_string()
    }
}


fn headless(opts: &Opts, verb: &str, args: &[String]) -> i32 {
    if args.iter().any(|a| {
        matches!(a.as_str(), "--json" | "--headless" | "--compact" | "--cursor" | "--no-cursor" | "--trusted" | "--no-trusted")
    }) {
        let mut local = opts.clone();
        let filtered: Vec<String> = args
            .iter()
            .filter(|a| {
                if a.as_str() == "--json" {
                    local.json = true;
                    false
                } else if a.as_str() == "--headless" {
                    local.headless = true;
                    false
                } else if a.as_str() == "--compact" {
                    local.compact = true;
                    false
                } else if a.as_str() == "--cursor" {
                    local.cursor = Some(true);
                    false
                } else if a.as_str() == "--no-cursor" {
                    local.cursor = Some(false);
                    false
                } else if a.as_str() == "--trusted" {
                    local.trusted = true;
                    false
                } else if a.as_str() == "--no-trusted" {
                    local.trusted = false;
                    false
                } else {
                    true
                }
            })
            .cloned()
            .collect();
        return headless(&local, verb, &filtered);
    }
    let arg = args.join(" ");
    match verb {
        "ping" => {
            println!("{{\"ok\":true,\"mode\":\"headless\"}}");
            0
        }
        "version" | "--version" | "-V" => {
            if opts.json {
                println!("{{\"ok\":true,\"version\":{}}}", json::escape(VERSION));
            } else {
                println!("cariin-cli {VERSION}");
            }
            0
        }
        "help" | "--help" | "-h" => {
            print_help();
            0
        }
        "kill" | "stop" | "close" => {
            let dir = cli_data_dir();
            let mut removed = Vec::new();
            for name in ["session.json", "page.html"] {
                if std::fs::remove_file(dir.join(name)).is_ok() {
                    removed.push(name);
                }
            }
            if opts.json {
                println!("{{\"ok\":true,\"killed\":\"headless\",\"cleared\":{}}}", removed.len());
            } else {
                println!("{{\"ok\":true,\"killed\":\"headless\"}}");
            }
            0
        }
        "open" => navigate(opts, &normalize_url(&arg), None, true),
        "reload" => match load_session() {
            Some(s) if !s.url.is_empty() => navigate(opts, &s.url.clone(), None, false),
            _ => no_page(),
        },
        "back" | "forward" => {
            let Some(mut s) = load_session() else { return no_page() };
            let target = if verb == "back" {
                s.pos.checked_sub(1)
            } else if s.pos + 1 < s.history.len() {
                Some(s.pos + 1)
            } else {
                None
            };
            let Some(pos) = target else {
                eprintln!("cariin-cli: no page {verb} in history");
                return 1;
            };
            s.pos = pos;
            let url = s.history[pos].clone();
            save_session(&s);
            navigate(opts, &url, None, false)
        }
        "history" => match load_session() {
            Some(s) => {
                if opts.json {
                    let parts: Vec<String> = s.history.iter().map(|u| json::escape(u)).collect();
                    println!(
                        "{{\"ok\":true,\"pos\":{},\"history\":[{}]}}",
                        s.pos,
                        parts.join(",")
                    );
                } else {
                    for (i, u) in s.history.iter().enumerate() {
                        println!("{}{} {}", if i == s.pos { "* " } else { "  " }, i + 1, u);
                    }
                }
                0
            }
            None => no_page(),
        },
        "tabs" => match load_session() {
            Some(s) => {
                println!(
                    "{{\"ok\":true,\"mode\":\"headless\",\"tabs\":[{{\"title\":{},\"url\":{},\"active\":true}}]}}",
                    json::escape(&s.title),
                    json::escape(&s.url)
                );
                0
            }
            None => {
                println!("{{\"ok\":true,\"mode\":\"headless\",\"tabs\":[]}}");
                0
            }
        },
        "snapshot" | "page" => match load_session() {
            Some(s) => {
                let interactive = args.iter().any(|a| {
                    matches!(a.as_str(), "-i" | "--interactive" | "-ic" | "-ci")
                });
                let compact = opts.compact
                    || args
                        .iter()
                        .any(|a| matches!(a.as_str(), "-c" | "--compact" | "-ic" | "-ci"));
                let unknown: Vec<&String> = args
                    .iter()
                    .filter(|a| {
                        !matches!(
                            a.as_str(),
                            "-i" | "-c" | "--interactive" | "--compact" | "-ic" | "-ci"
                        )
                    })
                    .collect();
                if !unknown.is_empty() {
                    eprintln!("cariin-cli: usage {verb} [-i] [-c]");
                    return 1;
                }
                print_items_filtered(&s.items, opts, interactive, compact);
                0
            }
            None => no_page(),
        },
        "links" => match load_session() {
            Some(s) => {
                if opts.json {
                    let links: Vec<(usize, &Item)> = s
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, i)| i.kind == "link")
                        .collect();
                    println!("{{\"ok\":true,\"items\":{}}}", items_json_indexed(&links));
                } else {
                    for (idx, it) in s.items.iter().enumerate() {
                        if it.kind == "link" {
                            println!("@p{} link \"{}\" {}", idx + 1, it.label, it.href);
                        }
                    }
                }
                0
            }
            None => no_page(),
        },
        "click" => {
            let Some(s) = load_session() else { return no_page() };
            let Some(item) = ref_index(&arg).and_then(|i| s.items.get(i)) else {
                eprintln!("cariin-cli: unknown ref {arg}");
                return 1;
            };
            if item.href.is_empty() {
                eprintln!("cariin-cli: ref {arg} has no link to follow in headless mode");
                return 1;
            }
            navigate(opts, &item.href.clone(), None, true)
        }
        "text" => match load_html() {
            Some(html) => {
                let text = if opts.compact {
                    compact_text(&readable_of(&html))
                } else {
                    readable_text(&html)
                };
                if opts.json {
                    println!("{{\"ok\":true,\"text\":{}}}", json::escape(&text));
                } else {
                    println!("{text}");
                }
                0
            }
            None => no_page(),
        },
        "find" => match load_html() {
            Some(html) => {
                let needle = arg.to_lowercase();
                let hits: Vec<String> = readable_text(&html)
                    .lines()
                    .filter(|l| l.to_lowercase().contains(&needle))
                    .map(String::from)
                    .collect();
                if opts.json {
                    let parts: Vec<String> = hits.iter().map(|h| json::escape(h)).collect();
                    println!("{{\"ok\":true,\"hits\":[{}]}}", parts.join(","));
                } else if hits.is_empty() {
                    println!("no match for \"{arg}\"");
                } else {
                    for h in &hits {
                        println!("{h}");
                    }
                }
                0
            }
            None => no_page(),
        },
        "images" => match load_session() {
            Some(s) => {
                let imgs: Vec<(usize, &Item)> = s
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.kind == "image")
                    .collect();
                if opts.json {
                    let parts: Vec<String> = imgs
                        .iter()
                        .map(|(i, it)| {
                            format!(
                                "{{\"ref\":\"@p{}\",\"src\":{},\"alt\":{}}}",
                                i + 1,
                                json::escape(&it.href),
                                json::escape(&it.label)
                            )
                        })
                        .collect();
                    println!("{{\"ok\":true,\"images\":[{}]}}", parts.join(","));
                } else {
                    for (i, it) in &imgs {
                        println!("@p{} image \"{}\" {}", i + 1, it.label, it.href);
                    }
                }
                0
            }
            None => no_page(),
        },
        "meta" => match (load_session(), load_html()) {
            (Some(s), Some(html)) => {
                let mut pairs: Vec<(String, String)> = vec![
                    ("title".into(), s.title.clone()),
                    ("url".into(), s.url.clone()),
                ];
                for tag in scan_tags(&html) {
                    if tag.closing {
                        continue;
                    }
                    if tag.name == "meta" {
                        let key = {
                            let n = attr(&tag.full, "name");
                            if !n.is_empty() { n } else { attr(&tag.full, "property") }
                        };
                        let content = attr(&tag.full, "content");
                        if !key.is_empty() && !content.is_empty() {
                            pairs.push((key, content));
                        }
                    } else if tag.name == "link"
                        && attr(&tag.full, "rel").to_lowercase() == "canonical"
                    {
                        pairs.push(("canonical".into(), attr(&tag.full, "href")));
                    }
                }
                if opts.json {
                    let parts: Vec<String> = pairs
                        .iter()
                        .map(|(k, v)| format!("{}:{}", json::escape(k), json::escape(v)))
                        .collect();
                    println!("{{\"ok\":true,\"meta\":{{{}}}}}", parts.join(","));
                } else {
                    for (k, v) in &pairs {
                        println!("{k}: {v}");
                    }
                }
                0
            }
            _ => no_page(),
        },
        "table" => match load_html() {
            Some(html) => {
                let rows = table_rows(&html);
                let csv = args.iter().any(|a| a == "--csv");
                if csv {
                    for r in &rows {
                        let cells: Vec<String> = r.iter().map(|c| csv_escape(c)).collect();
                        println!("{}", cells.join(","));
                    }
                } else if opts.json {
                    let parts: Vec<String> = rows
                        .iter()
                        .map(|r| {
                            let cells: Vec<String> = r.iter().map(|c| json::escape(c)).collect();
                            format!("[{}]", cells.join(","))
                        })
                        .collect();
                    println!("{{\"ok\":true,\"rows\":[{}]}}", parts.join(","));
                } else if rows.is_empty() {
                    println!("no tables on this page");
                } else {
                    for r in &rows {
                        println!("{}", r.join(" | "));
                    }
                }
                0
            }
            None => no_page(),
        },
        "stats" => match (load_session(), load_html()) {
            (Some(s), Some(html)) => {
                let text = readable_text(&html);
                let words = text.split_whitespace().count();
                let links = s.items.iter().filter(|i| i.kind == "link").count();
                let images = scan_tags(&html)
                    .iter()
                    .filter(|t| t.name == "img" && !t.closing)
                    .count();
                if opts.json {
                    println!(
                        "{{\"ok\":true,\"url\":{},\"words\":{},\"links\":{},\"images\":{},\"items\":{},\"bytes\":{}}}",
                        json::escape(&s.url),
                        words,
                        links,
                        images,
                        s.items.len(),
                        html.len()
                    );
                } else {
                    println!("url: {}", s.url);
                    println!("words: {words}");
                    println!("links: {links}");
                    println!("images: {images}");
                    println!("items: {}", s.items.len());
                    println!("bytes: {}", html.len());
                }
                0
            }
            _ => no_page(),
        },
        "headers" => {
            let url = normalize_url(&arg);
            let mut cmd = curl_base(opts);
            cmd.args(["-IL", &url]);
            match cmd.output() {
                Ok(out) if out.status.success() => {
                    let text = String::from_utf8_lossy(&out.stdout).to_string();
                    if opts.json {
                        println!("{{\"ok\":true,\"headers\":{}}}", json::escape(text.trim()));
                    } else {
                        print!("{text}");
                    }
                    0
                }
                Ok(out) => {
                    eprintln!(
                        "cariin-cli: headers failed: {}",
                        String::from_utf8_lossy(&out.stderr).trim()
                    );
                    1
                }
                Err(e) => {
                    eprintln!("cariin-cli: curl failed: {e}");
                    1
                }
            }
        }
        "search" => {
            let url = format!("https://html.duckduckgo.com/html/?q={}", encode_query(&arg));
            navigate(opts, &url, None, true)
        }
        "fill" => {
            let Some(mut s) = load_session() else { return no_page() };
            let Some(idx) = args.first().and_then(|a| ref_index(a)) else {
                eprintln!("cariin-cli: usage fill <ref> <text>");
                return 1;
            };
            if s.items.get(idx).map(|i| i.kind.as_str()) != Some("input") {
                eprintln!("cariin-cli: ref @p{} is not an input", idx + 1);
                return 1;
            }
            let value = args[1..].join(" ");
            s.fills.retain(|(i, _)| *i != idx);
            s.fills.push((idx, value.clone()));
            save_session(&s);
            println!("{{\"ok\":true,\"filled\":\"@p{}\",\"value\":{}}}", idx + 1, json::escape(&value));
            0
        }
        "submit" => {
            let Some(s) = load_session() else { return no_page() };
            let anchor = args
                .first()
                .and_then(|a| ref_index(a))
                .or_else(|| s.fills.first().map(|(i, _)| *i));
            let Some(anchor) = anchor else {
                eprintln!("cariin-cli: nothing filled, run fill <ref> <text> first");
                return 1;
            };
            let Some(form_item) = s.items.get(anchor) else {
                eprintln!("cariin-cli: unknown ref");
                return 1;
            };
            let action = if form_item.form_action.is_empty() {
                s.url.clone()
            } else {
                form_item.form_action.clone()
            };
            let method = if form_item.form_method.is_empty() {
                "get".to_string()
            } else {
                form_item.form_method.clone()
            };
            let mut fields: Vec<String> = Vec::new();
            for (i, it) in s.items.iter().enumerate() {
                if it.kind != "input" || it.name.is_empty() || it.form_action != form_item.form_action {
                    continue;
                }
                if matches!(it.input_type.as_str(), "submit" | "button" | "image" | "file") {
                    continue;
                }
                let value = s
                    .fills
                    .iter()
                    .find(|(fi, _)| *fi == i)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_else(|| it.value.clone());
                fields.push(format!("{}={}", encode_query(&it.name), encode_query(&value)));
            }
            let data = fields.join("&");
            if method == "post" {
                navigate(opts, &action, Some(&data), true)
            } else {
                let sep = if action.contains('?') { "&" } else { "?" };
                navigate(opts, &format!("{action}{sep}{data}"), None, true)
            }
        }
        "save" | "save-text" => {
            let Some(html) = load_html() else { return no_page() };
            let Some(file) = args.first() else {
                eprintln!("cariin-cli: usage {verb} <file>");
                return 1;
            };
            let content = if verb == "save" { html } else { readable_text(&html) };
            match std::fs::write(file, &content) {
                Ok(()) => {
                    println!(
                        "{{\"ok\":true,\"saved\":{},\"bytes\":{}}}",
                        json::escape(file),
                        content.len()
                    );
                    0
                }
                Err(e) => {
                    eprintln!("cariin-cli: save failed: {e}");
                    1
                }
            }
        }
        "download" => {
            let Some(target) = args.first() else {
                eprintln!("cariin-cli: usage download <ref|url> [file]");
                return 1;
            };
            let url = match ref_index(target) {
                Some(idx) => match load_session().and_then(|s| s.items.get(idx).cloned()) {
                    Some(it) if !it.href.is_empty() => it.href,
                    _ => {
                        eprintln!("cariin-cli: unknown ref {target}");
                        return 1;
                    }
                },
                None => normalize_url(target),
            };
            let file = args.get(1).cloned().unwrap_or_else(|| {
                url.rsplit('/')
                    .next()
                    .filter(|n| !n.is_empty())
                    .unwrap_or("download.bin")
                    .split('?')
                    .next()
                    .unwrap_or("download.bin")
                    .to_string()
            });
            let mut cmd = curl_base(opts);
            cmd.args(["-fL", "-o", &file, &url]);
            match cmd.output() {
                Ok(out) if out.status.success() => {
                    let data = std::fs::read(&file).unwrap_or_default();
                    let bytes = data.len() as u64;
                    let digest = sha256_hex(&data);
                    let (scan, scan_note, infected) = if which("clamscan") {
                        match Command::new("clamscan")
                            .arg("--no-summary")
                            .arg(&file)
                            .output()
                        {
                            Ok(scan_out) if scan_out.status.code() == Some(0) => (
                                "clean",
                                "clamscan reported no infection".to_string(),
                                false,
                            ),
                            Ok(scan_out) if scan_out.status.code() == Some(1) => (
                                "infected",
                                String::from_utf8_lossy(&scan_out.stdout)
                                    .trim()
                                    .to_string(),
                                true,
                            ),
                            Ok(scan_out) => (
                                "error",
                                format!(
                                    "clamscan failed: {}",
                                    String::from_utf8_lossy(&scan_out.stderr).trim()
                                ),
                                false,
                            ),
                            Err(e) => ("error", format!("clamscan failed: {e}"), false),
                        }
                    } else {
                        (
                            "skipped",
                            "clamav not installed, scan skipped".to_string(),
                            false,
                        )
                    };
                    println!(
                        "{{\"ok\":{},\"downloaded\":{},\"file\":{},\"bytes\":{},\"size\":{},\"sha256\":{},\"virus_scan\":{},\"virus_scan_note\":{}}}",
                        !infected,
                        json::escape(&url),
                        json::escape(&file),
                        bytes,
                        bytes,
                        json::escape(&digest),
                        json::escape(scan),
                        json::escape(&scan_note)
                    );
                    if infected {
                        eprintln!("cariin-cli: clamscan reported an infection in {file}");
                        1
                    } else {
                        0
                    }
                }
                Ok(out) => {
                    eprintln!(
                        "cariin-cli: download failed: {}",
                        String::from_utf8_lossy(&out.stderr).trim()
                    );
                    1
                }
                Err(e) => {
                    eprintln!("cariin-cli: curl failed: {e}");
                    1
                }
            }
        }
        "cookies" => {
            let sub = args.first().map(String::as_str).unwrap_or("list");
            match sub {
                "clear" => {
                    let _ = std::fs::remove_file(cookie_jar());
                    println!("{{\"ok\":true,\"cookies\":\"cleared\"}}");
                    0
                }
                "list" => {
                    let raw = std::fs::read_to_string(cookie_jar()).unwrap_or_default();
                    let mut rows: Vec<(String, String, String)> = Vec::new();
                    for line in raw.lines() {
                        if line.starts_with('#') || line.trim().is_empty() {
                            continue;
                        }
                        let f: Vec<&str> = line.split('\t').collect();
                        if f.len() >= 7 {
                            rows.push((f[0].into(), f[5].into(), f[6].into()));
                        }
                    }
                    if opts.json {
                        let parts: Vec<String> = rows
                            .iter()
                            .map(|(d, n, v)| {
                                format!(
                                    "{{\"domain\":{},\"name\":{},\"value\":{}}}",
                                    json::escape(d),
                                    json::escape(n),
                                    json::escape(v)
                                )
                            })
                            .collect();
                        println!("{{\"ok\":true,\"cookies\":[{}]}}", parts.join(","));
                    } else if rows.is_empty() {
                        println!("no cookies stored");
                    } else {
                        for (d, n, v) in &rows {
                            println!("{d} {n}={v}");
                        }
                    }
                    0
                }
                _ => {
                    eprintln!("cariin-cli: usage cookies list|clear");
                    1
                }
            }
        }
        "bookmark" => {
            let dir = cli_data_dir();
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("bookmarks.json");
            let mut marks: Vec<(String, String)> = Vec::new();
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Some(arr) = json::parse(&raw).and_then(|v| v.as_arr().map(|a| a.to_vec())) {
                    for m in &arr {
                        if let Some(o) = m.as_obj() {
                            marks.push((
                                o.get("title").and_then(JsonVal::as_str).unwrap_or("").into(),
                                o.get("url").and_then(JsonVal::as_str).unwrap_or("").into(),
                            ));
                        }
                    }
                }
            }
            let sub = args.first().map(String::as_str).unwrap_or("list");
            match sub {
                "add" => {
                    let (title, url) = if let Some(u) = args.get(1) {
                        (args[2..].join(" "), normalize_url(u))
                    } else {
                        match load_session() {
                            Some(s) => (s.title.clone(), s.url.clone()),
                            None => return no_page(),
                        }
                    };
                    let title = if title.is_empty() { url.clone() } else { title };
                    marks.push((title.clone(), url.clone()));
                    let body = format!(
                        "[{}]",
                        marks
                            .iter()
                            .map(|(t, u)| format!(
                                "{{\"title\":{},\"url\":{}}}",
                                json::escape(t),
                                json::escape(u)
                            ))
                            .collect::<Vec<_>>()
                            .join(",")
                    );
                    let _ = std::fs::write(&path, body);
                    println!(
                        "{{\"ok\":true,\"bookmark\":{},\"url\":{}}}",
                        json::escape(&title),
                        json::escape(&url)
                    );
                    0
                }
                "list" => {
                    if opts.json {
                        let parts: Vec<String> = marks
                            .iter()
                            .map(|(t, u)| {
                                format!(
                                    "{{\"title\":{},\"url\":{}}}",
                                    json::escape(t),
                                    json::escape(u)
                                )
                            })
                            .collect();
                        println!("{{\"ok\":true,\"bookmarks\":[{}]}}", parts.join(","));
                    } else if marks.is_empty() {
                        println!("no bookmarks yet");
                    } else {
                        for (i, (t, u)) in marks.iter().enumerate() {
                            println!("{} \"{}\" {}", i + 1, t, u);
                        }
                    }
                    0
                }
                "open" => {
                    let n: usize = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(0);
                    match marks.get(n.saturating_sub(1)) {
                        Some((_, url)) if n >= 1 => navigate(opts, &url.clone(), None, true),
                        _ => {
                            eprintln!("cariin-cli: unknown bookmark {n}");
                            1
                        }
                    }
                }
                _ => {
                    eprintln!("cariin-cli: usage bookmark add|list|open [n]");
                    1
                }
            }
        }
        "get" => cmd_get(opts, args),
        "read" => cmd_read(opts, args),
        "markdown" => match ensure_page(opts, args) {
            Ok((session, html)) => {
                let md = markdown_of(&html, &session.url, &session.title);
                print_text_result(opts, "markdown", &md, "markdown");
                0
            }
            Err(code) => code,
        },
        "readable" => match ensure_page(opts, args) {
            Ok((_, html)) => {
                let text = readable_of(&html);
                print_text_result(opts, "text", &text, "readable");
                0
            }
            Err(code) => code,
        },
        "outline" => match ensure_page(opts, args) {
            Ok((_, html)) => {
                print_outline(opts, &html);
                0
            }
            Err(code) => code,
        },
        "feed" => cmd_feed(opts, args),
        "sitemap" => cmd_sitemap(opts, args),
        "timing" => cmd_timing(opts, args),
        "doctor" => cmd_doctor(opts),
        "skills" => cmd_skills(opts, args),
        "state" => cmd_state(opts, args),
        "record" => cmd_record(opts, args),
        "monitor" => cmd_monitor(opts, args),
        "vault" => cmd_vault(opts, args),
        "batch" => cmd_batch(opts, args),
        "assert" => cmd_assert(opts, args),
        "wait" => cmd_wait(opts, args),
        _ => {
            print_help();
            1
        }
    }
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if std::env::var("CARIIN_CLI_BASE_DIR").is_err() {
        if let Ok(dir) = std::env::var("CARIIN_CLI_DATA_DIR") {
            std::env::set_var("CARIIN_CLI_BASE_DIR", dir);
        }
    }
    let mut opts = Opts {
        headless: false,
        json: false,
        ua: std::env::var("CARIIN_CLI_UA")
            .unwrap_or_else(|_| format!("cariin-cli/{VERSION}")),
        session: String::new(),
        headers: Vec::new(),
        proxy: String::new(),
        retry: 0,
        allowed_domains: Vec::new(),
        max_output: 0,
        compact: false,
        cursor: if cursor_env() { Some(true) } else { None },
        trusted: true,
    };
    let mut args: Vec<String> = Vec::new();
    let mut i = 0;
    let mut seen_verb = false;
    while i < raw_args.len() {
        let a = &raw_args[i];
        if !seen_verb {
            match a.as_str() {
                "--headless" => opts.headless = true,
                "--json" => opts.json = true,
                "--compact" | "-c" => opts.compact = true,
                "--cursor" => opts.cursor = Some(true),
                "--trusted" => opts.trusted = true,
                "--no-trusted" => opts.trusted = false,
                "--no-cursor" => opts.cursor = Some(false),
                "--ua" | "--session" | "--header" | "--proxy" | "--retry"
                | "--allowed-domains" | "--max-output" => {
                    match raw_args.get(i + 1) {
                        Some(value) => {
                            if a == "--header" && !value.contains(':') {
                                eprintln!("cariin-cli: --header needs 'Name: value'");
                                std::process::exit(1);
                            }
                            apply_global_flag(&mut opts, a, value);
                            i += 1;
                        }
                        None => {
                            eprintln!("cariin-cli: {a} needs a value");
                            std::process::exit(1);
                        }
                    }
                }
                _ if a.starts_with("--ua=")
                    || a.starts_with("--session=")
                    || a.starts_with("--header=")
                    || a.starts_with("--proxy=")
                    || a.starts_with("--retry=")
                    || a.starts_with("--allowed-domains=")
                    || a.starts_with("--max-output=") =>
                {
                    let (flag, value) = a.split_once('=').unwrap();
                    apply_global_flag(&mut opts, flag, value);
                }
                _ => {
                    seen_verb = true;
                    args.push(a.clone());
                }
            }
        } else {
            args.push(a.clone());
        }
        i += 1;
    }
    if args.is_empty() {
        print_help();
        std::process::exit(1);
    }
    if opts.max_output > 0 && std::env::var("CARIIN_CLI_MAX_APPLIED").is_err() {
        let mut child_args: Vec<String> = Vec::new();
        let mut j = 0;
        let mut before_verb = true;
        while j < raw_args.len() {
            let a = &raw_args[j];
            if before_verb && a == "--max-output" {
                j += 2;
                continue;
            }
            if before_verb && a.starts_with("--max-output=") {
                j += 1;
                continue;
            }
            if before_verb && !a.starts_with('-') {
                before_verb = false;
            }
            child_args.push(a.clone());
            j += 1;
        }
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("cariin-cli"));
        match Command::new(exe)
            .args(&child_args)
            .env("CARIIN_CLI_MAX_APPLIED", "1")
            .output()
        {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let total = stdout.chars().count();
                if total > opts.max_output {
                    let marker = format!("\n[truncated at {} chars]", opts.max_output);
                    let keep = opts.max_output.saturating_sub(marker.chars().count());
                    let kept: String = stdout.chars().take(keep).collect();
                    print!("{kept}{marker}");
                    if !marker.ends_with('\n') {
                        println!();
                    }
                } else {
                    print!("{stdout}");
                }
                let _ = std::io::stdout().flush();
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
                std::process::exit(out.status.code().unwrap_or(1));
            }
            Err(e) => {
                eprintln!("cariin-cli: max-output wrapper failed: {e}");
                std::process::exit(1);
            }
        }
    }
    let verb = args[0].clone();
    let rest: Vec<String> = args[1..].to_vec();
    std::process::exit(dispatch(&opts, &verb, &rest));
}
