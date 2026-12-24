#![cfg(unix)]

use zellij_integration_tests::attention::wait_for_counted;
use zellij_integration_tests::inbox::{
    open_inbox_on, press_type_key, session_needing_you, ATTENTION_CONFIG, SESSIONS_HELP,
    TYPING_INTO,
};
use zellij_integration_tests::{
    claim_first_terminal_and_wait_for_prompt, keys, start_zellij, CellStyle, GridSnapshot,
    NestedHarness, TestRunner, PROMPT, TERMINAL_SIZE,
};

const PREFIX_HINT: &str = "Ctrl a +";
const CTRL_A: u8 = 0x01;
const CTRL_C: u8 = 0x03;
const CTRL_P: u8 = 0x10;
const RENAME_SESSION_PROMPT: &str = "New name for current session";

fn pane_mode(grid_snapshot: &GridSnapshot) -> bool {
    grid_snapshot.contains("<p> PANE") && grid_snapshot.contains("Fullscreen")
}

fn locked(grid_snapshot: &GridSnapshot) -> bool {
    grid_snapshot.contains("LOCK") && !grid_snapshot.contains("PANE")
}

fn unlocked(grid_snapshot: &GridSnapshot) -> bool {
    grid_snapshot.status_bar_appears() && grid_snapshot.contains("PANE")
}

fn prefix_hint_style(grid_snapshot: &GridSnapshot) -> Option<Vec<CellStyle>> {
    let (column, row) = grid_snapshot.position_of(PREFIX_HINT)?;
    Some(
        (column..column + "Ctrl a".len())
            .map(|column| grid_snapshot.cell_style(column, row))
            .collect(),
    )
}

#[test]
fn a_direct_ctrl_p_reaches_the_shell_and_does_not_enter_pane_mode() {
    let mut zellij = start_zellij();
    let terminal = claim_first_terminal_and_wait_for_prompt(&zellij);
    terminal.disable_echo();

    zellij.send_stdin(&keys::ctrl('p'));
    zellij.send_stdin(&keys::key('z'));

    let stdin = terminal.wait_for_stdin("both keys reach the shell", |stdin| stdin.ends_with(b"z"));
    assert_eq!(stdin, [CTRL_P, b'z']);
    assert!(!pane_mode(&zellij.snapshot()), "{}", zellij.snapshot());
    zellij.quit();
}

#[test]
fn the_prefix_and_then_p_enters_pane_mode() {
    let mut zellij = start_zellij();
    let terminal = claim_first_terminal_and_wait_for_prompt(&zellij);

    zellij.send_stdin(&keys::PREFIX);
    zellij.send_stdin(&keys::key('p'));

    zellij.wait_until("pane mode entered", pane_mode);
    assert!(
        terminal.stdin_bytes().is_empty(),
        "{:?}",
        terminal.stdin_bytes()
    );
    zellij.send_stdin(&keys::ESC);
    zellij.quit();
}

#[test]
fn the_prefix_twice_sends_one_ctrl_a_to_the_pane() {
    let mut zellij = start_zellij();
    let terminal = claim_first_terminal_and_wait_for_prompt(&zellij);
    terminal.disable_echo();

    zellij.send_stdin(&keys::PREFIX);
    zellij.send_stdin(&keys::PREFIX);
    zellij.send_stdin(&keys::key('z'));

    let stdin =
        terminal.wait_for_stdin("the literal prefix arrives", |stdin| stdin.ends_with(b"z"));
    assert_eq!(stdin, [CTRL_A, b'z']);

    zellij.send_stdin(&keys::prefixed_ctrl('g'));
    zellij.wait_until("interface locked", locked);
    zellij.send_stdin(&keys::PREFIX);
    zellij.send_stdin(&keys::PREFIX);
    zellij.send_stdin(&keys::key('y'));

    let stdin = terminal.wait_for_stdin("the literal prefix arrives while locked", |stdin| {
        stdin.ends_with(b"y")
    });
    assert_eq!(stdin, [CTRL_A, b'z', CTRL_A, b'y']);
    zellij.send_stdin(&keys::prefixed_ctrl('g'));
    zellij.wait_until("interface unlocked", unlocked);
    zellij.quit();
}

#[test]
fn the_status_bar_marks_the_prefix_while_the_next_key_is_awaited() {
    let mut zellij = start_zellij();
    let terminal = claim_first_terminal_and_wait_for_prompt(&zellij);
    let idle = zellij.wait_until("the status bar names the prefix", |grid_snapshot| {
        grid_snapshot.contains(PREFIX_HINT)
    });
    let idle_style = prefix_hint_style(&idle).unwrap();

    zellij.send_stdin(&keys::PREFIX);
    let pending = zellij.wait_until("the prefix is highlighted", |grid_snapshot| {
        prefix_hint_style(grid_snapshot).map_or(false, |style| style != idle_style)
    });
    assert_eq!(pending.text, idle.text);

    zellij.send_stdin(&keys::ESC);
    zellij.wait_until("the highlight is gone", |grid_snapshot| {
        prefix_hint_style(grid_snapshot).map_or(false, |style| style == idle_style)
    });
    assert!(
        terminal.stdin_bytes().is_empty(),
        "{:?}",
        terminal.stdin_bytes()
    );
    zellij.quit();
}

#[test]
fn while_locked_only_the_prefixed_unlock_key_is_taken_from_the_pane() {
    let mut zellij = start_zellij();
    let terminal = claim_first_terminal_and_wait_for_prompt(&zellij);
    terminal.disable_echo();
    zellij.send_stdin(&keys::prefixed_ctrl('g'));
    zellij.wait_until("interface locked", locked);

    zellij.send_stdin(&keys::ctrl('p'));
    zellij.send_stdin(&keys::ctrl('g'));
    zellij.send_stdin(&keys::prefixed_ctrl('p'));
    zellij.send_stdin(&keys::PREFIX);
    zellij.send_stdin(&keys::ESC);
    zellij.send_stdin(&keys::key('z'));

    let stdin = terminal.wait_for_stdin("every other key passes through", |stdin| {
        stdin.ends_with(b"z")
    });
    assert_eq!(
        stdin,
        [CTRL_P, 0x07, CTRL_A, b'p', CTRL_A, keys::ESC[0], b'z']
    );
    assert!(locked(&zellij.snapshot()), "{}", zellij.snapshot());

    zellij.send_stdin(&keys::prefixed_ctrl('g'));
    zellij.wait_until("interface unlocked", unlocked);
    assert_eq!(terminal.stdin_bytes(), stdin);
    zellij.quit();
}

#[test]
fn a_focused_plugin_ignores_direct_ctrl_keys_and_accepts_prefixed_ones() {
    let mut zellij = start_zellij();
    claim_first_terminal_and_wait_for_prompt(&zellij);
    zellij.send_stdin(&keys::INBOX_KEY);
    zellij.wait_until("the session manager is open", |grid_snapshot| {
        grid_snapshot.contains(SESSIONS_HELP)
    });

    zellij.send_stdin(&keys::ctrl('r'));
    zellij.send_stdin(&keys::ctrl('p'));
    zellij.send_stdin(&keys::F1);
    let all_keys = zellij.wait_until("all keys are listed", |grid_snapshot| {
        grid_snapshot.contains("All keys")
    });
    assert!(!all_keys.contains(RENAME_SESSION_PROMPT), "{}", all_keys);
    assert!(!pane_mode(&all_keys), "{}", all_keys);
    zellij.send_stdin(&keys::ESC);
    zellij.wait_until("the key list closed", |grid_snapshot| {
        !grid_snapshot.contains("All keys") && grid_snapshot.contains(SESSIONS_HELP)
    });

    zellij.send_stdin(&keys::prefixed_ctrl('r'));
    zellij.wait_until("the rename prompt is shown", |grid_snapshot| {
        grid_snapshot.contains(RENAME_SESSION_PROMPT)
    });
    zellij.send_stdin(&keys::ESC);
    zellij.kill_session();
}

#[test]
fn a_live_view_receives_direct_ctrl_keys_and_the_doubled_prefix() {
    let mut zellij = TestRunner::new(TERMINAL_SIZE)
        .with_config(ATTENTION_CONFIG)
        .start();
    claim_first_terminal_and_wait_for_prompt(&zellij);
    let (other, terminal) = session_needing_you("Type here?");
    wait_for_counted(other.session_name(), 1);
    open_inbox_on(&zellij, "Type here?");
    press_type_key(&zellij);
    zellij.wait_until("typing into the view started", |grid_snapshot| {
        grid_snapshot.contains(TYPING_INTO)
    });

    zellij.send_stdin(&keys::ctrl('c'));
    zellij.send_stdin(&keys::ctrl('p'));
    zellij.send_stdin(&keys::PREFIX);
    zellij.send_stdin(&keys::PREFIX);
    zellij.send_stdin(&keys::key('z'));

    let stdin = terminal.wait_for_stdin("the keys reach the viewed pane", |stdin| {
        stdin.ends_with(b"z")
    });
    assert_eq!(stdin, [CTRL_C, CTRL_P, CTRL_A, b'z']);
    assert!(
        zellij.snapshot().contains(TYPING_INTO),
        "{}",
        zellij.snapshot()
    );
    zellij.kill_session();
}

#[test]
fn a_host_passing_keys_through_does_not_handle_the_prefix() {
    let mut nested = NestedHarness::start_with_host_config(
        TERMINAL_SIZE,
        r#"nested_session_handling "descend""#,
    );
    nested.wait_for_guest_to_announce();
    nested.wait_for_host_to_acknowledge_guest();
    nested.wait_for_host_to_descend_into_guest();
    nested.guest.wait_for_app_load();
    let guest_terminal = nested.guest.expect_pty_spawn();
    guest_terminal.disable_echo();

    nested.host.send_stdin(&keys::ctrl('p'));
    nested.host.send_stdin(&keys::PREFIX);
    nested.host.send_stdin(&keys::PREFIX);
    nested.host.send_stdin(&keys::key('z'));

    let stdin = guest_terminal.wait_for_stdin("the keys reach the guest's shell", |stdin| {
        stdin.ends_with(b"z")
    });
    assert_eq!(stdin, [CTRL_P, CTRL_A, b'z']);

    nested.host.send_stdin(&keys::prefixed_ctrl('p'));
    nested
        .guest
        .wait_until("the guest entered pane mode", |grid_snapshot| {
            grid_snapshot.contains("Fullscreen")
        });
    nested.host.send_stdin(&keys::ESC);

    nested.guest.quit();
    nested.wait_for_host_to_reclaim_focus_after_guest_exit();
    nested.host.quit();
}

#[test]
fn a_guest_in_an_ordinary_pane_is_driven_with_the_prefix_twice() {
    let mut nested =
        NestedHarness::start_with_host_config(TERMINAL_SIZE, r#"nested_session_handling "never""#);
    nested.wait_for_guest_to_announce();
    nested.wait_for_host_to_acknowledge_guest();
    nested.guest.wait_for_app_load();
    nested.guest.expect_pty_spawn();

    nested.host.send_stdin(&keys::PREFIX);
    nested.host.send_stdin(&keys::PREFIX);
    nested.host.send_stdin(&keys::key('p'));
    nested.host.send_stdin(&keys::key('d'));
    nested.guest.expect_pty_spawn().output(PROMPT);
    nested
        .guest
        .wait_until("the guest split its pane", |grid_snapshot| {
            grid_snapshot.contains("Pane #2")
        });
    assert!(
        !nested.host.snapshot().contains("Pane #3"),
        "{}",
        nested.host.snapshot()
    );

    nested.host.send_stdin(&keys::prefixed_ctrl('g'));
    nested
        .host
        .wait_until("the host is locked", |grid_snapshot| {
            grid_snapshot.lines().last().map_or(false, |line| {
                line.contains("LOCK") && !line.contains("PANE")
            })
        });
    nested.host.send_stdin(&keys::prefixed_ctrl('p'));
    nested.host.send_stdin(&keys::key('d'));
    nested.guest.expect_pty_spawn().output(PROMPT);
    nested.guest.wait_until(
        "the guest split its pane again through a locked host",
        |grid_snapshot| grid_snapshot.contains("Pane #3"),
    );

    nested.guest.quit();
    nested.wait_for_host_to_reclaim_focus_after_guest_exit();
    nested.host.quit();
}

#[test]
fn the_awaited_key_belongs_to_the_client_that_pressed_the_prefix() {
    let mut zellij = start_zellij();
    let terminal = claim_first_terminal_and_wait_for_prompt(&zellij);
    terminal.disable_echo();
    let second_client = zellij.attach_client(TERMINAL_SIZE);
    second_client.wait_until("the second client attached", unlocked);
    let idle = zellij.wait_until("both clients are shown", unlocked);
    let idle_style = prefix_hint_style(&idle).unwrap();

    zellij.send_stdin(&keys::PREFIX);
    zellij.wait_until("the first client is awaiting a key", |grid_snapshot| {
        prefix_hint_style(grid_snapshot).map_or(false, |style| style != idle_style)
    });
    let second_snapshot = second_client.snapshot();
    assert_eq!(
        prefix_hint_style(&second_snapshot),
        Some(idle_style),
        "{}",
        second_snapshot
    );

    second_client.send_stdin(&keys::key('p'));
    terminal.wait_for_stdin("the second client types as usual", |stdin| stdin == b"p");

    zellij.send_stdin(&keys::key('p'));
    zellij.wait_until("the first client entered pane mode", pane_mode);
    assert!(
        !pane_mode(&second_client.snapshot()),
        "{}",
        second_client.snapshot()
    );
    assert_eq!(terminal.stdin_bytes(), b"p");

    zellij.send_stdin(&keys::ESC);
    second_client.detach();
    zellij.quit();
}
