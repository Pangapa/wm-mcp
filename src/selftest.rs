//! `--selftest`: checks the logic without a compositor (cargo test does the same,
//! but selftest runs from the binary and tells at a glance whether everything stands).

use serde_json::json;

fn check(name: &str, condition: bool, failures: &mut Vec<String>) {
    if condition {
        println!("OK   {name}");
    } else {
        println!("FAIL {name}");
        failures.push(name.to_string());
    }
}

/// A sample sway tree in the shape measured live (sway 1.12, 26.12.2026):
/// `output` by `name`, workspace by `output`, a tiled window `con` and a floating
/// `floating_con`, `rect` already global (output HEADLESS-1 from x=1920).
pub fn sample_tree() -> serde_json::Value {
    json!({
        "id": 1, "type": "root", "rect": {"x":0,"y":0,"width":4480,"height":1440},
        "nodes": [{
            "id": 2, "type": "output", "name": "eDP-1",
            "rect": {"x":0,"y":0,"width":1920,"height":1080},
            "nodes": [{
                "id": 3, "type": "workspace", "name": "1", "output": "eDP-1",
                "rect": {"x":0,"y":0,"width":1920,"height":1080},
                "nodes": [{
                    "id": 12, "type": "con", "name": "Mozilla Firefox",
                    "app_id": "firefox", "focused": true,
                    "pid": 4711, "floating": "auto_off",
                    "rect": {"x":100,"y":50,"width":1280,"height":720},
                    "nodes": [], "floating_nodes": []
                }],
                "floating_nodes": [{
                    "id": 13, "type": "floating_con", "name": "Terminal",
                    "app_id": "foot", "focused": false,
                    "pid": 4800, "floating": "user_on",
                    "rect": {"x":200,"y":150,"width":400,"height":300},
                    "nodes": [], "floating_nodes": []
                }]
            }]
        }, {
            "id": 20, "type": "output", "name": "HEADLESS-1",
            "rect": {"x":1920,"y":0,"width":2560,"height":1440},
            "nodes": [{
                "id": 21, "type": "workspace", "name": "2", "output": "HEADLESS-1",
                "rect": {"x":1920,"y":0,"width":2560,"height":1440},
                "nodes": [{
                    "id": 22, "type": "con", "name": "xmessage",
                    "app_id": null, "focused": false, "pid": 0,
                    "floating": "auto_off",
                    "window_properties": {"class": "Xmessage"},
                    "rect": {"x":1930,"y":20,"width":600,"height":400},
                    "nodes": [], "floating_nodes": []
                }],
                "floating_nodes": []
            }]
        }]
    })
}

/// Run all checks; returns the exit code (0 = everything OK).
pub fn run() -> i32 {
    let mut failures: Vec<String> = Vec::new();

    // motion: Bezier
    let p0 = (0.0, 0.0);
    let p1 = (10.0, 50.0);
    let p2 = (90.0, 50.0);
    let p3 = (100.0, 0.0);
    check("bezier(0) == p0", crate::motion::bezier(p0, p1, p2, p3, 0.0) == p0, &mut failures);
    check("bezier(1) == p3", crate::motion::bezier(p0, p1, p2, p3, 1.0) == p3, &mut failures);
    let middle = crate::motion::bezier(p0, p1, p2, p3, 0.5);
    check("bezier(0.5) is on the arc (y>0)", middle.1 > 0.0, &mut failures);

    // motion: steps
    let steps = crate::motion::steps((10, 10), (500, 300), 45, 12345).unwrap_or_default();
    check("steps: 45 steps", steps.len() == 45, &mut failures);
    check(
        "steps: last == goal",
        steps.last().map(|k| (k.x, k.y)) == Some((500, 300)),
        &mut failures,
    );
    check(
        "steps: last has no pause",
        steps.last().map(|k| k.pause_ms) == Some(0),
        &mut failures,
    );
    let time = crate::motion::default_time((0, 0), (500, 300));
    check("default_time within 300-900 ms", (300..=900).contains(&time), &mut failures);

    // sway: the i3-ipc frame
    let frame = crate::sway::encode(crate::sway::TYPE_GET_TREE, "");
    check("i3-ipc: header 14 B", frame.len() == 14, &mut failures);
    let (kind, payload) = crate::sway::decode(&frame).unwrap_or((999, String::new()));
    check("i3-ipc: type GET_TREE", kind == crate::sway::TYPE_GET_TREE, &mut failures);
    check("i3-ipc: empty payload", payload.is_empty(), &mut failures);
    let frame2 = crate::sway::encode(crate::sway::TYPE_RUN_COMMAND, "[con_id=12] focus");
    let (_, p2) = crate::sway::decode(&frame2).unwrap_or((0, String::new()));
    check("i3-ipc: payload comes back", p2 == "[con_id=12] focus", &mut failures);

    // windows: tree parsing (sway 1.12 shape: con + floating_con, screen from the parent)
    let tree = sample_tree();
    let windows = crate::windows::windows_from_tree(&tree);
    check("windows: three windows from the tree", windows.len() == 3, &mut failures);
    let ff = windows.iter().find(|w| w.app_id == "firefox");
    check(
        "windows: firefox global (100,50) 1280x720",
        ff.map(|w| (w.x, w.y, w.width, w.height)) == Some((100, 50, 1280, 720)),
        &mut failures,
    );
    check(
        "windows: firefox has focus",
        ff.map(|w| w.focused) == Some(true),
        &mut failures,
    );
    check(
        "windows: firefox on screen eDP-1 (from the workspace)",
        ff.map(|w| w.screen.as_str()) == Some("eDP-1"),
        &mut failures,
    );
    let term = windows.iter().find(|w| w.app_id == "foot");
    check(
        "windows: foot floating (floating_con)",
        term.map(|w| w.floating) == Some(true),
        &mut failures,
    );
    check(
        "windows: foot on screen eDP-1",
        term.map(|w| w.screen.as_str()) == Some("eDP-1"),
        &mut failures,
    );
    let xm = windows.iter().find(|w| w.app_id == "Xmessage");
    check(
        "windows: xmessage (X11) on the second screen, x global without summing",
        xm.map(|w| (w.screen.as_str(), w.x, w.y)) == Some(("HEADLESS-1", 1930, 20)),
        &mut failures,
    );
    check(
        "windows: window by pid 4711",
        crate::windows::window_for_pid(&tree, 4711).map(|w| w.id) == Some(12),
        &mut failures,
    );
    check(
        "windows: pid 0 (Xwayland) matches no window",
        crate::windows::window_for_pid(&tree, 0).is_none(),
        &mut failures,
    );
    check(
        "windows: the focused one in the tree is firefox",
        crate::windows::focused_in_tree(&tree).map(|w| w.id) == Some(12),
        &mut failures,
    );

    // screens
    let outputs = json!([
        { "name": "eDP-1", "active": true, "rect": {"x":0,"y":0,"width":1920,"height":1080} },
        { "name": "HDMI-A-1", "active": true, "rect": {"x":1920,"y":0,"width":2560,"height":1440} }
    ]);
    let screens = crate::screens::screens_from_json(&outputs);
    check("screens: two", screens.len() == 2, &mut failures);
    check(
        "screens: HDMI-A-1 from x=1920",
        screens.get(1).map(|e| (e.id.as_str(), e.x, e.width)) == Some(("HDMI-A-1", 1920, 2560)),
        &mut failures,
    );

    // dsl
    use crate::protocol::Action;
    check(
        "dsl: windows",
        crate::dsl::parse("windows") == Ok(Action::Windows { screen: None }),
        &mut failures,
    );
    check(
        "dsl: click 12 340 210",
        crate::dsl::parse("click 12 340 210")
            == Ok(Action::Click { id: Some(12), x: 340, y: 210, button: 1, clicks: 1 }),
        &mut failures,
    );
    check(
        "dsl: click - 10 20 3 2",
        crate::dsl::parse("click - 10 20 3 2")
            == Ok(Action::Click { id: None, x: 10, y: 20, button: 3, clicks: 2 }),
        &mut failures,
    );
    check(
        "dsl: text in quotes",
        crate::dsl::parse("type \"hello world\"")
            == Ok(Action::Type { text: "hello world".to_string() }),
        &mut failures,
    );
    check(
        "dsl: launch with arguments",
        crate::dsl::parse("launch firefox -private-window")
            == Ok(Action::Launch {
                program: "firefox".to_string(),
                args: vec!["-private-window".to_string()],
                screen: None,
            }),
        &mut failures,
    );
    check(
        "dsl: bad command = error",
        crate::dsl::parse("jump 1 2 3").is_err(),
        &mut failures,
    );
    check(
        "dsl: launch with a screen",
        crate::dsl::parse("launch screen=HEADLESS-1 xmessage hey")
            == Ok(Action::Launch {
                program: "xmessage".to_string(),
                args: vec!["hey".to_string()],
                screen: Some("HEADLESS-1".to_string()),
            }),
        &mut failures,
    );
    check(
        "dsl: place screen, floating, position, size",
        crate::dsl::parse("place 12 screen=HEADLESS-1 floating=on x=100 y=120 width=400 height=300")
            == Ok(Action::Place {
                id: Some(12),
                screen: Some("HEADLESS-1".to_string()),
                floating: Some(true),
                x: Some(100),
                y: Some(120),
                width: Some(400),
                height: Some(300),
            }),
        &mut failures,
    );
    check(
        "dsl: ocr with psm (file - = no file)",
        crate::dsl::parse("ocr - - 6")
            == Ok(Action::Ocr { id: None, path: None, psm: Some(6), region: None, scale: None }),
        &mut failures,
    );
    check(
        "dsl: ocr psm 14 = error",
        crate::dsl::parse("ocr 12 /tmp/a.png 14").is_err(),
        &mut failures,
    );

    // keyboard: combination
    let k = crate::keyboard::parse_key("ctrl+shift+l").unwrap_or(crate::keyboard::Key {
        modifiers: vec![],
        name: String::new(),
    });
    check(
        "key: ctrl+shift+l",
        k.modifiers == vec!["ctrl", "shift"] && k.name == "l",
        &mut failures,
    );

    // mouse: deltas from steps
    let deltas = crate::mouse::Pointer::deltas((10, 10), &steps);
    let sum: (i32, i32) = deltas.iter().fold((0, 0), |a, d| (a.0 + d.0, a.1 + d.1));
    check("mouse: delta sum = goal - start", sum == (490, 290), &mut failures);

    // mouse: steps clamped to the output area (the arc must not leave the screen)
    let mut outside = vec![
        crate::motion::Step { x: -50, y: 10, pause_ms: 0 },
        crate::motion::Step { x: 5000, y: 2000, pause_ms: 0 },
    ];
    crate::mouse::clamp_steps(&mut outside, 0, 0, 3286, 1080);
    check(
        "mouse: clamp_steps back on screen",
        outside[0].x == 0 && outside[1].x == 3285 && outside[1].y == 1079,
        &mut failures,
    );

    // mouse: sway commands (no compositor — strings only)
    check(
        "mouse: sway cursor move 12 -3",
        crate::mouse::move_command("seat0", 12, -3) == "seat seat0 cursor move 12 -3",
        &mut failures,
    );
    check(
        "mouse: sway cursor press button1",
        crate::mouse::button_command("seat0", 1, true) == "seat seat0 cursor press button1",
        &mut failures,
    );
    check(
        "scroll: down 5 → wlrctl pointer scroll 75 0",
        crate::mouse::scroll_args("down", 5)
            == Ok(vec![
                "pointer".to_string(),
                "scroll".to_string(),
                "75".to_string(),
                "0".to_string(),
            ]),
        &mut failures,
    );
    check(
        "scroll: left 3 → wlrctl pointer scroll 0 -45",
        crate::mouse::scroll_args("left", 3)
            == Ok(vec![
                "pointer".to_string(),
                "scroll".to_string(),
                "0".to_string(),
                "-45".to_string(),
            ]),
        &mut failures,
    );
    check(
        "scroll: bad direction = error",
        crate::mouse::scroll_direction("sideways").is_err(),
        &mut failures,
    );
    check("mouse: 600 ms → 40 steps", crate::mouse::step_count(600) == 40, &mut failures);

    // keyboard: wtype arguments
    let kw = crate::keyboard::parse_key("ctrl+l").unwrap_or(crate::keyboard::Key {
        modifiers: vec![],
        name: String::new(),
    });
    check(
        "key: wtype -M ctrl -P l -p l -m ctrl",
        crate::keyboard::key_args(&kw) == vec!["-M", "ctrl", "-P", "l", "-p", "l", "-m", "ctrl"],
        &mut failures,
    );
    check(
        "key: wtype text with --",
        crate::keyboard::text_args("-abc") == vec!["-d", "12", "--", "-abc"],
        &mut failures,
    );

    // ocr: TSV
    let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
5\t1\t1\t1\t1\t1\t10\t20\t40\t16\t92.0\tHello\n\
5\t1\t1\t1\t1\t2\t55\t20\t30\t16\t88.0\tworld\n\
5\t1\t1\t1\t2\t1\t10\t50\t60\t16\t95.0\tSecond\n";
    let lines = crate::ocr::parse_tsv(tsv);
    check("ocr: two lines", lines.len() == 2, &mut failures);
    check(
        "ocr: first line 'Hello world' at (10,20)",
        lines.get(0).map(|l| (l.text.as_str(), l.x, l.y)) == Some(("Hello world", 10, 20)),
        &mut failures,
    );
    check(
        "ocr: psm 14 = syntax error",
        crate::ocr::check_psm(14).is_err(),
        &mut failures,
    );
    check(
        "ocr: arguments with psm 6",
        crate::ocr::tesseract_args(std::path::Path::new("/tmp/a.png"), "pol+eng", Some(6))
            == vec!["/tmp/a.png", "stdout", "-l", "pol+eng", "--psm", "6", "tsv"],
        &mut failures,
    );
    check(
        "ocr: no psm — tesseract default",
        crate::ocr::tesseract_args(std::path::Path::new("/tmp/a.png"), "pol+eng", None)
            == vec!["/tmp/a.png", "stdout", "-l", "pol+eng", "tsv"],
        &mut failures,
    );

    println!();
    if failures.is_empty() {
        println!("selftest: all OK");
        0
    } else {
        println!("selftest: {} failures: {}", failures.len(), failures.join(", "));
        1
    }
}
