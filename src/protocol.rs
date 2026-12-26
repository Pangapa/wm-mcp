//! Data model exchanged with the agent (docs/PROTOCOL.md).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub screen: String,
    pub focused: bool,
    pub floating: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorJson {
    pub code: String,
    pub message: String,
}

/// The single result shape of every tool and every action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorJson>,
}

impl ToolResult {
    pub fn ok(data: serde_json::Value) -> Self {
        ToolResult { ok: true, data: Some(data), error: None }
    }

    pub fn error(e: crate::error::Error) -> Self {
        ToolResult {
            ok: false,
            data: None,
            error: Some(ErrorJson { code: e.code.to_string(), message: e.message }),
        }
    }

    pub fn from_result<T: Serialize>(result: crate::error::Result<T>) -> Self {
        match result {
            Ok(v) => match serde_json::to_value(v) {
                Ok(json) => ToolResult::ok(json),
                Err(e) => ToolResult::error(crate::error::Error::process_error(format!(
                    "cannot serialize the result: {e}"
                ))),
            },
            Err(e) => ToolResult::error(e),
        }
    }
}

/// An agent action — the same thing as an MCP tool and as one DSL line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Screens,
    Windows { screen: Option<String> },
    Focus { id: Option<u64> },
    Launch { program: String, args: Vec<String>, screen: Option<String> },
    Place {
        id: Option<u64>,
        screen: Option<String>,
        floating: Option<bool>,
        x: Option<i32>,
        y: Option<i32>,
        width: Option<i32>,
        height: Option<i32>,
    },
    Click { id: Option<u64>, x: i32, y: i32, button: u8, clicks: u8 },
    Move { id: Option<u64>, x: i32, y: i32, time_ms: Option<u32> },
    Scroll { id: Option<u64>, x: i32, y: i32, direction: String, count: u8 },
    Type { text: String },
    Key { key: String },
    Screenshot { id: Option<u64>, path: Option<String> },
    Ocr {
        id: Option<u64>,
        path: Option<String>,
        psm: Option<u8>,
        /// crop of the window for OCR (x,y,w,h) — None = whole window
        region: Option<crate::crop::Region>,
        /// crop upscale 1–4 (None = 1; small text reads better at 2–3)
        scale: Option<u8>,
    },
    /// click map: all entries or those matching a phrase
    Map { query: Option<String> },
}
