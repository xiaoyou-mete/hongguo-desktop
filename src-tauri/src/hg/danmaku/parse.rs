// Danmaku response parsing, time/color/mode normalization, and control-char filtering.

use super::MAX_TIME_SECONDS;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn is_valid_danmaku_id(s: &str) -> bool {
    (6..=30).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn is_19_digits(s: &str) -> bool {
    s.len() == 19 && s.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1_760_000_000_000)
}

// ── Parsing & Normalization ────────────────────────────────────────────────

pub(super) struct RawParsedItem {
    pub(super) text: String,
    pub(super) time_seconds: Option<f64>,
    pub(super) color: String,
    pub(super) mode: String,
}

pub(super) struct ParsedPage {
    pub(super) items: Vec<RawParsedItem>,
    pub(super) next_ms: Option<u64>,
    pub(super) has_more: Option<bool>,
}

fn val_as_text(val: Option<&Value>) -> String {
    match val {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(b)) => if *b { "1" } else { "0" }.to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => other.to_string(),
    }
}

fn parse_int_val(val: Option<&Value>) -> Option<i64> {
    match val {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_u64().map(|u| u as i64)),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn to_seconds(val: Option<&Value>) -> Option<f64> {
    let num = match val {
        Some(Value::Number(n)) => n.as_f64()?,
        Some(Value::String(s)) => {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                return None;
            }
            if s.bytes().filter(|&b| b == b'.').count() > 1 {
                return None;
            }
            s.parse::<f64>().ok()?
        }
        _ => return None,
    };
    if !num.is_finite() {
        return None;
    }
    let seconds = num / 1000.0;
    if !(0.0..=MAX_TIME_SECONDS).contains(&seconds) {
        return None;
    }
    Some(seconds)
}

pub(super) fn normalize_color(val: Option<&Value>) -> String {
    match val {
        Some(Value::Number(n)) => {
            if let Some(v) = n.as_i64() {
                if v >= 0 {
                    return format!("#{:06X}", (v as u64) & 0xFFFFFF);
                }
            } else if let Some(v) = n.as_f64() {
                if v.is_finite() && v >= 0.0 {
                    return format!("#{:06X}", (v as u64) & 0xFFFFFF);
                }
            }
            "#FFFFFF".to_string()
        }
        Some(Value::String(raw)) => {
            let text = raw.trim();
            if text.is_empty() {
                return "#FFFFFF".to_string();
            }
            if text.len() == 7
                && text.starts_with('#')
                && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return text.to_ascii_uppercase();
            }
            if text.len() == 4
                && text.starts_with('#')
                && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                let mut out = String::with_capacity(7);
                out.push('#');
                for ch in text[1..].chars() {
                    let up = ch.to_ascii_uppercase();
                    out.push(up);
                    out.push(up);
                }
                return out;
            }
            if let Some(hex_part) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                if !hex_part.is_empty() && hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
                    if let Ok(v) = u64::from_str_radix(hex_part, 16) {
                        return format!("#{:06X}", v & 0xFFFFFF);
                    }
                }
                return "#FFFFFF".to_string();
            }
            if text.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(v) = text.parse::<u64>() {
                    return format!("#{:06X}", v & 0xFFFFFF);
                }
            }
            "#FFFFFF".to_string()
        }
        _ => "#FFFFFF".to_string(),
    }
}

fn normalize_mode(holders: &[Option<&Value>]) -> String {
    for holder in holders.iter().flatten() {
        let Some(obj) = holder.as_object() else {
            continue;
        };
        for key in ["mode", "danmaku_type", "position", "fix_type", "danmaku_position"] {
            if let Some(val) = obj.get(key) {
                if val.is_null() {
                    continue;
                }
                let token = val_as_text(Some(val)).trim().to_ascii_lowercase();
                if matches!(token.as_str(), "top" | "2" | "fix_top" | "顶部") {
                    return "top".to_string();
                }
                if matches!(token.as_str(), "bottom" | "3" | "fix_bottom" | "底部") {
                    return "bottom".to_string();
                }
            }
        }
    }
    "scroll".to_string()
}

pub(super) fn clean_control(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let code = ch as u32;
        if code < 0x20 || code == 0x7F || ch == '\u{2028}' || ch == '\u{2029}' {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out.trim().to_string()
}

pub(super) fn parse_page(payload: &Value, vid: &str) -> ParsedPage {
    let empty = ParsedPage {
        items: Vec::new(),
        next_ms: None,
        has_more: None,
    };
    let Some(data) = payload.get("data").and_then(|v| v.as_object()) else {
        return empty;
    };
    let rows = data
        .get("data_list")
        .and_then(|v| v.as_array())
        .map(|v| v.as_slice())
        .unwrap_or(&[]);

    let mut next_ms: Option<i64> = None;
    let mut has_more: Option<bool> = None;

    if let Some(extra) = data.get("extra").and_then(|v| v.as_object()) {
        if let Some(parsed) = parse_int_val(extra.get("next_query_danmaku_list_time")) {
            next_ms = Some(parsed);
        }
    }

    if let Some(info) = data.get("common_list_info").and_then(|v| v.as_object()) {
        if let Some(flag) = info.get("has_more") {
            match flag {
                Value::Bool(b) => has_more = Some(*b),
                Value::String(s) => {
                    let low = s.trim().to_ascii_lowercase();
                    has_more = Some(matches!(low.as_str(), "1" | "true" | "yes"));
                }
                _ => {
                    let s = val_as_text(Some(flag));
                    if !s.is_empty() {
                        let low = s.trim().to_ascii_lowercase();
                        has_more = Some(!matches!(low.as_str(), "0" | "false" | "no"));
                    }
                }
            }
        }

        let cursor_owned: Option<Value> = match info.get("cursor") {
            Some(Value::String(s)) if s.trim().starts_with('{') => serde_json::from_str(s).ok(),
            Some(v @ Value::Object(_)) => Some(v.clone()),
            _ => None,
        };
        if let Some(cursor_obj) = cursor_owned.as_ref().and_then(|v| v.as_object()) {
            for key in ["end_offset_time", "next_offset_time", "offset"] {
                if let Some(candidate) = parse_int_val(cursor_obj.get(key)) {
                    if next_ms.map_or(true, |cur| candidate > cur) {
                        next_ms = Some(candidate);
                    }
                    break;
                }
            }
        }
    }

    if has_more == Some(false) {
        next_ms = None;
    }

    let mut items = Vec::with_capacity(rows.len());
    for raw in rows {
        let Some(comment) = raw.get("comment") else {
            continue;
        };
        if !comment.is_object() {
            continue;
        }
        let common = comment.get("common");
        let group_id = val_as_text(common.and_then(|c| c.get("group_id")));
        if !group_id.is_empty() && group_id != vid {
            continue;
        }
        if val_as_text(common.and_then(|c| c.get("status"))) != "1" {
            continue;
        }

        let content = common.and_then(|c| c.get("content"));
        let text = val_as_text(content.and_then(|c| c.get("text")));

        let expand = comment.get("expand");
        let time_val = expand
            .and_then(|e| e.get("offset_time"))
            .filter(|v| !v.is_null())
            .or_else(|| comment.get("offset_time").filter(|v| !v.is_null()));

        let mut color_val: Option<&Value> = None;
        for holder in [content, common, expand, Some(comment)] {
            let Some(obj) = holder.and_then(|h| h.as_object()) else {
                continue;
            };
            for key in ["color", "font_color", "text_color", "col"] {
                if let Some(v) = obj.get(key) {
                    if !v.is_null() {
                        color_val = Some(v);
                        break;
                    }
                }
            }
            if color_val.is_some() {
                break;
            }
        }

        items.push(RawParsedItem {
            text,
            time_seconds: to_seconds(time_val),
            color: normalize_color(color_val),
            mode: normalize_mode(&[Some(raw), Some(comment)]),
        });
    }

    let final_next = next_ms.and_then(|v| if v > 0 { Some(v as u64) } else { None });
    ParsedPage {
        items,
        next_ms: final_next,
        has_more,
    }
}

// ── Signing (exact port of danmaku-sign.js) ───────────────────────────────

