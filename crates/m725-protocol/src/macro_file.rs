//! JSON file formats for macros: M725 Control's local library
//! (`m725-control-macros`, version 1) and the original app's single-macro
//! `.mac` layout observed in the 2026-12-27 captures.
//!
//! Zero-dependency, strict parsing: unknown fields are ignored, malformed
//! structure and invalid events are reported with a path/row message.

use crate::macros::{
    validate_macro_event, Macro, MacroEvent, MACRO_EVENT_KEYBOARD, MACRO_EVENT_MOUSE,
};

pub const MACRO_LIBRARY_FORMAT: &str = "m725-control-macros";
pub const MACRO_LIBRARY_VERSION: u32 = 1;
/// `Version` written into exported single-macro `.mac` files (observed value).
pub const MAC_FILE_VERSION: u32 = 64;

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(fields) => Some(fields),
            _ => None,
        }
    }

    fn field(&self, name: &str) -> Option<&Json> {
        self.as_object()?.iter().rev().find(|(key, _)| key == name).map(|(_, value)| value)
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
}

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    _src: &'a str,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self { chars: src.chars().collect(), pos: 0, _src: src }
    }

    fn err<T>(&self, message: impl Into<String>) -> Result<T, String> {
        Err(format!("{} at character {}", message.into(), self.pos + 1))
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.pos += 1;
        }
    }

    fn hex4(&mut self) -> Result<u16, String> {
        let mut value = 0u16;
        for _ in 0..4 {
            let Some(ch) = self.bump() else {
                return self.err("unterminated unicode escape");
            };
            let Some(digit) = ch.to_digit(16) else {
                return self.err("invalid unicode escape");
            };
            value = value * 16 + digit as u16;
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<String, String> {
        if self.bump() != Some('"') {
            return self.err("expected a string");
        }
        let mut out = String::new();
        loop {
            let Some(ch) = self.bump() else {
                return self.err("unterminated string");
            };
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let Some(esc) = self.bump() else {
                        return self.err("unterminated escape");
                    };
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let first = self.hex4()?;
                            let code = if (0xD800..=0xDBFF).contains(&first) {
                                if self.bump() != Some('\\') || self.bump() != Some('u') {
                                    return self.err("unpaired surrogate escape");
                                }
                                let second = self.hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&second) {
                                    return self.err("invalid low surrogate escape");
                                }
                                0x10000
                                    + (((first - 0xD800) as u32) << 10)
                                    + (second - 0xDC00) as u32
                            } else if (0xDC00..=0xDFFF).contains(&first) {
                                return self.err("unexpected low surrogate escape");
                            } else {
                                first as u32
                            };
                            let Some(decoded) = char::from_u32(code) else {
                                return self.err("invalid unicode escape");
                            };
                            out.push(decoded);
                        }
                        _ => return self.err("unknown string escape"),
                    }
                }
                c if (c as u32) < 0x20 => return self.err("control character in string"),
                c => out.push(c),
            }
        }
    }

    fn number_text(&mut self) -> Result<String, String> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
        {
            self.pos += 1;
        }
        if self.pos == start {
            return self.err("expected a number");
        }
        Ok(self.chars[start..self.pos].iter().collect())
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"') => Ok(Json::Str(self.string()?)),
            Some(c) if c == '-' || c.is_ascii_digit() => Ok(Json::Number(self.number_text()?)),
            Some('t') => self.keyword("true").map(|_| Json::Bool(true)),
            Some('f') => self.keyword("false").map(|_| Json::Bool(false)),
            Some('n') => self.keyword("null").map(|_| Json::Null),
            _ => self.err("expected a JSON value"),
        }
    }

    fn keyword(&mut self, word: &str) -> Result<(), String> {
        for expected in word.chars() {
            if self.bump() != Some(expected) {
                return self.err("invalid literal");
            }
        }
        Ok(())
    }

    fn object(&mut self) -> Result<Json, String> {
        if self.bump() != Some('{') {
            return self.err("expected an object");
        }
        let mut fields = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.skip_ws();
            let key = self.string()?;
            self.skip_ws();
            if self.bump() != Some(':') {
                return self.err("expected ':' after a key");
            }
            let value = self.value()?;
            fields.push((key, value));
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some('}') => return Ok(Json::Object(fields)),
                _ => return self.err("expected ',' or '}' in the JSON object"),
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        if self.bump() != Some('[') {
            return self.err("expected an array");
        }
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some(']') => return Ok(Json::Array(items)),
                _ => return self.err("expected ',' or ']' in the JSON array"),
            }
        }
    }
}

fn parse_json(text: &str) -> Result<Json, String> {
    let trimmed = text.trim_start_matches('\u{FEFF}');
    if trimmed.trim().is_empty() {
        return Err("the file is empty".into());
    }
    let mut parser = Parser::new(trimmed);
    let value = parser.value()?;
    parser.skip_ws();
    if parser.peek().is_some() {
        return parser.err("unexpected text after the JSON value");
    }
    Ok(value)
}

fn integer_of(value: &Json) -> Option<i64> {
    match value {
        Json::Number(text) => text.parse::<i64>().ok(),
        _ => None,
    }
}

fn parse_event(value: &Json, macro_index: usize, event_index: usize) -> Result<MacroEvent, String> {
    let where_ = format!("Macro {} event {}", macro_index + 1, event_index + 1);
    let action = value
        .field("Action")
        .and_then(Json::as_str)
        .ok_or_else(|| format!("{where_}: missing string \"Action\" (\"down\" or \"up\")"))?;
    let down = match action {
        "down" => true,
        "up" => false,
        other => return Err(format!("{where_}: unsupported Action {other:?} (expected \"down\" or \"up\")")),
    };
    let button = value
        .field("Button")
        .and_then(integer_of)
        .ok_or_else(|| format!("{where_}: missing integer \"Button\""))?;
    if !(0..=255).contains(&button) {
        return Err(format!("{where_}: Button {button} is outside 0..=255"));
    }
    let delay_token = value.field("Delay").ok_or_else(|| format!("{where_}: missing \"Delay\""))?;
    let delay: u64 = match delay_token {
        Json::Str(text) => text
            .trim()
            .parse::<u64>()
            .map_err(|_| format!("{where_}: Delay {text:?} is not a decimal millisecond value"))?,
        Json::Number(text) => text
            .parse::<u64>()
            .map_err(|_| format!("{where_}: Delay {text:?} is not a whole millisecond value"))?,
        _ => return Err(format!("{where_}: Delay must be a decimal string or integer")),
    };
    if delay > u16::MAX as u64 {
        return Err(format!("{where_}: Delay {delay} ms is over the 65535 ms maximum"));
    }
    let ty = value
        .field("Type")
        .and_then(integer_of)
        .ok_or_else(|| format!("{where_}: missing integer \"Type\""))?;
    let code = match ty {
        v if v == MACRO_EVENT_KEYBOARD as i64 => MACRO_EVENT_KEYBOARD,
        v if v == MACRO_EVENT_MOUSE as i64 => MACRO_EVENT_MOUSE,
        other => {
            return Err(format!(
                "{where_}: unsupported Type {other} (expected 10 for a key or 1 for a mouse button)"
            ));
        }
    };
    let event = MacroEvent { delay_ms: delay as u16, code, button: button as u8, down };
    validate_macro_event(&event).map_err(|e| format!("{where_}: {e}"))?;
    Ok(event)
}

fn parse_macro_object(value: &Json, fallback_name: Option<&str>, index: usize) -> Result<Macro, String> {
    if value.as_object().is_none() {
        return Err(format!("Macro {} is not a JSON object", index + 1));
    }
    let guid = match value.field("Guid") {
        Some(v) => v
            .as_str()
            .ok_or_else(|| format!("Macro {}: \"Guid\" must be a string", index + 1))?
            .to_string(),
        None => String::new(),
    };
    let name = match value.field("MacroName") {
        Some(v) => v
            .as_str()
            .ok_or_else(|| format!("Macro {}: \"MacroName\" must be a string", index + 1))?
            .to_string(),
        None => fallback_name.unwrap_or("").to_string(),
    };
    let events_json = match value.field("Events") {
        Some(Json::Array(items)) => items,
        Some(_) => return Err(format!("Macro {}: \"Events\" must be an array", index + 1)),
        None => return Err(format!("Macro {}: missing \"Events\" array", index + 1)),
    };
    if events_json.is_empty() {
        return Err(format!("Macro {} has no steps (the Events array is empty)", index + 1));
    }
    let mut events = Vec::with_capacity(events_json.len());
    for (i, event_json) in events_json.iter().enumerate() {
        events.push(parse_event(event_json, index, i)?);
    }
    Ok(Macro { guid, name, events })
}

/// Parse one `.mac` object (original app layout: `Events`, `Guid`,
/// `MacroName`, `Version` 64; `Guid`/`MacroName` may be absent).
pub fn parse_mac_object(text: &str) -> Result<Macro, String> {
    let json = parse_json(text)?;
    if json.as_object().is_none() {
        return Err("expected a JSON object for a .mac macro".into());
    }
    if json.field("Format").is_some() {
        return Err("this is an M725 Control macro library file, not a single .mac macro".into());
    }
    if let Some(version) = json.field("Version") {
        match integer_of(version) {
            Some(v) if v == MAC_FILE_VERSION as i64 => {}
            Some(v) => {
                return Err(format!(
                    "unsupported .mac Version {v}; this build reads Version {MAC_FILE_VERSION}"
                ));
            }
            None => return Err("\"Version\" must be an integer".into()),
        }
    }
    parse_macro_object(&json, None, 0).map_err(|e| e.replace("Macro 1", "The .mac file"))
}

/// Parse the local library file (`Format: "m725-control-macros"`, version 1).
pub fn parse_macro_library(text: &str) -> Result<Vec<Macro>, String> {
    let json = parse_json(text)?;
    match json.field("Format").and_then(Json::as_str) {
        Some(MACRO_LIBRARY_FORMAT) => {}
        Some(other) => {
            return Err(format!(
                "unsupported macro library format {other:?} (expected {MACRO_LIBRARY_FORMAT:?})"
            ));
        }
        None => {
            return Err(format!(
                "not an M725 Control macro library (missing \"Format\": {MACRO_LIBRARY_FORMAT:?})"
            ));
        }
    }
    match json.field("Version").and_then(integer_of) {
        Some(v) if v == MACRO_LIBRARY_VERSION as i64 => {}
        Some(v) => {
            return Err(format!(
                "unsupported macro library version {v}; this build reads version {MACRO_LIBRARY_VERSION}"
            ));
        }
        None => return Err("the macro library has no integer \"Version\"".into()),
    }
    let Some(Json::Array(items)) = json.field("Macros") else {
        return Err("the macro library has no \"Macros\" array".into());
    };
    let mut macros = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        macros.push(parse_macro_object(item, None, i)?);
    }
    Ok(macros)
}

/// Parse either a macro library file or a single `.mac` file (used by the CLI
/// `macro upload --file` and `keymap set --macros` options).
pub fn parse_macros_file(text: &str) -> Result<Vec<Macro>, String> {
    let json = parse_json(text)?;
    if json.field("Format").is_some() {
        // Re-parse via the library path so Format/Version errors stay uniform.
        parse_macro_library(text)
    } else {
        parse_mac_object(text).map(|m| vec![m])
    }
}

fn json_string_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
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

fn format_event(event: &MacroEvent) -> String {
    format!(
        "{{\"Action\":\"{}\",\"Button\":{},\"Delay\":\"{}\",\"Type\":{}}}",
        if event.down { "down" } else { "up" },
        event.button,
        event.delay_ms,
        event.code
    )
}

fn format_events(events: &[MacroEvent], indent: &str) -> String {
    let mut out = String::new();
    for (i, event) in events.iter().enumerate() {
        out.push_str(indent);
        out.push_str(&format_event(event));
        if i + 1 < events.len() {
            out.push(',');
        }
        out.push_str("\r\n");
    }
    out
}

/// Format the local library JSON (version 1). Every macro must already be
/// valid (see [`validate_macro_event`] and the builder).
pub fn format_macro_library(macros: &[Macro]) -> String {
    let mut out = String::new();
    out.push_str("{\r\n");
    out.push_str(&format!("  \"Format\": \"{MACRO_LIBRARY_FORMAT}\",\r\n"));
    out.push_str(&format!("  \"Version\": {MACRO_LIBRARY_VERSION},\r\n"));
    if macros.is_empty() {
        out.push_str("  \"Macros\": []\r\n");
    } else {
        out.push_str("  \"Macros\": [\r\n");
        for (mi, m) in macros.iter().enumerate() {
            out.push_str("    {\r\n");
            out.push_str(&format!("      \"Guid\": {},\r\n", json_string_literal(&m.guid)));
            out.push_str(&format!("      \"MacroName\": {},\r\n", json_string_literal(&m.name)));
            out.push_str("      \"Events\": [\r\n");
            out.push_str(&format_events(&m.events, "        "));
            out.push_str("      ]\r\n");
            out.push_str(if mi + 1 < macros.len() { "    },\r\n" } else { "    }\r\n" });
        }
        out.push_str("  ]\r\n");
    }
    out.push_str("}\r\n");
    out
}

/// Format one single-macro `.mac` file (the original app's observed layout).
pub fn format_mac_file(macro_: &Macro) -> String {
    let mut out = String::new();
    out.push_str("{\r\n");
    out.push_str("  \"Events\": [\r\n");
    out.push_str(&format_events(&macro_.events, "    "));
    out.push_str("  ],\r\n");
    out.push_str(&format!("  \"Guid\": {},\r\n", json_string_literal(&macro_.guid)));
    out.push_str(&format!("  \"MacroName\": {},\r\n", json_string_literal(&macro_.name)));
    out.push_str(&format!("  \"Version\": {MAC_FILE_VERSION}\r\n"));
    out.push_str("}\r\n");
    out
}

/// Validate a whole list the way the payload builder would (used by the GUI
/// before saving a library so invalid data never hits disk).
pub fn validate_macro_library(macros: &[Macro]) -> Result<(), String> {
    if let Some((i, _)) = macros.iter().enumerate().find(|(_, m)| m.events.is_empty()) {
        return Err(format!("Macro {} has no steps; a macro needs at least one step", i + 1));
    }
    for (i, m) in macros.iter().enumerate() {
        for (j, event) in m.events.iter().enumerate() {
            validate_macro_event(event).map_err(|e| format!("Macro {} step {}: {e}", i + 1, j + 1))?;
        }
    }
    Ok(())
}
