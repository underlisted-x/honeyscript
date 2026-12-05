//! **HoneyScript v2.4 General-Purpose Standard Library (`stdlib`)**
//!
//! Zero external crates beyond `serde_json` — powers HoneyScript with Python, C#, and C++
//! production capabilities:
//! - JSON (`json-parse`, `json-stringify`, `json-pretty`, `json-get`)
//! - RFC 4180 CSV (`csv-parse`, `csv-stringify`)
//! - ReDoS-safe Pure-Rust Regex (`regex-match`, `regex-find`, `regex-find-all`, `regex-replace`)
//! - UTC Civil Calendar Date & Time (`now`, `unix-sec`, `unix-ms`, `date-format`, `date-add`, `date-diff`)
//! - Crypto & Auth (`uuid`, `base64-encode/decode`, `url-encode/decode`, `hmac-sha256`, `jwt-sign/verify`, `password-hash/verify`)
//! - Binary & Systems (`hex-encode/decode`, `crc32`, `pack-u32`, `unpack-u32`)
//! - LINQ / Python Collections (`sort`, `sort-by`, `unique`, `slice`, `flatten`, `zip`, `chunk`, `pluck`, `group-by`, `avg`, `min-of`, `max-of`)
//! - HTTP/1.1 Client (`http-request`, `http-get`, `http-post`)

use crate::crypto::{base64_encode, sha256};
use crate::value::HoneyValue;
use serde_json::{Map as JsonMap, Number as JsonNumber, Value as JsonValue};
use std::collections::BTreeMap;
use std::fmt::Write as FmtWrite;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static UUID_SEQ: AtomicU64 = AtomicU64::new(1);

// =============================================================================
// 1. JSON SERIALIZATION & PATH QUERY
// =============================================================================

pub fn honey_to_json(val: &HoneyValue) -> JsonValue {
    match val {
        HoneyValue::Null => JsonValue::Null,
        HoneyValue::Bool(b) => JsonValue::Bool(*b),
        HoneyValue::Number(n) => {
            if n.is_finite() {
                if n.fract() == 0.0 && *n >= i64::MIN as f64 && *n <= i64::MAX as f64 {
                    JsonValue::Number(JsonNumber::from(*n as i64))
                } else {
                    JsonNumber::from_f64(*n)
                        .map(JsonValue::Number)
                        .unwrap_or(JsonValue::Null)
                }
            } else {
                JsonValue::Null
            }
        }
        HoneyValue::Unit(n, u) => JsonValue::String(format!("{}{}", n, u)),
        HoneyValue::Text(s) => JsonValue::String(s.clone()),
        HoneyValue::List(items) => JsonValue::Array(items.iter().map(honey_to_json).collect()),
        HoneyValue::Map(map) => {
            let mut m = JsonMap::new();
            for (k, v) in map {
                m.insert(k.clone(), honey_to_json(v));
            }
            JsonValue::Object(m)
        }
    }
}

pub fn json_to_honey(val: &JsonValue) -> HoneyValue {
    match val {
        JsonValue::Null => HoneyValue::Null,
        JsonValue::Bool(b) => HoneyValue::Bool(*b),
        JsonValue::Number(n) => HoneyValue::Number(n.as_f64().unwrap_or(0.0)),
        JsonValue::String(s) => HoneyValue::Text(s.clone()),
        JsonValue::Array(arr) => HoneyValue::List(arr.iter().map(json_to_honey).collect()),
        JsonValue::Object(obj) => {
            let mut m = BTreeMap::new();
            for (k, v) in obj {
                m.insert(k.clone(), json_to_honey(v));
            }
            HoneyValue::Map(m)
        }
    }
}

pub fn json_parse(raw: &str) -> Result<HoneyValue, String> {
    let parsed: JsonValue =
        serde_json::from_str(raw).map_err(|e| format!("json-parse error: {}", e))?;
    Ok(json_to_honey(&parsed))
}

pub fn json_stringify(val: &HoneyValue, pretty: bool) -> String {
    let jv = honey_to_json(val);
    if pretty {
        serde_json::to_string_pretty(&jv).unwrap_or_else(|_| "null".into())
    } else {
        serde_json::to_string(&jv).unwrap_or_else(|_| "null".into())
    }
}

pub fn json_get(root: &HoneyValue, path: &str) -> HoneyValue {
    let mut cur = root;
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        match cur {
            HoneyValue::Map(m) => match m.get(seg) {
                Some(next) => cur = next,
                None => return HoneyValue::Null,
            },
            HoneyValue::List(items) => match seg.parse::<usize>() {
                Ok(idx) if idx < items.len() => cur = &items[idx],
                _ => return HoneyValue::Null,
            },
            _ => return HoneyValue::Null,
        }
    }
    cur.clone()
}

// =============================================================================
// 2. RFC 4180 CSV PARSER & WRITER
// =============================================================================

fn parse_csv_rows(raw: &str) -> Vec<Vec<String>> {
    let input = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    field.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if field.is_empty() => in_quotes = true,
                ',' => {
                    row.push(field.trim().to_string());
                    field.clear();
                }
                '\r' => {
                    if i + 1 < chars.len() && chars[i + 1] == '\n' {
                        i += 1;
                    }
                    row.push(field.trim().to_string());
                    field.clear();
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                '\n' => {
                    row.push(field.trim().to_string());
                    field.clear();
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                _ => field.push(ch),
            }
        }
        i += 1;
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        if !(row.len() == 1 && row[0].is_empty()) {
            rows.push(row);
        }
    }
    rows
}

pub fn csv_parse(raw: &str) -> HoneyValue {
    let rows = parse_csv_rows(raw);
    if rows.is_empty() {
        return HoneyValue::List(Vec::new());
    }
    let headers = &rows[0];
    let mut out = Vec::new();
    for data_row in rows.iter().skip(1) {
        let mut obj = BTreeMap::new();
        for (idx, h) in headers.iter().enumerate() {
            let cell = data_row.get(idx).cloned().unwrap_or_default();
            let val = if let Ok(n) = cell.parse::<f64>() {
                if !cell.is_empty() && n.is_finite() {
                    HoneyValue::Number(n)
                } else {
                    HoneyValue::Text(cell)
                }
            } else if cell.eq_ignore_ascii_case("true") {
                HoneyValue::Bool(true)
            } else if cell.eq_ignore_ascii_case("false") {
                HoneyValue::Bool(false)
            } else {
                HoneyValue::Text(cell)
            };
            obj.insert(h.clone(), val);
        }
        out.push(HoneyValue::Map(obj));
    }
    HoneyValue::List(out)
}

fn csv_escape_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv_stringify(val: &HoneyValue) -> String {
    let HoneyValue::List(items) = val else {
        return csv_escape_cell(&val.to_display_string());
    };
    if items.is_empty() {
        return String::new();
    }
    if let HoneyValue::Map(first) = &items[0] {
        let headers: Vec<String> = first.keys().cloned().collect();
        let mut lines = vec![headers
            .iter()
            .map(|h| csv_escape_cell(h))
            .collect::<Vec<_>>()
            .join(",")];
        for it in items {
            if let HoneyValue::Map(m) = it {
                let cells: Vec<String> = headers
                    .iter()
                    .map(|h| {
                        m.get(h)
                            .map(|v| csv_escape_cell(&v.to_display_string()))
                            .unwrap_or_default()
                    })
                    .collect();
                lines.push(cells.join(","));
            }
        }
        lines.join("\n")
    } else {
        items
            .iter()
            .map(|v| csv_escape_cell(&v.to_display_string()))
            .collect::<Vec<_>>()
            .join(",")
    }
}

// =============================================================================
// 3. PURE-RUST ReDoS-SAFE REGEX ENGINE
// =============================================================================

#[derive(Clone, Debug)]
enum RxAtom {
    Any,
    Literal(char),
    Digit(bool),
    Word(bool),
    Space(bool),
    Class { negated: bool, ranges: Vec<(char, char)> },
    Group(Vec<Vec<RxNode>>), // alternation branches
    AnchorStart,
    AnchorEnd,
}

#[derive(Clone, Debug)]
struct RxNode {
    atom: RxAtom,
    min: usize,
    max: Option<usize>,
}

struct RxParser {
    chars: Vec<char>,
    pos: usize,
}

impl RxParser {
    fn new(pat: &str) -> Self {
        Self {
            chars: pat.chars().collect(),
            pos: 0,
        }
    }

    fn parse_alternation(&mut self, stop_at_rparen: bool) -> Result<Vec<Vec<RxNode>>, String> {
        let mut branches = Vec::new();
        let mut cur = Vec::new();
        while self.pos < self.chars.len() {
            let ch = self.chars[self.pos];
            if ch == ')' && stop_at_rparen {
                self.pos += 1;
                branches.push(cur);
                return Ok(branches);
            }
            if ch == '|' {
                self.pos += 1;
                branches.push(cur);
                cur = Vec::new();
                continue;
            }
            let atom = self.parse_atom()?;
            let (min, max) = self.parse_quantifier()?;
            cur.push(RxNode { atom, min, max });
        }
        if stop_at_rparen {
            return Err("Regex error: unclosed '(' group.".into());
        }
        branches.push(cur);
        Ok(branches)
    }

    fn parse_atom(&mut self) -> Result<RxAtom, String> {
        let ch = self.chars[self.pos];
        self.pos += 1;
        match ch {
            '.' => Ok(RxAtom::Any),
            '^' => Ok(RxAtom::AnchorStart),
            '$' => Ok(RxAtom::AnchorEnd),
            '(' => {
                // Support optional non-capturing `(?:...)`
                if self.pos + 1 < self.chars.len()
                    && self.chars[self.pos] == '?'
                    && self.chars[self.pos + 1] == ':'
                {
                    self.pos += 2;
                }
                let inner = self.parse_alternation(true)?;
                Ok(RxAtom::Group(inner))
            }
            '[' => self.parse_class(),
            '\\' => {
                if self.pos >= self.chars.len() {
                    return Err("Regex error: trailing '\\'.".into());
                }
                let esc = self.chars[self.pos];
                self.pos += 1;
                Ok(match esc {
                    'd' => RxAtom::Digit(false),
                    'D' => RxAtom::Digit(true),
                    'w' => RxAtom::Word(false),
                    'W' => RxAtom::Word(true),
                    's' => RxAtom::Space(false),
                    'S' => RxAtom::Space(true),
                    'n' => RxAtom::Literal('\n'),
                    'r' => RxAtom::Literal('\r'),
                    't' => RxAtom::Literal('\t'),
                    other => RxAtom::Literal(other),
                })
            }
            other => Ok(RxAtom::Literal(other)),
        }
    }

    fn parse_class(&mut self) -> Result<RxAtom, String> {
        let mut negated = false;
        if self.pos < self.chars.len() && self.chars[self.pos] == '^' {
            negated = true;
            self.pos += 1;
        }
        let mut ranges = Vec::new();
        while self.pos < self.chars.len() && self.chars[self.pos] != ']' {
            let start = self.read_class_char()?;
            if self.pos + 1 < self.chars.len()
                && self.chars[self.pos] == '-'
                && self.chars[self.pos + 1] != ']'
            {
                self.pos += 1;
                let end = self.read_class_char()?;
                ranges.push((start, end));
            } else {
                ranges.push((start, start));
            }
        }
        if self.pos >= self.chars.len() || self.chars[self.pos] != ']' {
            return Err("Regex error: unclosed '[' character class.".into());
        }
        self.pos += 1;
        Ok(RxAtom::Class { negated, ranges })
    }

    fn read_class_char(&mut self) -> Result<char, String> {
        let ch = self.chars[self.pos];
        self.pos += 1;
        if ch == '\\' && self.pos < self.chars.len() {
            let e = self.chars[self.pos];
            self.pos += 1;
            Ok(match e {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                o => o,
            })
        } else {
            Ok(ch)
        }
    }

    fn parse_quantifier(&mut self) -> Result<(usize, Option<usize>), String> {
        if self.pos >= self.chars.len() {
            return Ok((1, Some(1)));
        }
        let res = match self.chars[self.pos] {
            '*' => {
                self.pos += 1;
                (0, None)
            }
            '+' => {
                self.pos += 1;
                (1, None)
            }
            '?' => {
                self.pos += 1;
                (0, Some(1))
            }
            '{' => {
                let save = self.pos;
                self.pos += 1;
                let mut num1 = String::new();
                while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
                    num1.push(self.chars[self.pos]);
                    self.pos += 1;
                }
                if num1.is_empty() {
                    self.pos = save;
                    return Ok((1, Some(1)));
                }
                let min_v: usize = num1.parse().unwrap_or(1);
                if self.pos < self.chars.len() && self.chars[self.pos] == '}' {
                    self.pos += 1;
                    (min_v, Some(min_v))
                } else if self.pos < self.chars.len() && self.chars[self.pos] == ',' {
                    self.pos += 1;
                    let mut num2 = String::new();
                    while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
                        num2.push(self.chars[self.pos]);
                        self.pos += 1;
                    }
                    if self.pos < self.chars.len() && self.chars[self.pos] == '}' {
                        self.pos += 1;
                        let max_v = if num2.is_empty() {
                            None
                        } else {
                            Some(num2.parse().unwrap_or(min_v))
                        };
                        (min_v, max_v)
                    } else {
                        self.pos = save;
                        (1, Some(1))
                    }
                } else {
                    self.pos = save;
                    (1, Some(1))
                }
            }
            _ => (1, Some(1)),
        };
        // Consume optional lazy `?` suffix gracefully
        if self.pos < self.chars.len() && self.chars[self.pos] == '?' && res != (1, Some(1)) {
            self.pos += 1;
        }
        Ok(res)
    }
}

fn atom_matches_char(atom: &RxAtom, ch: char) -> bool {
    match atom {
        RxAtom::Any => ch != '\n',
        RxAtom::Literal(c) => *c == ch,
        RxAtom::Digit(neg) => ch.is_ascii_digit() ^ *neg,
        RxAtom::Word(neg) => (ch.is_ascii_alphanumeric() || ch == '_') ^ *neg,
        RxAtom::Space(neg) => ch.is_whitespace() ^ *neg,
        RxAtom::Class { negated, ranges } => {
            let hit = ranges.iter().any(|(a, b)| ch >= *a && ch <= *b);
            hit ^ *negated
        }
        _ => false,
    }
}

fn match_seq(
    seq: &[RxNode],
    text: &[char],
    pos: usize,
    budget: &mut usize,
) -> Result<Vec<usize>, String> {
    if *budget == 0 {
        return Err("Regex step limit exceeded (ReDoS protection).".into());
    }
    *budget -= 1;
    if seq.is_empty() {
        return Ok(vec![pos]);
    }
    let node = &seq[0];
    let rest = &seq[1..];

    match &node.atom {
        RxAtom::AnchorStart => {
            if pos == 0 {
                match_seq(rest, text, pos, budget)
            } else {
                Ok(Vec::new())
            }
        }
        RxAtom::AnchorEnd => {
            if pos == text.len() {
                match_seq(rest, text, pos, budget)
            } else {
                Ok(Vec::new())
            }
        }
        RxAtom::Group(branches) => {
            let mut positions = vec![pos];
            let mut valid_after_count: Vec<usize> = Vec::new();
            let max_reps = node.max.unwrap_or(text.len().saturating_sub(pos) + 1);
            for rep in 0..=max_reps {
                if rep >= node.min {
                    valid_after_count.extend(&positions);
                }
                if rep == max_reps {
                    break;
                }
                let mut next_positions = Vec::new();
                for &p in &positions {
                    for br in branches {
                        let ends = match_seq(br, text, p, budget)?;
                        for e in ends {
                            if e > p || rep < node.min {
                                if !next_positions.contains(&e) {
                                    next_positions.push(e);
                                }
                            }
                        }
                    }
                }
                if next_positions.is_empty() {
                    break;
                }
                positions = next_positions;
            }
            // Greedy preference: try longest matches first
            valid_after_count.sort_unstable();
            valid_after_count.dedup();
            valid_after_count.reverse();
            let mut out = Vec::new();
            for p in valid_after_count {
                let ends = match_seq(rest, text, p, budget)?;
                for e in ends {
                    if !out.contains(&e) {
                        out.push(e);
                    }
                }
                if !out.is_empty() {
                    return Ok(out);
                }
            }
            Ok(out)
        }
        _ => {
            let max_reps = node.max.unwrap_or(text.len().saturating_sub(pos));
            let mut count = 0;
            while count < max_reps
                && pos + count < text.len()
                && atom_matches_char(&node.atom, text[pos + count])
            {
                count += 1;
            }
            if count < node.min {
                return Ok(Vec::new());
            }
            let mut out = Vec::new();
            for k in (node.min..=count).rev() {
                let ends = match_seq(rest, text, pos + k, budget)?;
                if !ends.is_empty() {
                    out.extend(ends);
                    return Ok(out);
                }
            }
            Ok(out)
        }
    }
}

fn find_first_span(
    branches: &[Vec<RxNode>],
    chars: &[char],
    from: usize,
) -> Result<Option<(usize, usize)>, String> {
    let mut budget = 60_000usize;
    for start in from..=chars.len() {
        for br in branches {
            let ends = match_seq(br, chars, start, &mut budget)?;
            if let Some(&end) = ends.first() {
                return Ok(Some((start, end)));
            }
        }
    }
    Ok(None)
}

pub fn regex_match(text: &str, pattern: &str) -> Result<bool, String> {
    let branches = RxParser::new(pattern).parse_alternation(false)?;
    let chars: Vec<char> = text.chars().collect();
    Ok(find_first_span(&branches, &chars, 0)?.is_some())
}

pub fn regex_find(text: &str, pattern: &str) -> Result<Option<String>, String> {
    let branches = RxParser::new(pattern).parse_alternation(false)?;
    let chars: Vec<char> = text.chars().collect();
    Ok(find_first_span(&branches, &chars, 0)?
        .map(|(s, e)| chars[s..e].iter().collect::<String>()))
}

pub fn regex_find_all(text: &str, pattern: &str) -> Result<Vec<String>, String> {
    let branches = RxParser::new(pattern).parse_alternation(false)?;
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0;
    while pos <= chars.len() {
        if let Some((s, e)) = find_first_span(&branches, &chars, pos)? {
            out.push(chars[s..e].iter().collect());
            pos = if e > s { e } else { s + 1 };
        } else {
            break;
        }
    }
    Ok(out)
}

pub fn regex_replace(text: &str, pattern: &str, replacement: &str) -> Result<String, String> {
    let branches = RxParser::new(pattern).parse_alternation(false)?;
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut pos = 0;
    while pos <= chars.len() {
        if let Some((s, e)) = find_first_span(&branches, &chars, pos)? {
            for ch in &chars[pos..s] {
                out.push(*ch);
            }
            out.push_str(replacement);
            if e > s {
                pos = e;
            } else {
                if s < chars.len() {
                    out.push(chars[s]);
                }
                pos = s + 1;
            }
        } else {
            for ch in &chars[pos..] {
                out.push(*ch);
            }
            break;
        }
    }
    Ok(out)
}

// =============================================================================
// 4. PURE-RUST UTC DATE & TIME (HOWARD HINNANT CIVIL CALENDAR)
// =============================================================================

pub fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn unix_sec() -> i64 {
    unix_ms() / 1000
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m_adj = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

pub fn date_format(ts_sec: i64, fmt: &str) -> String {
    let days = ts_sec.div_euclid(86400);
    let rem = ts_sec.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    fmt.replace("YYYY", &format!("{:04}", y))
        .replace("MM", &format!("{:02}", m))
        .replace("DD", &format!("{:02}", d))
        .replace("HH", &format!("{:02}", hh))
        .replace("mm", &format!("{:02}", mm))
        .replace("ss", &format!("{:02}", ss))
}

pub fn now_iso() -> String {
    date_format(unix_sec(), "YYYY-MM-DDTHH:mm:ssZ")
}

pub fn parse_timestamp_sec(val: &HoneyValue) -> Result<i64, String> {
    match val {
        HoneyValue::Number(n) => {
            let v = *n as i64;
            if v.abs() > 10_000_000_000 {
                Ok(v / 1000) // ms -> sec
            } else {
                Ok(v)
            }
        }
        HoneyValue::Text(s) => {
            let t = s.trim();
            if let Ok(n) = t.parse::<i64>() {
                return Ok(if n.abs() > 10_000_000_000 { n / 1000 } else { n });
            }
            // Parse YYYY-MM-DD[T| HH:mm:ss[Z]]
            let clean = t.trim_end_matches('Z').replace('T', " ");
            let mut parts = clean.split_whitespace();
            let date_part = parts.next().ok_or_else(|| format!("Invalid date '{}'", s))?;
            let dsegs: Vec<&str> = date_part.split('-').collect();
            if dsegs.len() != 3 {
                return Err(format!("Invalid ISO date '{}'", s));
            }
            let y: i64 = dsegs[0].parse().map_err(|_| format!("Invalid year in '{}'", s))?;
            let m: u32 = dsegs[1].parse().map_err(|_| format!("Invalid month in '{}'", s))?;
            let d: u32 = dsegs[2].parse().map_err(|_| format!("Invalid day in '{}'", s))?;
            let mut sec = days_from_civil(y, m, d) * 86400;
            if let Some(time_part) = parts.next() {
                let tsegs: Vec<&str> = time_part.split(':').collect();
                let hh: i64 = tsegs.first().and_then(|x| x.parse().ok()).unwrap_or(0);
                let mm: i64 = tsegs.get(1).and_then(|x| x.parse().ok()).unwrap_or(0);
                let ss: i64 = tsegs
                    .get(2)
                    .and_then(|x| x.split('.').next())
                    .and_then(|x| x.parse().ok())
                    .unwrap_or(0);
                sec += hh * 3600 + mm * 60 + ss;
            }
            Ok(sec)
        }
        _ => Err("Expected timestamp number or ISO date string.".into()),
    }
}

// =============================================================================
// 5. CRYPTO, AUTH, JWT (HS256), PBKDF2, UUID v4, BASE64 & URL ENCODING
// =============================================================================

pub fn base64_decode(raw: &str) -> Result<Vec<u8>, String> {
    let mut clean: Vec<u8> = raw
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .map(|b| match b {
            b'-' => b'+',
            b'_' => b'/',
            other => other,
        })
        .collect();
    while clean.len() % 4 != 0 {
        clean.push(b'=');
    }
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks_exact(4) {
        let v0 = val(chunk[0]).ok_or("Invalid base64 character")?;
        let v1 = val(chunk[1]).ok_or("Invalid base64 character")?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        let v2 = if pad2 { 0 } else { val(chunk[2]).ok_or("Invalid base64 character")? };
        let v3 = if pad3 { 0 } else { val(chunk[3]).ok_or("Invalid base64 character")? };
        let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((triple >> 16) & 0xff) as u8);
        if !pad2 {
            out.push(((triple >> 8) & 0xff) as u8);
        }
        if !pad3 {
            out.push((triple & 0xff) as u8);
        }
    }
    Ok(out)
}

pub fn base64url_encode(bytes: &[u8]) -> String {
    base64_encode(bytes)
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_string()
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            let _ = write!(&mut out, "%{:02X}", b);
        }
    }
    out
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex_str, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut s, "{:02x}", b);
    }
    s
}

pub fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() % 2 != 0 {
        return Err("hex-decode error: odd number of hex characters.".into());
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    let b = clean.as_bytes();
    for i in (0..b.len()).step_by(2) {
        let pair = std::str::from_utf8(&b[i..i + 2]).map_err(|_| "Invalid UTF-8 in hex")?;
        let byte = u8::from_str_radix(pair, 16).map_err(|_| format!("Invalid hex '{}'", pair))?;
        out.push(byte);
    }
    Ok(out)
}

/// RFC 2104 HMAC-SHA256.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha256(key);
        block[..32].copy_from_slice(&hashed);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= block[i];
        opad[i] ^= block[i];
    }
    let mut inner = Vec::with_capacity(64 + msg.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);

    let mut outer = Vec::with_capacity(96);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

pub fn hmac_sha256_hex(key: &[u8], msg: &[u8]) -> String {
    hex_encode(&hmac_sha256(key, msg))
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        d |= x ^ y;
    }
    d == 0
}

/// RFC 2898 PBKDF2-HMAC-SHA256 (32-byte derived key).
pub fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut salt_block = Vec::with_capacity(salt.len() + 4);
    salt_block.extend_from_slice(salt);
    salt_block.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256(password, &salt_block);
    let mut out = u;
    for _ in 1..iterations.max(1) {
        u = hmac_sha256(password, &u);
        for i in 0..32 {
            out[i] ^= u[i];
        }
    }
    out
}

fn entropy_bytes() -> [u8; 32] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = UUID_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let mut seed = Vec::with_capacity(32);
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&seq.to_le_bytes());
    seed.extend_from_slice(&pid.to_le_bytes());
    seed.extend_from_slice(&((&seed as *const _ as usize) as u64).to_le_bytes());
    sha256(&seed)
}

pub fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    b.copy_from_slice(&entropy_bytes()[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub fn password_hash(password: &str) -> String {
    let salt = &entropy_bytes()[..16];
    let iters = 10_000u32;
    let dk = pbkdf2_hmac_sha256(password.as_bytes(), salt, iters);
    format!("pbkdf2${}${}${}", iters, hex_encode(salt), hex_encode(&dk))
}

pub fn password_verify(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 4 || parts[0] != "pbkdf2" {
        return false;
    }
    let Ok(iters) = parts[1].parse::<u32>() else { return false; };
    let Ok(salt) = hex_decode(parts[2]) else { return false; };
    let Ok(expected) = hex_decode(parts[3]) else { return false; };
    let actual = pbkdf2_hmac_sha256(password.as_bytes(), &salt, iters.min(200_000));
    ct_eq(&actual, &expected)
}

pub fn jwt_sign(payload: &HoneyValue, secret: &str, ttl_sec: Option<i64>) -> Result<String, String> {
    let mut map = match payload {
        HoneyValue::Map(m) => m.clone(),
        other => {
            let mut m = BTreeMap::new();
            m.insert("sub".into(), other.clone());
            m
        }
    };
    let now = unix_sec();
    map.entry("iat".into())
        .or_insert(HoneyValue::Number(now as f64));
    if let Some(ttl) = ttl_sec {
        map.insert("exp".into(), HoneyValue::Number((now + ttl) as f64));
    }
    let header_b64 = base64url_encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload_json = json_stringify(&HoneyValue::Map(map), false);
    let payload_b64 = base64url_encode(payload_json.as_bytes());
    let signing_input = format!("{}.{}", header_b64, payload_b64);
    let sig = hmac_sha256(secret.as_bytes(), signing_input.as_bytes());
    Ok(format!("{}.{}", signing_input, base64url_encode(&sig)))
}

pub fn jwt_verify(token: &str, secret: &str) -> Result<HoneyValue, String> {
    let parts: Vec<&str> = token.trim().split('.').collect();
    if parts.len() != 3 {
        return Err("Invalid JWT format.".into());
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let expected_sig = hmac_sha256(secret.as_bytes(), signing_input.as_bytes());
    let actual_sig = base64_decode(parts[2]).map_err(|_| "Invalid JWT signature encoding.")?;
    if !ct_eq(&expected_sig, &actual_sig) {
        return Err("JWT signature verification failed.".into());
    }
    let payload_bytes = base64_decode(parts[1]).map_err(|_| "Invalid JWT payload encoding.")?;
    let payload_str =
        String::from_utf8(payload_bytes).map_err(|_| "Invalid UTF-8 in JWT payload.")?;
    let val = json_parse(&payload_str)?;
    if let HoneyValue::Map(ref m) = val {
        if let Some(HoneyValue::Number(exp)) = m.get("exp") {
            if (unix_sec() as f64) > *exp {
                return Err("JWT has expired.".into());
            }
        }
    }
    Ok(val)
}

// =============================================================================
// 6. C++ / SYSTEMS BINARY & CHECKSUM HELPERS
// =============================================================================

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

// =============================================================================
// 7. PYTHON / C# LINQ COLLECTIONS & DATA PIPELINES
// =============================================================================

fn cmp_honey(a: &HoneyValue, b: &HoneyValue) -> std::cmp::Ordering {
    match (a, b) {
        (HoneyValue::Number(x), HoneyValue::Number(y)) => {
            x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal)
        }
        _ => a.to_display_string().cmp(&b.to_display_string()),
    }
}

pub fn list_sort(items: &[HoneyValue], field: Option<&str>, desc: bool) -> Vec<HoneyValue> {
    let mut v = items.to_vec();
    v.sort_by(|a, b| {
        let ord = match field {
            Some(f) => {
                let ka = match a {
                    HoneyValue::Map(m) => m.get(f).cloned().unwrap_or(HoneyValue::Null),
                    _ => a.clone(),
                };
                let kb = match b {
                    HoneyValue::Map(m) => m.get(f).cloned().unwrap_or(HoneyValue::Null),
                    _ => b.clone(),
                };
                cmp_honey(&ka, &kb)
            }
            None => cmp_honey(a, b),
        };
        if desc { ord.reverse() } else { ord }
    });
    v
}

pub fn list_unique(items: &[HoneyValue]) -> Vec<HoneyValue> {
    let mut out = Vec::new();
    for it in items {
        if !out.contains(it) {
            out.push(it.clone());
        }
    }
    out
}

pub fn list_slice(val: &HoneyValue, start: i64, end: Option<i64>) -> HoneyValue {
    match val {
        HoneyValue::List(items) => {
            let len = items.len() as i64;
            let s = if start < 0 { (len + start).max(0) } else { start.min(len) } as usize;
            let e = match end {
                Some(ev) => {
                    if ev < 0 { (len + ev).max(0) } else { ev.min(len) }
                }
                None => len,
            } as usize;
            if s >= e {
                HoneyValue::List(Vec::new())
            } else {
                HoneyValue::List(items[s..e].to_vec())
            }
        }
        HoneyValue::Text(s) => {
            let chars: Vec<char> = s.chars().collect();
            let len = chars.len() as i64;
            let st = if start < 0 { (len + start).max(0) } else { start.min(len) } as usize;
            let en = match end {
                Some(ev) => {
                    if ev < 0 { (len + ev).max(0) } else { ev.min(len) }
                }
                None => len,
            } as usize;
            if st >= en {
                HoneyValue::Text(String::new())
            } else {
                HoneyValue::Text(chars[st..en].iter().collect())
            }
        }
        _ => HoneyValue::Null,
    }
}

pub fn list_flatten(items: &[HoneyValue]) -> Vec<HoneyValue> {
    let mut out = Vec::new();
    for it in items {
        match it {
            HoneyValue::List(inner) => out.extend(inner.iter().cloned()),
            other => out.push(other.clone()),
        }
    }
    out
}

pub fn list_zip(a: &[HoneyValue], b: &[HoneyValue]) -> Vec<HoneyValue> {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| HoneyValue::List(vec![x.clone(), y.clone()]))
        .collect()
}

pub fn list_chunk(items: &[HoneyValue], size: usize) -> Vec<HoneyValue> {
    let n = size.max(1);
    items.chunks(n).map(|c| HoneyValue::List(c.to_vec())).collect()
}

pub fn list_pluck(items: &[HoneyValue], field: &str) -> Vec<HoneyValue> {
    items
        .iter()
        .map(|it| match it {
            HoneyValue::Map(m) => m.get(field).cloned().unwrap_or(HoneyValue::Null),
            _ => HoneyValue::Null,
        })
        .collect()
}

pub fn list_group_by(items: &[HoneyValue], field: &str) -> HoneyValue {
    let mut groups: BTreeMap<String, Vec<HoneyValue>> = BTreeMap::new();
    for it in items {
        let key = match it {
            HoneyValue::Map(m) => m
                .get(field)
                .map(|v| v.to_display_string())
                .unwrap_or_else(|| "null".into()),
            _ => "null".into(),
        };
        groups.entry(key).or_default().push(it.clone());
    }
    let mut out = BTreeMap::new();
    for (k, v) in groups {
        out.insert(k, HoneyValue::List(v));
    }
    HoneyValue::Map(out)
}

pub fn list_filter_field(
    items: &[HoneyValue],
    field: &str,
    op: &str,
    target: &HoneyValue,
) -> Vec<HoneyValue> {
    items
        .iter()
        .filter(|it| {
            let v = match it {
                HoneyValue::Map(m) => m.get(field).cloned().unwrap_or(HoneyValue::Null),
                _ => (*it).clone(),
            };
            match op {
                "eq" | "==" => v == *target || v.to_display_string() == target.to_display_string(),
                "ne" | "!=" => v != *target && v.to_display_string() != target.to_display_string(),
                "gt" | ">" => v.as_f64() > target.as_f64(),
                "gte" | ">=" => v.as_f64() >= target.as_f64(),
                "lt" | "<" => v.as_f64() < target.as_f64(),
                "lte" | "<=" => v.as_f64() <= target.as_f64(),
                "contains" => v
                    .to_display_string()
                    .to_ascii_lowercase()
                    .contains(&target.to_display_string().to_ascii_lowercase()),
                _ => false,
            }
        })
        .cloned()
        .collect()
}

pub fn list_numeric_stats(items: &[HoneyValue], field: Option<&str>) -> (f64, f64, f64, f64) {
    let mut nums = Vec::new();
    for it in items {
        let v = match (it, field) {
            (HoneyValue::Map(m), Some(f)) => m.get(f),
            (other, None) => Some(other),
            _ => None,
        };
        if let Some(val) = v {
            let n = val.as_f64();
            if n.is_finite() {
                nums.push(n);
            }
        }
    }
    if nums.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let sum: f64 = nums.iter().sum();
    let avg = sum / nums.len() as f64;
    let min = nums.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = nums.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    (sum, avg, min, max)
}

// =============================================================================
// 8. PURE-RUST HTTP/1.1 CLIENT (GET / POST / PUT / PATCH / DELETE)
// =============================================================================

fn decode_chunked(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let Some(crlf) = raw[i..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let sz_str = String::from_utf8_lossy(&raw[i..i + crlf]);
        let sz = usize::from_str_radix(sz_str.split(';').next().unwrap_or("").trim(), 16)
            .unwrap_or(0);
        i += crlf + 2;
        if sz == 0 || i + sz > raw.len() {
            break;
        }
        out.extend_from_slice(&raw[i..i + sz]);
        i += sz + 2;
    }
    out
}

pub fn http_request_native(
    method: &str,
    url: &str,
    headers: &BTreeMap<String, String>,
    body: &str,
) -> Result<HoneyValue, String> {
    let upper_method = method.trim().to_ascii_uppercase();
    let trimmed = url.trim();
    if let Some(rest) = trimmed.strip_prefix("http://") {
        let (host_port, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().unwrap_or(80)),
            None => (host_port, 80u16),
        };
        let mut stream = TcpStream::connect((host, port))
            .map_err(|e| format!("HTTP connect failed ({}:{}): {}", host, port, e))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

        let mut req = format!(
            "{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: HoneyScript/2.4.0\r\nConnection: close\r\n",
            upper_method, path, host_port
        );
        let mut has_ct = false;
        for (k, v) in headers {
            if k.eq_ignore_ascii_case("content-type") {
                has_ct = true;
            }
            if !k.contains('\r') && !k.contains('\n') && !v.contains('\r') && !v.contains('\n') {
                let _ = write!(&mut req, "{}: {}\r\n", k, v);
            }
        }
        if !body.is_empty() {
            if !has_ct {
                let ct = if body.trim_start().starts_with('{') || body.trim_start().starts_with('[')
                {
                    "application/json"
                } else {
                    "text/plain; charset=utf-8"
                };
                let _ = write!(&mut req, "Content-Type: {}\r\n", ct);
            }
            let _ = write!(&mut req, "Content-Length: {}\r\n", body.len());
        }
        req.push_str("\r\n");
        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("HTTP write failed: {}", e))?;
        if !body.is_empty() {
            stream
                .write_all(body.as_bytes())
                .map_err(|e| format!("HTTP body write failed: {}", e))?;
        }
        let mut resp_bytes = Vec::new();
        let _ = stream.take(4 * 1024 * 1024).read_to_end(&mut resp_bytes);

        let split = resp_bytes
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or("Malformed HTTP response")?;
        let head_str = String::from_utf8_lossy(&resp_bytes[..split]);
        let mut raw_body = &resp_bytes[split + 4..];
        let mut lines = head_str.lines();
        let status_line = lines.next().unwrap_or("");
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let mut resp_hdrs = BTreeMap::new();
        let mut is_chunked = false;
        for ln in lines {
            if let Some((k, v)) = ln.split_once(':') {
                let kl = k.trim().to_ascii_lowercase();
                let vt = v.trim().to_string();
                if kl == "transfer-encoding" && vt.to_ascii_lowercase().contains("chunked") {
                    is_chunked = true;
                }
                resp_hdrs.insert(kl, HoneyValue::Text(vt));
            }
        }
        let decoded_chunked;
        if is_chunked {
            decoded_chunked = decode_chunked(raw_body);
            raw_body = &decoded_chunked;
        }
        let body_text = String::from_utf8_lossy(raw_body).into_owned();
        let mut res = BTreeMap::new();
        res.insert("status".into(), HoneyValue::Number(status as f64));
        res.insert("ok".into(), HoneyValue::Bool((200..300).contains(&status)));
        res.insert("body".into(), HoneyValue::Text(body_text));
        res.insert("headers".into(), HoneyValue::Map(resp_hdrs));
        Ok(HoneyValue::Map(res))
    } else if trimmed.starts_with("https://") {
        // Use system `curl` for zero-OpenSSL HTTPS support on Windows/Linux/macOS
        let mut cmd = std::process::Command::new("curl");
        cmd.args(["-sS", "-m", "15", "-X", &upper_method, "-w", "\n%{http_code}"]);
        for (k, v) in headers {
            if !k.contains('\r') && !k.contains('\n') && !v.contains('\r') && !v.contains('\n') {
                cmd.args(["-H", &format!("{}: {}", k, v)]);
            }
        }
        if !body.is_empty() {
            cmd.args(["--data-raw", body]);
        }
        cmd.arg(trimmed);
        let out = cmd
            .output()
            .map_err(|e| format!("HTTPS request failed (curl): {}", e))?;
        let full = String::from_utf8_lossy(&out.stdout);
        let (body_part, code_part) = full.rsplit_once('\n').unwrap_or((&full, "0"));
        let status: u16 = code_part.trim().parse().unwrap_or(0);
        let mut res = BTreeMap::new();
        res.insert("status".into(), HoneyValue::Number(status as f64));
        res.insert("ok".into(), HoneyValue::Bool((200..300).contains(&status)));
        res.insert("body".into(), HoneyValue::Text(body_part.to_string()));
        res.insert("headers".into(), HoneyValue::Map(BTreeMap::new()));
        Ok(HoneyValue::Map(res))
    } else {
        Err(format!("Unsupported HTTP URL '{}' (must start with http:// or https://).", url))
    }
}
