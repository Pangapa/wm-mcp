//! The click map — known page windows (cookie consents, Firefox popups) that
//! cover the content. File: `~/.config/wm_mcp/click-map.jsonl`.
//!
//! The MCP server appends `hint` to a result itself when the window text (title
//! or OCR lines) matches a domain pattern or one of the `words` phrases — the hint
//! comes together with `wm_windows` / `wm_ocr`, without reading the file by hand
//! (26.12.2026, Kacper's words).
//!
//! Path: `WM_MAP` (env) → `~/.config/wm_mcp/click-map.jsonl`. No file = zero hints
//! (not an error).
//!
//! The `often` field says whether the window shows up every time: cookies accepted once
//! stay in the profile and the panel does not come back; the translate popup is disabled in
//! `user.js`; "Restore Session" only after a hard kill of the session.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// older field names from the Polish map files stay readable (alias)
    #[serde(default, alias = "data")]
    pub date: String,
    #[serde(alias = "wzorzec")]
    pub pattern: String,
    #[serde(default, alias = "sytuacja")]
    pub situation: String,
    #[serde(default, alias = "slowa")]
    pub words: Vec<String>,
    #[serde(default, alias = "klik")]
    pub click: Vec<String>,
    #[serde(default, alias = "gdzie")]
    pub r#where: String,
    #[serde(default, alias = "po")]
    pub after: Vec<String>,
    /// how often the window shows up (e.g. "once per profile — after consent it does not come back")
    #[serde(default, alias = "czesto")]
    pub often: Option<String>,
    #[serde(default, alias = "pomiar")]
    pub measurement: String,
    #[serde(default, alias = "zrodlo")]
    pub source: String,
}

/// Lowercase + no Polish diacritics — OCR loses them ("Uzytkowniku").
pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ą' => 'a',
            'ć' => 'c',
            'ę' => 'e',
            'ł' => 'l',
            'ń' => 'n',
            'ó' => 'o',
            'ś' => 's',
            'ź' => 'z',
            'ż' => 'z',
            c => c,
        })
        .collect()
}

/// Where the map lives: WM_MAP → ~/.config/wm_mcp/click-map.jsonl.
pub fn path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("WM_MAP") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let home = std::env::var("HOME").ok()?;
    let p = PathBuf::from(&home).join(".config/wm_mcp/click-map.jsonl");
    if p.is_file() {
        return Some(p);
    }
    None
}

/// Load entries from a file (JSONL lines; a broken line is skipped, it does not kill the map).
pub fn load_from(file: &std::path::Path) -> Vec<Entry> {
    let Ok(content) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| serde_json::from_str::<Entry>(l).ok())
        .collect()
}

pub fn load() -> Vec<Entry> {
    match path() {
        Some(p) => load_from(&p),
        None => Vec::new(),
    }
}

/// Entry keys to match against the window title: the whole pattern (`interia.pl`) and
/// the label (`interia`) — labels shorter than 4 characters ("wp") only as a whole,
/// so as not to catch ordinary words.
fn keys(w: &Entry) -> Vec<String> {
    let full = normalize(&w.pattern);
    let mut out = vec![full.clone()];
    if let Some((label, _)) = full.split_once('.') {
        if label.chars().count() >= 4 && label != full {
            out.push(label.to_string());
        }
    }
    out
}

/// How an entry matches the window:
/// - `words` — a phrase from OCR or from the title (proof the panel is on screen); weight 3;
/// - `pattern` — a domain with a dot (`interia.pl`, `wp.pl`) or its label,
///   but **only in the window title** (in the page body the word "Allegro" is e.g. a
///   stock quote in a ticker — see the 26.12.2026 measurement: biznes.interia.pl gave a false
///   Allegro hint from the line "ALLEGRO 75,5000"); weight 2.
/// A pattern without a dot ("firefox") does not match on its own — it works through `words`
/// ("Translate from", "Restore Session").
pub fn match_entry(w: &Entry, title_norm: &str, text_norm: &str) -> Option<(String, u8)> {
    if title_norm.is_empty() && text_norm.is_empty() {
        return None;
    }
    let whole = format!("{title_norm}\n{text_norm}");
    for s in &w.words {
        let n = normalize(s);
        if !n.is_empty() && whole.contains(&n) {
            return Some((format!("word: {s}"), 3));
        }
    }
    if !w.pattern.contains('.') || title_norm.is_empty() {
        return None;
    }
    for k in keys(w) {
        if k.chars().count() >= 3 && title_norm.contains(&k) {
            return Some((format!("pattern: {k}"), 2));
        }
    }
    None
}

fn to_json(w: &Entry, matched: Option<&str>) -> Value {
    let mut v = json!({
        "pattern": w.pattern,
        "situation": w.situation,
        "often": w.often,
        "words": w.words,
        "click": w.click,
        "where": w.r#where,
        "after": w.after,
        "measurement": w.measurement,
    });
    if let Some(t) = matched {
        v["matched"] = json!(t);
    }
    v
}

/// Hints for a window: `title` (window titles, app_id) and `text` (OCR lines)
/// — max 4.
pub fn hints(title: &str, text: &str) -> Vec<Value> {
    hints_from(&load(), title, text)
}

/// The same on a given entry list (tests without a file or env).
pub fn hints_from(entries: &[Entry], title: &str, text: &str) -> Vec<Value> {
    let tt = normalize(title);
    let tk = normalize(text);
    if tt.is_empty() && tk.is_empty() {
        return Vec::new();
    }
    let mut matched: Vec<(u8, Value, String)> = entries
        .iter()
        .filter_map(|w| {
            let (hit, weight) = match_entry(w, &tt, &tk)?;
            Some((weight, to_json(w, Some(&hit)), normalize(&w.pattern)))
        })
        .collect();
    // a longer domain beats a shorter label: a google.com entry drops when
    // another matched entry is its subdomain (gemini.google.com) — the google.com consent
    // panel does not concern the Gemini page (26.12.2026: the title "Google Gemini —
    // Mozilla Firefox" caught both). The filter concerns pattern matches only —
    // a `words` match (evidence from the screen) stays.
    let domains: Vec<String> = matched
        .iter()
        .filter(|(_, _, p)| p.contains('.'))
        .map(|(_, _, p)| p.clone())
        .collect();
    matched.retain(|(_, v, p)| {
        let by_pattern = v
            .get("matched")
            .and_then(|t| t.as_str())
            .map(|t| t.starts_with("pattern:"))
            .unwrap_or(false);
        if !by_pattern || !p.contains('.') {
            return true;
        }
        !domains.iter().any(|d| d != p && d.ends_with(&format!(".{p}")))
    });
    matched.sort_by(|a, b| b.0.cmp(&a.0));
    matched.into_iter().take(4).map(|(_, v, _)| v).collect()
}

/// All entries or those matching a phrase (any field).
pub fn search(phrase: Option<&str>) -> Vec<Value> {
    let entries = load();
    match phrase.map(normalize).filter(|f| !f.is_empty()) {
        None => entries.iter().map(|w| to_json(w, None)).collect(),
        Some(f) => entries
            .iter()
            .filter(|w| {
                let mut text = format!(
                    "{} {} {} {} {} {}",
                    w.pattern,
                    w.situation,
                    w.r#where,
                    w.after.join(" "),
                    w.click.join(" "),
                    w.often.clone().unwrap_or_default()
                );
                text.push(' ');
                text.push_str(&w.words.join(" "));
                normalize(&text).contains(&f)
            })
            .map(|w| to_json(w, None))
            .collect(),
    }
}
