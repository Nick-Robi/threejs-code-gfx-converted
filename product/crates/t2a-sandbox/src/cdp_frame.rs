use serde_json::Value;

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn skip_json_string(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i = (i + 2).min(bytes.len()),
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

fn skip_json_value(bytes: &[u8], start: usize) -> usize {
    let mut i = skip_ws(bytes, start);
    if i >= bytes.len() {
        return bytes.len();
    }
    match bytes[i] {
        b'"' => skip_json_string(bytes, i),
        b'[' | b'{' => {
            let mut depth = 0usize;
            while i < bytes.len() {
                match bytes[i] {
                    b'"' => i = skip_json_string(bytes, i),
                    b'[' | b'{' => {
                        depth += 1;
                        i += 1;
                    }
                    b']' | b'}' => {
                        depth -= 1;
                        i += 1;
                        if depth == 0 {
                            return i;
                        }
                    }
                    _ => i += 1,
                }
            }
            bytes.len()
        }
        _ => {
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(bytes[i], b',' | b']' | b'}')
            {
                i += 1;
            }
            i
        }
    }
}

pub fn strip_cdp_post_data(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len().min(4096));
    let mut copy_from = 0usize;
    let mut i = 0usize;
    let mut prev_non_ws = b'\0';

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'"' {
            let str_end = skip_json_string(bytes, i);
            if matches!(prev_non_ws, b'{' | b',') {
                let key = &bytes[i..str_end];
                if key == b"\"postData\"" || key == b"\"postDataEntries\"" {
                    let colon = skip_ws(bytes, str_end);
                    if colon < bytes.len() && bytes[colon] == b':' {
                        let val_end = skip_json_value(bytes, colon + 1);
                        out.push_str(&raw[copy_from..=colon]);
                        out.push_str("null");
                        copy_from = val_end;
                        i = val_end;
                        prev_non_ws = b'l';
                        continue;
                    }
                }
            }
            prev_non_ws = b'"';
            i = str_end;
            continue;
        }
        prev_non_ws = b;
        i += 1;
    }
    out.push_str(&raw[copy_from..]);
    out
}

fn hex_nibble(b: u8) -> Option<u16> {
    match b {
        b'0'..=b'9' => Some((b - b'0') as u16),
        b'a'..=b'f' => Some((b - b'a' + 10) as u16),
        b'A'..=b'F' => Some((b - b'A' + 10) as u16),
        _ => None,
    }
}

fn parse_hex4(bytes: &[u8], start: usize) -> Option<u16> {
    if start + 4 > bytes.len() {
        return None;
    }
    let a = hex_nibble(bytes[start])?;
    let b = hex_nibble(bytes[start + 1])?;
    let c = hex_nibble(bytes[start + 2])?;
    let d = hex_nibble(bytes[start + 3])?;
    Some((a << 12) | (b << 8) | (c << 4) | d)
}

pub fn sanitize_lone_utf16_surrogates(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut copy_from = 0usize;
    let mut i = 0usize;
    let mut in_string = false;

    while i < bytes.len() {
        if !in_string {
            if bytes[i] == b'"' {
                in_string = true;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => {
                in_string = false;
                i += 1;
            }
            b'\\' => {
                if i + 5 < bytes.len() && bytes[i + 1] == b'u' {
                    if let Some(code) = parse_hex4(bytes, i + 2) {
                        if (0xD800..=0xDBFF).contains(&code) {
                            let valid_pair = i + 11 < bytes.len()
                                && bytes[i + 6] == b'\\'
                                && bytes[i + 7] == b'u'
                                && parse_hex4(bytes, i + 8)
                                    .is_some_and(|lo| (0xDC00..=0xDFFF).contains(&lo));
                            if valid_pair {
                                i += 12;
                                continue;
                            }
                            out.push_str(&raw[copy_from..i]);
                            out.push_str("\\uFFFD");
                            copy_from = i + 6;
                            i += 6;
                            continue;
                        }
                        if (0xDC00..=0xDFFF).contains(&code) {
                            out.push_str(&raw[copy_from..i]);
                            out.push_str("\\uFFFD");
                            copy_from = i + 6;
                            i += 6;
                            continue;
                        }
                        i += 6;
                        continue;
                    }
                }
                i = (i + 2).min(bytes.len());
            }
            _ => i += 1,
        }
    }
    out.push_str(&raw[copy_from..]);
    out
}

fn looks_like_fetch_request_paused(raw: &str) -> bool {
    let head_end = raw.floor_char_boundary(raw.len().min(512));
    if raw[..head_end].contains("\"Fetch.requestPaused\"") {
        return true;
    }
    if raw.len() > 512 {
        let tail_start = raw.ceil_char_boundary(raw.len().saturating_sub(512));
        if raw[tail_start..].contains("\"Fetch.requestPaused\"") {
            return true;
        }
    }
    false
}

pub fn parse_cdp_frame(raw: &str) -> Option<Value> {
    if looks_like_fetch_request_paused(raw) {
        // WHY(platform): Chromium serializes raw binary POST bodies with lone UTF-16 surrogates in Fetch.requestPaused.
        let stripped = strip_cdp_post_data(raw);
        if let Ok(val) = serde_json::from_str::<Value>(&stripped) {
            return Some(val);
        }
        let sanitized = sanitize_lone_utf16_surrogates(&stripped);
        return serde_json::from_str::<Value>(&sanitized).ok();
    }
    if let Ok(val) = serde_json::from_str::<Value>(raw) {
        return Some(val);
    }
    let stripped = strip_cdp_post_data(raw);
    if let Ok(val) = serde_json::from_str::<Value>(&stripped) {
        return Some(val);
    }
    let sanitized = sanitize_lone_utf16_surrogates(&stripped);
    serde_json::from_str::<Value>(&sanitized).ok()
}
