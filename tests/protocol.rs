//! Integration tests of the logic (no compositor): DSL, the i3-ipc frame, the sway
//! tree, OCR, movement, keys, MCP.

use serde_json::json;
use wm_mcp::protocol::Action;
use wm_mcp::{dsl, keyboard, mcp, motion, mouse, ocr, screens, sway, windows};

#[test]
fn dsl_simple_actions() {
    assert_eq!(dsl::parse("screens"), Ok(Action::Screens));
    assert_eq!(dsl::parse("windows"), Ok(Action::Windows { screen: None }));
    assert_eq!(
        dsl::parse("windows HDMI-A-1"),
        Ok(Action::Windows { screen: Some("HDMI-A-1".to_string()) })
    );
    assert_eq!(dsl::parse("focus 12"), Ok(Action::Focus { id: Some(12) }));
    assert_eq!(
        dsl::parse("screenshot 12"),
        Ok(Action::Screenshot { id: Some(12), path: None })
    );
    assert_eq!(
        dsl::parse("screenshot - /tmp/a.png"),
        Ok(Action::Screenshot { id: None, path: Some("/tmp/a.png".to_string()) })
    );
}

#[test]
fn dsl_click_move_scroll() {
    assert_eq!(
        dsl::parse("click 12 340 210"),
        Ok(Action::Click { id: Some(12), x: 340, y: 210, button: 1, clicks: 1 })
    );
    assert_eq!(
        dsl::parse("click - 10 20 3 2"),
        Ok(Action::Click { id: None, x: 10, y: 20, button: 3, clicks: 2 })
    );
    assert_eq!(
        dsl::parse("move 12 100 200 700"),
        Ok(Action::Move { id: Some(12), x: 100, y: 200, time_ms: Some(700) })
    );
    assert_eq!(
        dsl::parse("scroll 12 10 20 down 5"),
        Ok(Action::Scroll {
            id: Some(12),
            x: 10,
            y: 20,
            direction: "down".to_string(),
            count: 5
        })
    );
}

#[test]
fn dsl_text_key_launch() {
    assert_eq!(
        dsl::parse("type \"hello world\""),
        Ok(Action::Type { text: "hello world".to_string() })
    );
    assert_eq!(
        dsl::parse("type without quotes"),
        Ok(Action::Type { text: "without quotes".to_string() })
    );
    assert_eq!(
        dsl::parse("key ctrl+l"),
        Ok(Action::Key { key: "ctrl+l".to_string() })
    );
    assert_eq!(
        dsl::parse("launch firefox -private-window https://example.com"),
        Ok(Action::Launch {
            program: "firefox".to_string(),
            args: vec![
                "-private-window".to_string(),
                "https://example.com".to_string()
            ],
            screen: None,
        })
    );
    assert_eq!(
        dsl::parse("launch screen=HEADLESS-1 xmessage hey"),
        Ok(Action::Launch {
            program: "xmessage".to_string(),
            args: vec!["hey".to_string()],
            screen: Some("HEADLESS-1".to_string()),
        })
    );
    assert!(dsl::parse("launch screen=").is_err());
    assert_eq!(
        dsl::parse("place 12 screen=HEADLESS-1 floating=on x=100 y=120 width=400 height=300"),
        Ok(Action::Place {
            id: Some(12),
            screen: Some("HEADLESS-1".to_string()),
            floating: Some(true),
            x: Some(100),
            y: Some(120),
            width: Some(400),
            height: Some(300),
        })
    );
    assert_eq!(
        dsl::parse("place - floating=off"),
        Ok(Action::Place {
            id: None,
            screen: None,
            floating: Some(false),
            x: None,
            y: None,
            width: None,
            height: None,
        })
    );
    assert!(dsl::parse("place 12").is_err());
    assert!(dsl::parse("place 12 floating=maybe").is_err());
    assert!(dsl::parse("place 12 color=red").is_err());
    assert_eq!(
        dsl::parse("ocr 12"),
        Ok(Action::Ocr { id: Some(12), path: None, psm: None, region: None, scale: None })
    );
    assert_eq!(
        dsl::parse("ocr - /tmp/a.png 6"),
        Ok(Action::Ocr {
            id: None,
            path: Some("/tmp/a.png".to_string()),
            psm: Some(6),
            region: None,
            scale: None,
        })
    );
    assert_eq!(
        dsl::parse("ocr - - 11"),
        Ok(Action::Ocr { id: None, path: None, psm: Some(11), region: None, scale: None })
    );
    assert!(dsl::parse("ocr 12 /tmp/a.png 14").is_err());
}

#[test]
fn dsl_errors() {
    assert!(dsl::parse("").is_err());
    assert!(dsl::parse("# a comment").is_err());
    assert!(dsl::parse("jump 1 2").is_err());
    assert!(dsl::parse("click 12 340").is_err());
    assert!(dsl::parse("click 12 abc 210").is_err());
    assert!(dsl::parse("click 12 340 210 9").is_err());
    assert!(dsl::parse("type \"unclosed").is_err());
    assert!(dsl::parse("scroll 12 10 20 up 0").is_err());
}

#[test]
fn i3_ipc_frame_roundtrip() {
    let r = sway::encode(sway::TYPE_RUN_COMMAND, "[con_id=12] focus");
    assert_eq!(&r[0..6], b"i3-ipc");
    assert_eq!(u32::from_le_bytes([r[6], r[7], r[8], r[9]]) as usize, 17);
    let (kind, payload) = sway::decode(&r).expect("the frame decodes");
    assert_eq!(kind, sway::TYPE_RUN_COMMAND);
    assert_eq!(payload, "[con_id=12] focus");
    assert!(sway::decode(&r[0..10]).is_err());
    assert!(sway::decode(b"xxxxxxxxxxxxxx").is_err());
}

#[test]
fn sway_tree_gives_windows() {
    let tree = wm_mcp::selftest::sample_tree();
    let windows = windows::windows_from_tree(&tree);
    assert_eq!(windows.len(), 3);
    let ff = &windows[0];
    assert_eq!(ff.id, 12);
    assert_eq!(ff.app_id, "firefox");
    assert_eq!((ff.x, ff.y, ff.width, ff.height), (100, 50, 1280, 720));
    assert!(ff.focused);
    assert!(!ff.floating);
    assert_eq!(ff.screen, "eDP-1");
    let term = &windows[1];
    assert_eq!(term.app_id, "foot");
    assert!(term.floating);
    assert_eq!(term.screen, "eDP-1");
    // an X11 window on the second output: screen from the workspace, rect global without summing
    let xm = &windows[2];
    assert_eq!(xm.app_id, "Xmessage");
    assert_eq!(xm.screen, "HEADLESS-1");
    assert_eq!((xm.x, xm.y), (1930, 20));
    assert_eq!(windows::window_for_pid(&tree, 4800).map(|w| w.id), Some(13));
    assert!(windows::window_for_pid(&tree, 9999).is_none());
    assert!(windows::window_for_pid(&tree, 0).is_none());
}

#[test]
fn sway_outputs_give_screens() {
    let json = json!([
        { "name": "eDP-1", "active": true, "rect": {"x":0,"y":0,"width":1920,"height":1080} },
        { "name": "HDMI-A-1", "active": false, "rect": {"x":1920,"y":0,"width":2560,"height":1440} }
    ]);
    let e = screens::screens_from_json(&json);
    assert_eq!(e.len(), 2);
    assert_eq!((e[1].id.as_str(), e[1].x, e[1].width, e[1].active), ("HDMI-A-1", 1920, 2560, false));
}

#[test]
fn movement_like_a_human() {
    let k = motion::steps((0, 0), (800, 600), 50, 7).expect("steps");
    assert_eq!(k.len(), 50);
    assert_eq!((k.last().unwrap().x, k.last().unwrap().y), (800, 600));
    assert_eq!(k.last().unwrap().pause_ms, 0);
    // the movement is not a straight line — it is an arc (some step lies off y = 0.75x)
    let off_line = k.iter().any(|p| {
        let line = 0.75 * p.x as f64;
        (p.y as f64 - line).abs() > 5.0
    });
    assert!(off_line, "the movement should be an arc, not a straight line");
    // determinism with the same seed
    let k2 = motion::steps((0, 0), (800, 600), 50, 7).expect("steps");
    assert_eq!(k, k2);
    assert!(motion::steps((0, 0), (1, 1), 0, 7).is_err());
    let time = motion::default_time((0, 0), (800, 600));
    assert!((300..=900).contains(&time));
}

#[test]
fn movement_clamped_to_screen_reaches_target() {
    // movement across two outputs (0,0) → (3000,1000): the Bezier arc leaves the screen,
    // sway clamps the cursor to the layout and loses deltas (the click missed) — after
    // clamping the steps no step lies outside the area, and the delta sum = the goal
    let mut steps = motion::steps((0, 0), (3000, 1000), 60, 42).expect("steps");
    mouse::clamp_steps(&mut steps, 0, 0, 3286, 1080);
    for k in &steps {
        assert!(
            (0..3286).contains(&k.x) && (0..1080).contains(&k.y),
            "step outside the area: {k:?}"
        );
    }
    let deltas = mouse::Pointer::deltas((0, 0), &steps);
    let sum = deltas.iter().fold((0, 0), |a, d| (a.0 + d.0, a.1 + d.1));
    assert_eq!(sum, (3000, 1000));
    assert_eq!((steps.last().unwrap().x, steps.last().unwrap().y), (3000, 1000));
}

#[test]
fn output_area_is_the_bounding_box() {
    let screens = vec![
        wm_mcp::protocol::Screen {
            id: "eDP-1".to_string(),
            x: 0,
            y: 0,
            width: 1366,
            height: 768,
            active: true,
        },
        wm_mcp::protocol::Screen {
            id: "HEADLESS-1".to_string(),
            x: 1366,
            y: 0,
            width: 1920,
            height: 1080,
            active: true,
        },
    ];
    let o = screens::area_of_screens(&screens).expect("area");
    assert_eq!((o.x, o.y, o.width, o.height), (0, 0, 3286, 1080));
    assert!(screens::area_of_screens(&[]).is_none());
}

#[test]
fn pointer_deltas_sum_to_target() {
    let steps = motion::steps((100, 100), (500, 400), 40, 99).expect("steps");
    let deltas = mouse::Pointer::deltas((100, 100), &steps);
    let sum = deltas.iter().fold((0, 0), |a, d| (a.0 + d.0, a.1 + d.1));
    assert_eq!(sum, (400, 300));
}

#[test]
fn key_combinations() {
    let k = keyboard::parse_key("ctrl+shift+l").expect("combination");
    assert_eq!(k.modifiers, vec!["ctrl", "shift"]);
    assert_eq!(k.name, "l");
    let k = keyboard::parse_key("Return").expect("key");
    assert!(k.modifiers.is_empty());
    assert_eq!(k.name, "Return");
    assert!(keyboard::parse_key("").is_err());
    assert!(keyboard::parse_key("ctrl+").is_ok());
}

#[test]
fn key_ctrl_plus_empty_is_allowed() {
    // "ctrl+" → tokens after split: ["ctrl"] → it is last → name "ctrl" — allowed
    // but "ctrl+alt+" → ["ctrl","alt"] → the last alt is treated as the name
    let k = keyboard::parse_key("ctrl+alt+").expect("two tokens");
    assert_eq!(k.modifiers, vec!["ctrl"]);
    assert_eq!(k.name, "alt");
}

#[test]
fn ocr_tsv_groups_lines() {
    let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
5\t1\t1\t1\t1\t1\t10\t20\t40\t16\t90.0\tHello\n\
5\t1\t1\t1\t1\t2\t55\t20\t30\t16\t80.0\tworld\n\
5\t1\t1\t1\t2\t1\t10\t50\t60\t16\t95.0\tSecond\n";
    let lines = ocr::parse_tsv(tsv);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].text, "Hello world");
    assert_eq!((lines[0].x, lines[0].y, lines[0].width, lines[0].height), (10, 20, 75, 16));
    assert!((lines[0].conf - 85.0).abs() < 0.01);
    assert_eq!((lines[1].x, lines[1].y), (10, 50));
}

#[test]
fn mcp_tools_list_and_mapping() {
    let tools = mcp::tools_list();
    assert_eq!(tools.len(), 13);
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|n| n.get("name").and_then(|v| v.as_str()))
        .collect();
    for expected in [
        "wm_screens", "wm_windows", "wm_focus", "wm_launch", "wm_place", "wm_move", "wm_click",
        "wm_scroll", "wm_type", "wm_key", "wm_screenshot", "wm_ocr", "wm_map",
    ] {
        assert!(names.contains(&expected), "missing tool {expected}");
    }
    assert_eq!(
        mcp::to_action("wm_focus", &json!({"id": 12})),
        Ok(Action::Focus { id: Some(12) })
    );
    assert_eq!(
        mcp::to_action("wm_windows", &json!({})),
        Ok(Action::Windows { screen: None })
    );
    assert_eq!(
        mcp::to_action(
            "wm_place",
            &json!({"id": 12, "screen": "HEADLESS-1", "floating": true,
                    "x": 100, "y": 120, "width": 400, "height": 300})
        ),
        Ok(Action::Place {
            id: Some(12),
            screen: Some("HEADLESS-1".to_string()),
            floating: Some(true),
            x: Some(100),
            y: Some(120),
            width: Some(400),
            height: Some(300),
        })
    );
    // wrong field types are a syntax error, not a silent 0
    assert!(mcp::to_action("wm_place", &json!({"x": "hundred"})).is_err());
    assert!(mcp::to_action("wm_place", &json!({"floating": "yes"})).is_err());
    assert_eq!(
        mcp::to_action("wm_ocr", &json!({"id": 12, "psm": 6})),
        Ok(Action::Ocr { id: Some(12), path: None, psm: Some(6), region: None, scale: None })
    );
    assert!(mcp::to_action("wm_ocr", &json!({"psm": 300})).is_err());
    assert!(mcp::to_action("wm_focus", &json!({})).is_ok()); // id optional → the active window
    assert!(mcp::to_action("wm_nope", &json!({})).is_err());
    assert!(mcp::to_action("wm_launch", &json!({})).is_err()); // no program
}

#[test]
fn mouse_sway_commands() {
    assert_eq!(mouse::move_command("seat0", 12, -3), "seat seat0 cursor move 12 -3");
    assert_eq!(mouse::set_command("seat0", 0, 0), "seat seat0 cursor set 0 0");
    assert_eq!(mouse::set_command("seat0", 713, 753), "seat seat0 cursor set 713 753");
    assert_eq!(
        mouse::button_command("seat0", 1, true),
        "seat seat0 cursor press button1"
    );
    assert_eq!(
        mouse::button_command("seat0", 3, false),
        "seat seat0 cursor release button3"
    );
    assert_eq!(mouse::scroll_direction("up"), Ok((-1, 0)));
    assert_eq!(mouse::scroll_direction("down"), Ok((1, 0)));
    assert_eq!(mouse::scroll_direction("left"), Ok((0, -1)));
    assert_eq!(mouse::scroll_direction("right"), Ok((0, 1)));
    assert!(mouse::scroll_direction("sideways").is_err());
    // scroll goes through wlrctl pointer scroll <dy> <dx>; count = clicks × 15
    assert_eq!(
        mouse::scroll_args("down", 5).unwrap(),
        vec!["pointer", "scroll", "75", "0"]
    );
    assert_eq!(
        mouse::scroll_args("up", 2).unwrap(),
        vec!["pointer", "scroll", "-30", "0"]
    );
    assert_eq!(
        mouse::scroll_args("left", 3).unwrap(),
        vec!["pointer", "scroll", "0", "-45"]
    );
    assert!(mouse::scroll_args("sideways", 3).is_err());
    // steps per time: 600 ms → 40 steps, a short time never drops below 4
    assert_eq!(mouse::step_count(600), 40);
    assert_eq!(mouse::step_count(10), 4);
    assert_eq!(mouse::step_count(100_000), 90);
}

#[test]
fn mouse_click_and_scroll_validation() {
    // argument validation happens before touching sway — a syntax error, not a sway error
    let e = mouse::click(4, 1).expect_err("button 4");
    assert_eq!(e.code, "bad_syntax");
    assert!(mouse::click(1, 4).is_err());
    assert!(mouse::scroll("down", 0).is_err());
    assert!(mouse::scroll("down", 51).is_err());
    let e = mouse::scroll("sideways", 3).expect_err("bad direction");
    assert_eq!(e.code, "bad_syntax");
}

#[test]
fn mouse_pointer_position() {
    mouse::set_position(640, 480);
    assert_eq!(mouse::position(), (640, 480));
    // a move to nowhere (start == goal) does not touch sway — returns OK without a compositor
    assert!(mouse::move_to(640, 480, 300).is_ok());
    mouse::set_position(0, 0);
}

#[test]
fn keyboard_wtype_arguments() {
    let k = keyboard::parse_key("ctrl+l").expect("combination");
    assert_eq!(
        keyboard::key_args(&k),
        vec!["-M", "ctrl", "-P", "l", "-p", "l", "-m", "ctrl"]
    );
    let k = keyboard::parse_key("super+Return").expect("combination");
    assert_eq!(
        keyboard::key_args(&k),
        vec!["-M", "logo", "-P", "Return", "-p", "Return", "-m", "logo"]
    );
    // two modifiers released in reverse order
    let k = keyboard::parse_key("ctrl+shift+t").expect("combination");
    assert_eq!(
        keyboard::key_args(&k),
        vec!["-M", "ctrl", "-M", "shift", "-P", "t", "-p", "t", "-m", "shift", "-m", "ctrl"]
    );
    let k = keyboard::parse_key("Escape").expect("key");
    assert_eq!(
        keyboard::key_args(&k),
        vec!["-P", "Escape", "-p", "Escape"]
    );
    assert_eq!(
        keyboard::text_args("Grüße -1"),
        vec!["-d", "12", "--", "Grüße -1"]
    );
    assert_eq!(keyboard::wtype_name("super"), "logo");
    assert_eq!(keyboard::wtype_name("alt"), "alt");
    // empty text is a syntax error, before wtype starts
    assert!(keyboard::text("").is_err());
}

#[test]
fn launch_returns_without_waiting_for_the_child() {
    // a process that lives longer than a moment: launch must not wait for it to
    // finish (the child streams go down — they do not hold the MCP server stdout)
    let start = std::time::Instant::now();
    let u = wm_mcp::launch::launch(
        "sh",
        &["-c".to_string(), "echo DIRT; sleep 5".to_string()],
    )
    .expect("sh starts");
    assert!(u.pid > 0);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(4),
        "launch waited for the child {:?}",
        start.elapsed()
    );
}
