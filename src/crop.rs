//! A window crop for OCR — `region` (x,y,w,h) and `scale` (upscale 1–4).
//!
//! Why (26.12.2026, Interia on the test laptop): white text of a consent button
//! ("Go to site") on a green bar, 1366×768; tesseract on the whole window
//! missed it (the "consent panel" was read, the button was not). The bottom bar cropped
//! at 800×120 and upscaled 3× (ffmpeg crop + scale) → `psm 6` reads the label. The same is
//! done now by `wm_ocr` with the `region` and `scale` parameters — without cutting outside MCP.
//!
//! Line coordinates come back **relative to the window** (not the crop): x = ox + x'/scale.

use crate::error::{Error, Result};
use crate::ocr::Line;
use std::path::Path;
use std::process::Command;

/// A window region: x, y, width, height (relative to the window, 0,0 = the window's top-left corner).
pub type Region = (i32, i32, i32, i32);

/// Parse `region` from the text `"x,y,w,h"` (as in the glance tool).
pub fn parse_region(text: &str) -> Result<Region> {
    let parts: Vec<&str> = text.split(',').map(|s| s.trim()).collect();
    if parts.len() != 4 {
        return Err(Error::bad_syntax(format!(
            "region: give x,y,w,h (got '{text}')"
        )));
    }
    let mut l = [0i32; 4];
    for (i, c) in parts.iter().enumerate() {
        l[i] = c
            .parse::<i32>()
            .map_err(|_| Error::bad_syntax(format!("region: '{c}' is not a number")))?;
    }
    let (x, y, w, h) = (l[0], l[1], l[2], l[3]);
    if x < 0 || y < 0 {
        return Err(Error::bad_syntax(format!(
            "region: x,y must be >= 0 (got {x},{y})"
        )));
    }
    if w <= 0 || h <= 0 {
        return Err(Error::bad_syntax(format!(
            "region: w,h must be > 0 (got {w},{h})"
        )));
    }
    Ok((x, y, w, h))
}

/// Crop upscale: 1–4 (1 = no upscale).
pub fn check_scale(scale: u8) -> Result<()> {
    if !(1..=4).contains(&scale) {
        return Err(Error::bad_syntax(format!(
            "scale must be 1–4 (got {scale})"
        )));
    }
    Ok(())
}

/// The region must fit inside the window (grim will not screenshot outside the window).
pub fn check_region_in_window(region: Region, width: i32, height: i32) -> Result<()> {
    let (x, y, w, h) = region;
    if x + w > width || y + h > height {
        return Err(Error::bad_syntax(format!(
            "region {x},{y},{w},{h} goes outside the window ({width}x{height})"
        )));
    }
    Ok(())
}

/// ffmpeg arguments: crop the region and upscale `scale`× (lanczos).
/// Pure — testable without a process.
pub fn ffmpeg_args(png_in: &Path, png_out: &Path, region: Region, scale: u8) -> Vec<String> {
    let (x, y, w, h) = region;
    let filter = if scale > 1 {
        format!("crop={w}:{h}:{x}:{y},scale=iw*{scale}:ih*{scale}:flags=lanczos")
    } else {
        format!("crop={w}:{h}:{x}:{y}")
    };
    vec![
        "-y".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-i".to_string(),
        png_in.display().to_string(),
        "-vf".to_string(),
        filter,
        png_out.display().to_string(),
    ]
}

/// Cut the region from a PNG and upscale `scale`× (ffmpeg). Result in `png_out`.
pub fn cut_and_upscale(png_in: &Path, png_out: &Path, region: Region, scale: u8) -> Result<()> {
    check_scale(scale)?;
    if !png_in.exists() {
        return Err(Error::process_error(format!(
            "OCR crop: no such file {}",
            png_in.display()
        )));
    }
    let result = Command::new("ffmpeg")
        .args(ffmpeg_args(png_in, png_out, region, scale))
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::missing_component("ffmpeg is missing (pkg install ffmpeg)")
            } else {
                Error::process_error(format!("ffmpeg: {e}"))
            }
        })?;
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        return Err(Error::process_error(format!(
            "ffmpeg exited with code {:?}: {}",
            result.status.code(),
            stderr.trim()
        )));
    }
    Ok(())
}

/// Convert the lines from the crop (upscaled `scale`×) to window coordinates.
pub fn rescale_lines(lines: Vec<Line>, region: Region, scale: u8) -> Vec<Line> {
    let (ox, oy, _, _) = region;
    let s = scale.max(1) as f64;
    lines
        .into_iter()
        .map(|l| Line {
            x: ox + (l.x as f64 / s).round() as i32,
            y: oy + (l.y as f64 / s).round() as i32,
            width: (l.width as f64 / s).round() as i32,
            height: (l.height as f64 / s).round() as i32,
            ..l
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x: i32, y: i32, width: i32, height: i32) -> Line {
        Line {
            text: "NEXT".to_string(),
            x,
            y,
            width,
            height,
            conf: 88.0,
        }
    }

    #[test]
    fn region_parses_four_numbers() {
        assert_eq!(parse_region("300,570,800,120"), Ok((300, 570, 800, 120)));
        assert_eq!(parse_region(" 0 , 0 , 10 , 10 "), Ok((0, 0, 10, 10)));
        assert!(parse_region("300,570,800").is_err());
        assert!(parse_region("-5,0,10,10").is_err());
        assert!(parse_region("0,0,0,10").is_err());
        assert!(parse_region("a,b,c,d").is_err());
    }

    #[test]
    fn scale_1_to_4() {
        assert!(check_scale(1).is_ok());
        assert!(check_scale(4).is_ok());
        assert!(check_scale(0).is_err());
        assert!(check_scale(5).is_err());
    }

    #[test]
    fn region_outside_window_is_an_error() {
        assert!(check_region_in_window((0, 560, 1366, 208), 1366, 768).is_ok());
        assert!(check_region_in_window((0, 600, 1366, 208), 1366, 768).is_err());
        assert!(check_region_in_window((1300, 0, 100, 10), 1366, 768).is_err());
    }

    #[test]
    fn ffmpeg_filter_crop_and_scale() {
        let a = ffmpeg_args(
            Path::new("/tmp/wm_23.png"),
            Path::new("/tmp/wm_23.ocr.png"),
            (300, 570, 800, 120),
            3,
        );
        assert_eq!(
            a,
            vec![
                "-y",
                "-loglevel",
                "error",
                "-i",
                "/tmp/wm_23.png",
                "-vf",
                "crop=800:120:300:570,scale=iw*3:ih*3:flags=lanczos",
                "/tmp/wm_23.ocr.png"
            ]
        );
        // scale 1 = the crop only, no scale
        let b = ffmpeg_args(
            Path::new("/tmp/a.png"),
            Path::new("/tmp/b.png"),
            (0, 0, 10, 10),
            1,
        );
        assert_eq!(b[6], "crop=10:10:0:0");
    }

    #[test]
    fn lines_come_back_in_window_coordinates() {
        // a word in the crop (300,570) upscaled 3×: x'=90, y'=60 → x=300+30=330, y=570+20=590
        let result = rescale_lines(vec![line(90, 60, 300, 30)], (300, 570, 800, 120), 3);
        assert_eq!(result.len(), 1);
        assert_eq!((result[0].x, result[0].y), (330, 590));
        assert_eq!((result[0].width, result[0].height), (100, 10));
        assert_eq!(result[0].text, "NEXT");
        assert_eq!(result[0].conf, 88.0);
        // scale 1 = shift by the crop origin only
        let w1 = rescale_lines(vec![line(10, 20, 100, 12)], (300, 570, 800, 120), 1);
        assert_eq!((w1[0].x, w1[0].y, w1[0].width, w1[0].height), (310, 590, 100, 12));
    }
}
