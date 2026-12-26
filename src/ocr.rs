//! OCR of a window — `tesseract file stdout -l pol+eng tsv` → lines with position.
//!
//! Line coordinates are relative to the window (the screenshot is of the window), and a line
//! groups words (level 5) by (block, par, line). `conf` is the mean confidence of the
//! words in the line (0–100). Text columns in TSV come last and may contain spaces.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// mean confidence of the words in the line, 0–100, rounded to 0.1 (f64 so that JSON
    /// does not show 85.19999694824219 from f32 — measured 26.12.2026)
    pub conf: f64,
}

/// Parse the tesseract TSV output.
pub fn parse_tsv(tsv: &str) -> Vec<Line> {
    // key: (block_num, par_num, line_num) → accumulator
    use std::collections::BTreeMap;
    struct Acc {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        words: Vec<String>,
        conf_sum: f64,
        conf_count: u32,
    }
    let mut map: BTreeMap<(i32, i32, i32), Acc> = BTreeMap::new();

    for (nr, row) in tsv.lines().enumerate() {
        if nr == 0 && row.starts_with("level") {
            continue;
        }
        let cols: Vec<&str> = row.split('\t').collect();
        if cols.len() < 12 {
            continue;
        }
        if cols[0] != "5" {
            continue; // words only
        }
        let num = |s: &str| -> i32 { s.trim().parse::<i32>().unwrap_or(0) };
        let (b, p, l) = (num(cols[2]), num(cols[3]), num(cols[4]));
        let left = num(cols[6]);
        let top = num(cols[7]);
        let width = num(cols[8]);
        let height = num(cols[9]);
        let conf = cols[10].trim().parse::<f64>().unwrap_or(0.0);
        let text = cols[11].trim();
        if text.is_empty() {
            continue;
        }
        let acc = map.entry((b, p, l)).or_insert(Acc {
            x: left,
            y: top,
            x2: left + width,
            y2: top + height,
            words: Vec::new(),
            conf_sum: 0.0,
            conf_count: 0,
        });
        acc.x = acc.x.min(left);
        acc.y = acc.y.min(top);
        acc.x2 = acc.x2.max(left + width);
        acc.y2 = acc.y2.max(top + height);
        acc.words.push(text.to_string());
        if conf >= 0.0 {
            acc.conf_sum += conf;
            acc.conf_count += 1;
        }
    }

    let mut lines: Vec<Line> = map
        .into_values()
        .map(|acc| Line {
            text: acc.words.join(" "),
            x: acc.x,
            y: acc.y,
            width: acc.x2 - acc.x,
            height: acc.y2 - acc.y,
            conf: if acc.conf_count > 0 {
                (acc.conf_sum / acc.conf_count as f64 * 10.0).round() / 10.0
            } else {
                0.0
            },
        })
        .collect();
    // reading order: top to bottom, then left to right
    lines.sort_by(|a, b| a.y.cmp(&b.y).then(a.x.cmp(&b.x)));
    lines
}

/// Tesseract PSM (Page Segmentation Mode) — allowed 0–13.
///
/// The default psm (3, when not given) reads pages with paragraphs well, but does not
/// see buttons in X11 dialogs (xmessage "KONIEC" — measured 26.12.2026);
/// for such windows use `psm=6` (one text block) or `psm=11` (sparse text).
pub fn check_psm(psm: u8) -> Result<()> {
    if psm > 13 {
        return Err(Error::bad_syntax(format!(
            "psm must be 0–13 (got {psm})"
        )));
    }
    Ok(())
}

/// Tesseract arguments: `file stdout -l lang [--psm N] tsv` (pure — testable).
pub fn tesseract_args(png: &Path, lang: &str, psm: Option<u8>) -> Vec<String> {
    let mut a = vec![
        png.display().to_string(),
        "stdout".to_string(),
        "-l".to_string(),
        lang.to_string(),
    ];
    if let Some(p) = psm {
        a.push("--psm".to_string());
        a.push(p.to_string());
    }
    a.push("tsv".to_string());
    a
}

/// Run tesseract on a PNG and return the lines.
pub fn ocr_file(png: &Path, lang: &str, psm: Option<u8>) -> Result<Vec<Line>> {
    if !png.exists() {
        return Err(Error::process_error(format!(
            "OCR: no such file {}",
            png.display()
        )));
    }
    if let Some(p) = psm {
        check_psm(p)?;
    }
    let result = Command::new("tesseract")
        .args(tesseract_args(png, lang, psm))
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::missing_component("tesseract is missing (pkg install tesseract)")
            } else {
                Error::process_error(format!("tesseract: {e}"))
            }
        })?;
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        return Err(Error::process_error(format!(
            "tesseract exited with code {:?}: {}",
            result.status.code(),
            stderr.trim()
        )));
    }
    let text = String::from_utf8_lossy(&result.stdout);
    Ok(parse_tsv(&text))
}
