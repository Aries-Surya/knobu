//! Clipboard text transforms for Advanced Paste in Knobu.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use regex::Regex;
use serde_json::Value;

pub const TRANSFORMS: &[(&str, &str)] = &[
    ("json_pretty", "Format JSON"),
    ("plain", "Strip Formatting / Plain"),
    ("base64_encode", "Base64 Encode"),
    ("base64_decode", "Base64 Decode"),
    ("url_decode", "URL Decode"),
    ("snake_case", "snake_case"),
    ("camel_case", "camelCase"),
    ("upper", "UPPERCASE"),
    ("lower", "lowercase"),
];

fn words(text: &str) -> Vec<String> {
    let camel_re = Regex::new(r"([a-z0-9])([A-Z])").unwrap();
    let split_re = Regex::new(r"[^a-zA-Z0-9]+").unwrap();
    let spaced = camel_re.replace_all(text.trim(), "$1 $2");
    split_re
        .split(&spaced)
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

pub fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn strip_html(text: &str) -> String {
    let tag_re = Regex::new(r"<[^>]+>").unwrap();
    let ws_re = Regex::new(r"[ \t]+").unwrap();
    let no_tags = tag_re.replace_all(text, "");
    let collapsed = ws_re.replace_all(&no_tags, " ");
    collapsed
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

pub fn transform_text(text: &str, mode: &str) -> Result<String, String> {
    match mode {
        "json_pretty" => {
            let v: Value = serde_json::from_str(text).map_err(|e| format!("Invalid JSON: {e}"))?;
            serde_json::to_string_pretty(&v).map_err(|e| format!("Invalid JSON: {e}"))
        }
        "plain" => Ok(strip_html(text)),
        "base64_encode" => Ok(STANDARD.encode(text.as_bytes())),
        "base64_decode" => {
            let raw = STANDARD
                .decode(text.trim())
                .map_err(|e| format!("Invalid Base64: {e}"))?;
            String::from_utf8(raw).map_err(|e| format!("Invalid Base64 UTF-8: {e}"))
        }
        "url_decode" => Ok(url_decode(text)),
        "snake_case" => {
            let w = words(text);
            if w.is_empty() {
                Ok(text.to_string())
            } else {
                Ok(w.into_iter().map(|s| s.to_lowercase()).collect::<Vec<_>>().join("_"))
            }
        }
        "camel_case" => {
            let w = words(text);
            if w.is_empty() {
                return Ok(text.to_string());
            }
            let mut out = w[0].to_lowercase();
            for part in &w[1..] {
                let mut chars = part.chars();
                if let Some(first) = chars.next() {
                    out.extend(first.to_uppercase());
                    out.push_str(&chars.as_str().to_lowercase());
                }
            }
            Ok(out)
        }
        "upper" => Ok(text.to_uppercase()),
        "lower" => Ok(text.to_lowercase()),
        other => Err(format!("Unknown transform: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_transforms_work() {
        assert_eq!(transform_text(r#"{"a":1}"#, "json_pretty").unwrap(), "{\n  \"a\": 1\n}");
        assert_eq!(transform_text("<b>Hello</b>  world", "plain").unwrap(), "Hello world");
        let b64 = transform_text("knobu 🦀", "base64_encode").unwrap();
        assert_eq!(transform_text(&b64, "base64_decode").unwrap(), "knobu 🦀");
        assert_eq!(transform_text("hello%20world", "url_decode").unwrap(), "hello world");
        assert_eq!(transform_text("helloWorldTest", "snake_case").unwrap(), "hello_world_test");
        assert_eq!(transform_text("hello_world_test", "camel_case").unwrap(), "helloWorldTest");
        assert_eq!(transform_text("Abc", "upper").unwrap(), "ABC");
        assert_eq!(transform_text("Abc", "lower").unwrap(), "abc");
        assert!(transform_text("x", "unknown").is_err());
    }
}
