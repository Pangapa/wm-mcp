//! Entry point `wm_mcp`: --mcp (server), --selftest, --windows, --screens, --dsl, --version.

use wm_mcp::{actions, dsl, mcp, screens, selftest, windows};

const HELP: &str = "\
wm_mcp — a desktop for the agent (sway + MCP)

  wm_mcp --mcp              MCP server (stdio, JSON-RPC 2.0)
  wm_mcp --selftest         logic checks without a compositor
  wm_mcp --windows          window list from live sway (JSON)
  wm_mcp --screens          screen list from live sway (JSON)
  wm_mcp --dsl '<line>'     run one DSL line (docs/PROTOCOL.md)
  wm_mcp --version          version
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("--mcp") => {
            std::process::exit(mcp::serve());
        }
        Some("--selftest") => {
            std::process::exit(selftest::run());
        }
        Some("--windows") => {
            let result = windows::windows();
            let reply = wm_mcp::protocol::ToolResult::from_result(
                result.map(|list| serde_json::json!({ "windows": list })),
            );
            println!("{}", serde_json::to_string_pretty(&reply).unwrap_or_default());
            std::process::exit(if reply.ok { 0 } else { 1 });
        }
        Some("--screens") => {
            let result = screens::screens();
            let reply = wm_mcp::protocol::ToolResult::from_result(
                result.map(|list| serde_json::json!({ "screens": list })),
            );
            println!("{}", serde_json::to_string_pretty(&reply).unwrap_or_default());
            std::process::exit(if reply.ok { 0 } else { 1 });
        }
        Some("--dsl") => {
            let line = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let result = match dsl::parse(line) {
                Ok(action) => actions::execute(action),
                Err(e) => wm_mcp::protocol::ToolResult::error(e),
            };
            println!("{}", serde_json::to_string_pretty(&result).unwrap_or_default());
            std::process::exit(if result.ok { 0 } else { 1 });
        }
        Some("--version") | Some("-V") => {
            println!("wm_mcp {}", env!("CARGO_PKG_VERSION"));
        }
        _ => {
            print!("{HELP}");
        }
    }
}
