use std::collections::HashMap;

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Clone, Debug)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(HashMap<String, JsonVal>),
}

impl JsonVal {
    pub fn as_str(&self) -> Option<&str> {
        match self { JsonVal::Str(s) => Some(s), _ => None }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self { JsonVal::Bool(b) => Some(*b), _ => None }
    }
    pub fn as_u64(&self) -> Option<u64> {
        match self { JsonVal::Num(n) if *n >= 0.0 => Some(*n as u64), _ => None }
    }
    pub fn as_obj(&self) -> Option<&HashMap<String, JsonVal>> {
        match self { JsonVal::Obj(m) => Some(m), _ => None }
    }
    pub fn as_arr(&self) -> Option<&[JsonVal]> {
        match self { JsonVal::Arr(a) => Some(a), _ => None }
    }
}

pub fn parse(input: &str) -> Option<JsonVal> {
    let b = input.as_bytes();
    let mut idx = 0;
    let v = parse_val(b, &mut idx)?;
    skip_ws(b, &mut idx);
    Some(v)
}

fn skip_ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && matches!(b[*i], b' ' | b'\n' | b'\r' | b'\t') {
        *i += 1;
    }
}

fn parse_val(b: &[u8], i: &mut usize) -> Option<JsonVal> {
    skip_ws(b, i);
    if *i >= b.len() { return None; }
    match b[*i] {
        b'n' if b[*i..].starts_with(b"null") => { *i += 4; Some(JsonVal::Null) }
        b't' if b[*i..].starts_with(b"true") => { *i += 4; Some(JsonVal::Bool(true)) }
        b'f' if b[*i..].starts_with(b"false") => { *i += 5; Some(JsonVal::Bool(false)) }
        b'"' => parse_str(b, i).map(JsonVal::Str),
        b'[' => {
            *i += 1;
            let mut arr = Vec::new();
            loop {
                skip_ws(b, i);
                if *i >= b.len() { return None; }
                if b[*i] == b']' { *i += 1; return Some(JsonVal::Arr(arr)); }
                arr.push(parse_val(b, i)?);
                skip_ws(b, i);
                if *i < b.len() && b[*i] == b',' { *i += 1; }
                else if *i < b.len() && b[*i] == b']' { *i += 1; return Some(JsonVal::Arr(arr)); }
                else { return None; }
            }
        }
        b'{' => {
            *i += 1;
            let mut map = HashMap::new();
            loop {
                skip_ws(b, i);
                if *i >= b.len() { return None; }
                if b[*i] == b'}' { *i += 1; return Some(JsonVal::Obj(map)); }
                let key = parse_str(b, i)?;
                skip_ws(b, i);
                if *i >= b.len() || b[*i] != b':' { return None; }
                *i += 1;
                let val = parse_val(b, i)?;
                map.insert(key, val);
                skip_ws(b, i);
                if *i < b.len() && b[*i] == b',' { *i += 1; }
                else if *i < b.len() && b[*i] == b'}' { *i += 1; return Some(JsonVal::Obj(map)); }
                else { return None; }
            }
        }
        c if c == b'-' || c.is_ascii_digit() => {
            let start = *i;
            *i += 1;
            while *i < b.len() && (b[*i].is_ascii_digit() || matches!(b[*i], b'.' | b'e' | b'E' | b'+' | b'-')) {
                *i += 1;
            }
            let s = std::str::from_utf8(&b[start..*i]).ok()?;
            Some(JsonVal::Num(s.parse().ok()?))
        }
        _ => None,
    }
}

fn parse_str(b: &[u8], i: &mut usize) -> Option<String> {
    if *i >= b.len() || b[*i] != b'"' { return None; }
    *i += 1;
    let mut out = String::new();
    while *i < b.len() {
        let c = b[*i];
        if c == b'"' { *i += 1; return Some(out); }
        if c == b'\\' {
            *i += 1;
            if *i >= b.len() { return None; }
            match b[*i] {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' if *i + 4 < b.len() => {
                    let hex = std::str::from_utf8(&b[*i + 1..*i + 5]).ok()?;
                    let code = u32::from_str_radix(hex, 16).ok()?;
                    if let Some(ch) = char::from_u32(code) { out.push(ch); }
                    *i += 4;
                }
                other => out.push(other as char),
            }
            *i += 1;
        } else {
            let s = std::str::from_utf8(&b[*i..]).ok()?;
            let ch = s.chars().next()?;
            out.push(ch);
            *i += ch.len_utf8();
        }
    }
    None
}
