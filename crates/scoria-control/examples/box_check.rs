//! Scratch: line boxes of a note in live and source mode.
use scoria_control::Client;
use serde_json::{json, Value};
use std::process::Command;
use std::time::Duration;
fn main() {
    let mut a = std::env::args().skip(1);
    let (bin, vault, sock) = (a.next().unwrap(), a.next().unwrap(), a.next().unwrap());
    let mut child = Command::new(&bin)
        .args([&vault, "--new-window", "--control", &sock])
        .spawn()
        .unwrap();
    let mut c = loop {
        match Client::connect(&sock, Duration::from_secs(2)) {
            Ok(c) => break c,
            Err(_) => std::thread::sleep(Duration::from_millis(500)),
        }
    };
    let call = |c: &mut Client, m: &str, p: Value| {
        c.call_timeout(m, p, Duration::from_secs(30))
            .unwrap_or_else(|e| json!({"err": e}))
    };
    let idle = |c: &mut Client| {
        call(c, "wait_idle", json!({"frames": 4, "timeout_ms": 5000}));
    };
    call(
        &mut c,
        "wait_idle",
        json!({"frames": 3, "timeout_ms": 20000}),
    );
    for mode in ["live", "source"] {
        call(&mut c, "open", json!({"name": "Box", "mode": mode}));
        idle(&mut c);
        call(&mut c, "set_selection", json!({"start": 0}));
        idle(&mut c);
        let st = call(&mut c, "state", json!({"rows": 100}));
        let heights: Vec<String> = st["editor"]["line_boxes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| format!("{:.2}", b["height"].as_f64().unwrap()))
            .collect();
        println!("{mode}: {}", heights.join(" "));
    }
    for mode in ["live", "source"] {
        call(&mut c, "open", json!({"name": "Marker", "mode": mode}));
        idle(&mut c);
        call(&mut c, "set_selection", json!({"start": 0}));
        idle(&mut c);
        let tops = |c: &mut Client| -> Vec<String> {
            c.call("state", json!({})).unwrap()["editor"]["line_boxes"]
                .as_array()
                .unwrap()
                .iter()
                .take(3)
                .map(|b| {
                    format!(
                        "{:.2}/{:.2}",
                        b["top"].as_f64().unwrap(),
                        b["height"].as_f64().unwrap()
                    )
                })
                .collect()
        };
        let before = tops(&mut c);
        call(&mut c, "type", json!({"text": "#"}));
        idle(&mut c);
        println!(
            "{mode} marker: before {before:?} after # {:?}",
            tops(&mut c)
        );
    }
    let _ = call(&mut c, "quit", json!({}));
    let _ = child.wait();
}
