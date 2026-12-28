#![cfg(unix)]

use insta::assert_snapshot;
use zellij_integration_tests::{
    claim_first_terminal_and_wait_for_prompt, keys, normalized, start_zellij,
};

#[test]
fn search_input_jumps_to_a_match() {
    let mut zellij = start_zellij();
    let terminal = claim_first_terminal_and_wait_for_prompt(&zellij);
    for line in 1..=40 {
        let content = if line == 5 {
            "line05 NEEDLE\r\n".to_string()
        } else {
            format!("line{:02}\r\n", line)
        };
        terminal.output(content.as_bytes());
    }
    zellij.wait_until("upper match initially off screen", |grid_snapshot| {
        grid_snapshot.contains("line40") && !grid_snapshot.contains("line05")
    });

    zellij.send_stdin(&keys::prefixed_ctrl('s'));
    zellij.send_stdin(&keys::key('/'));
    zellij.wait_until("search input mode active", |grid_snapshot| {
        grid_snapshot.contains("ENTERING SEARCH TERM")
    });
    zellij.send_stdin(b"NEEDLE");

    let grid_snapshot = zellij.wait_until("scrolled to the typed match", |grid_snapshot| {
        grid_snapshot.contains("line05")
            && grid_snapshot.contains("ENTERING SEARCH TERM")
            && grid_snapshot.contains("SCROLL 15/19")
    });
    assert_snapshot!(normalized(&grid_snapshot));
    zellij.quit();
}
