//! wm_mcp — a window manager for an AI agent: sway (Wayland) + an MCP server.
//! One feature = one module (docs/RULES.md).

pub mod actions;
pub mod crop;
pub mod dsl;
pub mod error;
pub mod focus;
pub mod keyboard;
pub mod launch;
pub mod map;
pub mod mcp;
pub mod motion;
pub mod mouse;
pub mod ocr;
pub mod protocol;
pub mod screens;
pub mod screenshot;
pub mod selftest;
pub mod sway;
pub mod windows;
