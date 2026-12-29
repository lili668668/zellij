#![cfg(unix)]

use zellij_integration_tests::{
    claim_first_terminal_and_wait_for_prompt, keys, start_zellij, TestSession,
};

const ALT_B: &[u8] = b"\x1bb";
const ALT_F: &[u8] = b"\x1bf";
const ALT_ARROW_LEFT: &[u8] = b"\x1b[1;3D";
const ALT_ARROW_RIGHT: &[u8] = b"\x1b[1;3C";
const WORD_KEYS: [&[u8]; 4] = [ALT_B, ALT_F, ALT_ARROW_LEFT, ALT_ARROW_RIGHT];

fn type_around_word_keys(zellij: &TestSession) {
    zellij.send_stdin(b"abc");
    for word_key in WORD_KEYS {
        zellij.send_stdin(word_key);
    }
    zellij.send_stdin(&keys::key('d'));
}

#[test]
fn word_keys_reach_the_pane_unchanged_and_leave_floating_panes_alone() {
    let mut zellij = start_zellij();
    let terminal = claim_first_terminal_and_wait_for_prompt(&zellij);

    for word_key in WORD_KEYS {
        zellij.send_stdin(word_key);
    }
    zellij.send_stdin(&keys::key('x'));

    let expected = [WORD_KEYS.concat(), b"x".to_vec()].concat();
    terminal.wait_for_stdin("every word key reached the first pane", |stdin_bytes| {
        stdin_bytes
            .windows(expected.len())
            .any(|window| window == expected.as_slice())
    });
    zellij.quit();
}

#[test]
fn word_keys_leave_a_tab_name_unchanged() {
    let mut zellij = start_zellij();
    claim_first_terminal_and_wait_for_prompt(&zellij);

    zellij.send_stdin(&keys::prefixed_ctrl('t'));
    zellij.send_stdin(&keys::key('r'));
    type_around_word_keys(&zellij);

    zellij.wait_until("the word keys added nothing to the name", |grid_snapshot| {
        grid_snapshot.contains("abcd") && grid_snapshot.contains("RENAMING TAB")
    });
    zellij.quit();
}

#[test]
fn word_keys_leave_a_pane_name_unchanged() {
    let mut zellij = start_zellij();
    claim_first_terminal_and_wait_for_prompt(&zellij);

    zellij.send_stdin(&keys::prefixed_ctrl('p'));
    zellij.send_stdin(&keys::key('c'));
    type_around_word_keys(&zellij);

    zellij.wait_until("the word keys added nothing to the name", |grid_snapshot| {
        grid_snapshot.contains("abcd") && grid_snapshot.contains("RENAMING PANE")
    });
    zellij.quit();
}

#[test]
fn word_keys_leave_a_session_name_unchanged() {
    let zellij = start_zellij();
    claim_first_terminal_and_wait_for_prompt(&zellij);

    zellij.send_stdin(&keys::prefixed_ctrl('o'));
    zellij.send_stdin(&keys::key('r'));
    type_around_word_keys(&zellij);

    zellij.wait_until("the word keys added nothing to the name", |grid_snapshot| {
        grid_snapshot.contains("(abcd)")
    });
}
