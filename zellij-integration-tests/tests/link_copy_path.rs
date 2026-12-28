#![cfg(unix)]

use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::engine::Engine as _;
use zellij_integration_tests::{keys, TestRunner, PROMPT, TERMINAL_SIZE};

const CONFIG: &str = r#"
mouse_mode true
advanced_mouse_actions true
copy_on_select false
copy_clipboard "system"
pane_frame_style "full"
load_plugins {
    "zellij:bars" {
        role "link"
    }
}
"#;

const COPIED_MESSAGE: &str = "Text copied to system clipboard";
const OSC52_START: &str = "\u{1b}]52;c;";

fn sgr_mouse(button: u8, column: usize, row: usize, suffix: char) -> Vec<u8> {
    format!("\u{1b}[<{};{};{}{}", button, column + 1, row + 1, suffix).into_bytes()
}

fn copies(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .split(OSC52_START)
        .skip(1)
        .filter_map(|rest| rest.split(['\u{1b}', '\u{7}']).next())
        .filter_map(|body| BASE64_STANDARD.decode(body).ok())
        .map(|decoded| String::from_utf8_lossy(&decoded).into_owned())
        .collect()
}

#[test]
fn alt_clicking_a_highlighted_path_copies_it_and_keeps_the_message() {
    let mut zellij = TestRunner::new(TERMINAL_SIZE).with_config(CONFIG).start();
    let terminal = zellij.expect_pty_spawn();
    terminal.output(PROMPT);
    zellij.wait_until("the app is loaded", |grid| {
        grid.tab_bar_appears() && grid.status_bar_appears() && grid.contains("$ ")
    });
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().canonicalize().unwrap().join("copied.txt");
    std::fs::write(&file, "").unwrap();
    let path = file.to_str().unwrap().to_owned();

    terminal.disable_echo();
    terminal.output(format!("\r\n{path}:42\r\n").as_bytes());
    let snapshot = zellij.wait_until("the path is drawn", |grid| grid.contains(&path));
    let (row, line) = snapshot
        .lines()
        .into_iter()
        .enumerate()
        .find(|(_, line)| line.contains(&path))
        .expect("the path is on screen");
    let column = line[..line.find(&path).unwrap()].chars().count() + 1;

    zellij.send_stdin(&sgr_mouse(35, column, row, 'M'));
    let hovered = zellij.wait_until("the hovered path is highlighted", |grid| {
        grid.char_is_italic(column, row)
    });
    assert!(
        !hovered.contains("<Click>"),
        "the link must not add a tooltip to the pane frame"
    );

    zellij.send_stdin(&sgr_mouse(8, column, row, 'M'));
    zellij.wait_until_raw_output("the path to be copied", |bytes| !copies(bytes).is_empty());
    zellij.wait_until("the bar reports the copy", |grid| {
        grid.contains(COPIED_MESSAGE)
    });
    assert_eq!(copies(&zellij.raw_bytes()), vec![path]);

    zellij.send_stdin(&sgr_mouse(8, column, row, 'm'));
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        zellij.snapshot().contains(COPIED_MESSAGE),
        "releasing the button must not clear the message"
    );

    zellij.send_stdin(&keys::key('x'));
    zellij.wait_until("the next input clears the message", |grid| {
        !grid.contains(COPIED_MESSAGE)
    });

    zellij.quit();
}
