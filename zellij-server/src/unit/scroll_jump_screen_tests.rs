use super::*;
use crate::screen::ScrollJumpInput;

fn captured(screen: &Screen) -> Vec<ClientId> {
    let mut clients: Vec<ClientId> = screen
        .scroll_jumps
        .captures
        .lock()
        .expect("TEST")
        .iter()
        .copied()
        .collect();
    clients.sort_unstable();
    clients
}

fn jump_is_reported(screen: &Screen, client_id: ClientId) -> bool {
    screen
        .mode_info
        .get(&client_id)
        .is_some_and(|mode_info| mode_info.scroll_jump_active)
}

fn scroll_view(screen: &Screen) -> &crate::panes::scroll_view::ScrollView {
    screen
        .get_active_tab(1)
        .expect("TEST")
        .get_active_pane(1)
        .and_then(|pane| pane.scroll_view())
        .expect("TEST")
}

fn query(screen: &Screen) -> Option<String> {
    scroll_view(screen)
        .jump()
        .map(|jump| jump.query().to_owned())
}

fn cursor(screen: &Screen) -> (usize, usize) {
    let cursor = scroll_view(screen).cursor();
    (cursor.line, cursor.column)
}

fn start_jump(screen: &mut Screen) {
    screen
        .change_mode(InputMode::Scroll, None, 1)
        .expect("TEST");
    screen.start_scroll_jump(1).expect("TEST");
}

fn send_input(screen: &mut Screen, client_id: ClientId, input: ScrollJumpInput) {
    screen
        .handle_scroll_jump_input(client_id, input)
        .expect("TEST");
}

fn type_text(screen: &mut Screen, text: &str) {
    send_input(screen, 1, ScrollJumpInput::Text(text.to_owned()));
}

fn assert_no_jump(screen: &Screen) {
    assert_eq!(captured(screen), Vec::<ClientId>::new());
    assert!(!jump_is_reported(screen, 1));
}

fn jumping_screen() -> (Screen, ServerReceiver) {
    let (mut screen, server_receiver) = screen_with_two_panes_and_scrollback();
    start_jump(&mut screen);
    assert_eq!(captured(&screen), [1]);
    (screen, server_receiver)
}

#[test]
fn a_jump_captures_the_keyboard_until_a_label_is_typed() {
    let (mut screen, _server_receiver) = jumping_screen();
    assert!(jump_is_reported(&screen, 1));

    type_text(&mut screen, "29");
    assert_eq!(captured(&screen), [1]);
    let target = scroll_view(&screen).jump().expect("TEST").targets()[0];
    type_text(&mut screen, &target.label.expect("TEST").to_string());

    assert_no_jump(&screen);
    assert_eq!(cursor(&screen), (target.line, target.column));
}

#[test]
fn a_jump_starts_only_in_scroll_and_search_modes() {
    for (mode, starts) in [
        (InputMode::Normal, false),
        (InputMode::EnterSearch, false),
        (InputMode::Scroll, true),
        (InputMode::Search, true),
    ] {
        let (mut screen, _server_receiver) = screen_with_two_panes_and_scrollback();
        screen.change_mode(mode, None, 1).expect("TEST");
        screen.start_scroll_jump(1).expect("TEST");
        assert_eq!(!captured(&screen).is_empty(), starts, "{mode:?}");
    }
}

#[test]
fn a_jump_in_a_plugin_pane_captures_nothing() {
    let (mut screen, _capture) = screen_with_floating_plugin(7);
    assert_eq!(screen.get_active_pane_id(&1), Some(PaneId::Plugin(7)));

    start_jump(&mut screen);

    assert_no_jump(&screen);
}

#[test]
fn cancelling_or_erasing_an_empty_query_releases_the_keyboard() {
    for input in [ScrollJumpInput::Cancel, ScrollJumpInput::Erase] {
        let (mut screen, _server_receiver) = jumping_screen();
        let cursor_before = cursor(&screen);

        send_input(&mut screen, 1, input);

        assert_no_jump(&screen);
        assert_eq!(cursor(&screen), cursor_before);
        assert_eq!(query(&screen), None);
    }
}

#[test]
fn leaving_the_scroll_and_search_modes_ends_the_jump() {
    for mode in [InputMode::Normal, InputMode::EnterSearch, InputMode::Pane] {
        let (mut screen, _server_receiver) = jumping_screen();
        screen.change_mode(mode, None, 1).expect("TEST");
        assert_no_jump(&screen);
    }
    let (mut screen, _server_receiver) = jumping_screen();
    screen
        .change_mode(InputMode::Search, None, 1)
        .expect("TEST");
    assert_eq!(captured(&screen), [1]);
}

#[test]
fn moving_focus_to_another_pane_ends_the_jump() {
    let (mut screen, _server_receiver) = jumping_screen();

    focus_right_pane(&mut screen);
    screen.render_to_clients().expect("TEST");

    assert_no_jump(&screen);
}

#[test]
fn closing_the_pane_ends_the_jump() {
    let (mut screen, _server_receiver) = jumping_screen();

    screen
        .get_active_tab_mut(1)
        .expect("TEST")
        .close_pane(PaneId::Terminal(1), false, None);
    screen.render_to_clients().expect("TEST");

    assert_no_jump(&screen);
}

#[test]
fn a_disconnecting_client_releases_its_jump() {
    let (mut screen, _server_receiver) = jumping_screen();

    screen.remove_client(1).expect("TEST");

    assert_eq!(captured(&screen), Vec::<ClientId>::new());
}

#[test]
fn discarding_the_frozen_view_for_input_ends_the_jump() {
    let (mut screen, _server_receiver) = jumping_screen();

    screen
        .discard_scroll_view_for_input(PaneId::Terminal(1))
        .expect("TEST");
    screen.render_to_clients().expect("TEST");

    assert_no_jump(&screen);
}

#[test]
fn input_for_a_jump_that_is_gone_captures_nothing() {
    let (mut screen, _server_receiver) = jumping_screen();
    focus_right_pane(&mut screen);

    type_text(&mut screen, "line");

    assert_no_jump(&screen);
}

#[test]
fn resizing_the_screen_keeps_the_jump_and_its_query() {
    let (mut screen, _server_receiver) = jumping_screen();
    type_text(&mut screen, "line");

    screen.set_client_size(1, Size { cols: 60, rows: 8 });
    screen.recompute_tab_size(0).expect("TEST");
    screen.render_to_clients().expect("TEST");

    assert_eq!(captured(&screen), [1]);
    assert_eq!(query(&screen), Some("line".to_owned()));
    let visible_matches = scroll_view(&screen).jump().expect("TEST").targets().len();
    assert!((1..10).contains(&visible_matches), "{visible_matches}");
}

#[test]
fn cancel_scroll_selection_during_a_jump_cancels_only_the_jump() {
    let (mut screen, server_receiver) = screen_with_two_panes_and_scrollback();
    screen
        .change_mode(InputMode::Scroll, None, 1)
        .expect("TEST");
    select_lines(&mut screen);
    screen.start_scroll_jump(1).expect("TEST");

    screen.cancel_scroll_selection(1, None).expect("TEST");

    assert_no_jump(&screen);
    assert_eq!(reported_selection(&screen), Some(ScrollSelectionKind::Line));
    assert_eq!(requested_modes(&server_receiver), []);
}

#[test]
fn search_results_survive_a_jump() {
    let (mut screen, _server_receiver) = screen_with_two_panes_and_scrollback();
    screen
        .change_mode(InputMode::Search, None, 1)
        .expect("TEST");
    let tab = screen.get_active_tab_mut(1).expect("TEST");
    tab.update_search_term(b"line 2".to_vec(), 1).expect("TEST");
    tab.search_up(1);
    let first_result = scroll_view(&screen).grid().search_results.active;
    assert!(first_result.is_some());

    screen.start_scroll_jump(1).expect("TEST");
    send_input(&mut screen, 1, ScrollJumpInput::Cancel);
    assert_eq!(
        scroll_view(&screen).grid().search_results.active,
        first_result
    );
    screen.get_active_tab_mut(1).expect("TEST").search_up(1);

    let next_result = scroll_view(&screen).grid().search_results.active;
    assert!(next_result.is_some());
    assert_ne!(next_result, first_result);
}

#[test]
fn only_the_initiating_client_drives_and_is_told_about_the_jump() {
    let (mut screen, _server_receiver) = screen_with_two_panes_and_scrollback();
    screen.add_client(2, false).expect("TEST");
    screen
        .change_mode(InputMode::Scroll, None, 2)
        .expect("TEST");
    start_jump(&mut screen);
    assert_eq!(captured(&screen), [1]);
    assert!(!jump_is_reported(&screen, 2));

    send_input(&mut screen, 2, ScrollJumpInput::Text("line".to_owned()));
    assert_eq!(query(&screen), Some(String::new()));
    send_input(&mut screen, 2, ScrollJumpInput::Cancel);
    assert_eq!(captured(&screen), [1]);
}

#[test]
fn another_client_moving_the_cursor_cancels_the_jump_and_still_moves() {
    let (mut screen, _server_receiver) = screen_with_two_panes_and_scrollback();
    screen.add_client(2, false).expect("TEST");
    screen
        .change_mode(InputMode::Scroll, None, 2)
        .expect("TEST");
    start_jump(&mut screen);
    let cursor_before = cursor(&screen);

    screen
        .get_active_tab_mut(2)
        .expect("TEST")
        .move_scroll_cursor(ScrollCursorMotion::Up, 2)
        .expect("TEST");
    screen.render_to_clients().expect("TEST");

    assert_no_jump(&screen);
    assert_eq!(cursor(&screen).0, cursor_before.0 - 1);
}

#[test]
fn a_second_client_starting_a_jump_on_the_pane_takes_it_over() {
    let (mut screen, _server_receiver) = screen_with_two_panes_and_scrollback();
    screen.add_client(2, false).expect("TEST");
    screen
        .change_mode(InputMode::Scroll, None, 2)
        .expect("TEST");
    start_jump(&mut screen);

    screen.start_scroll_jump(2).expect("TEST");

    assert_eq!(captured(&screen), [2]);
    assert!(!jump_is_reported(&screen, 1));
    assert!(jump_is_reported(&screen, 2));
}

#[test]
fn a_left_press_in_the_jumping_pane_only_cancels_the_jump() {
    let (mut screen, _server_receiver) = jumping_screen();
    let cursor_before = cursor(&screen);

    screen.handle_mouse_event(MouseEvent::new_left_press_event(Position::new(2, 3)), 1);
    assert_no_jump(&screen);
    screen.handle_mouse_event(MouseEvent::new_left_motion_event(Position::new(4, 8)), 1);
    screen.handle_mouse_event(MouseEvent::new_left_release_event(Position::new(4, 8)), 1);

    assert_eq!(cursor(&screen), cursor_before);
    assert!(!scroll_view(&screen).has_highlight());

    screen.handle_mouse_event(MouseEvent::new_left_press_event(Position::new(2, 3)), 1);
    screen.handle_mouse_event(MouseEvent::new_left_release_event(Position::new(2, 3)), 1);
    assert_ne!(cursor(&screen), cursor_before);
}

#[test]
fn other_mouse_events_in_the_jumping_pane_do_nothing() {
    let (mut screen, _server_receiver) = jumping_screen();
    let cursor_before = cursor(&screen);
    let position = Position::new(2, 3);

    for event in [
        MouseEvent::new_scroll_up_event(position),
        MouseEvent::new_scroll_down_event(position),
        MouseEvent::new_buttonless_motion(position),
        MouseEvent::new_right_press_event(position),
        MouseEvent::new_right_release_event(position),
        MouseEvent::new_middle_press_event(position),
        MouseEvent::new_middle_release_event(position),
    ] {
        screen.handle_mouse_event(event, 1);
    }

    assert_eq!(captured(&screen), [1]);
    assert_eq!(cursor(&screen), cursor_before);
    assert!(!screen.active_pane_is_scrolled(1));
}

#[test]
fn clicking_another_pane_cancels_the_jump_and_focuses_that_pane() {
    let (mut screen, _server_receiver) = jumping_screen();

    screen.handle_mouse_event(MouseEvent::new_left_press_event(Position::new(2, 60)), 1);
    screen.handle_mouse_event(MouseEvent::new_left_release_event(Position::new(2, 60)), 1);

    assert_no_jump(&screen);
    assert_eq!(screen.get_active_pane_id(&1), Some(PaneId::Terminal(2)));
}

#[test]
fn a_jump_started_outside_the_key_route_captures_before_the_action_returns() {
    let size = Size { cols: 80, rows: 20 };
    let client_id = 1;
    let mut mock_screen = MockScreen::new(size);
    let session_metadata = mock_screen.clone_session_metadata();
    let screen_thread = mock_screen.run(Some(TiledPaneLayout::default()), vec![]);
    let _ = mock_screen.to_screen.send(ScreenInstruction::ChangeMode(
        InputMode::Scroll,
        None,
        client_id,
        None,
    ));

    route_action(
        Action::StartScrollJump,
        client_id,
        None,
        None,
        session_metadata.senders.clone(),
        None,
        None,
        InputMode::Normal,
        None,
        false,
    )
    .expect("TEST");
    let captured_clients = session_metadata
        .scroll_jump_captures
        .lock()
        .expect("TEST")
        .clone();

    mock_screen.teardown(vec![screen_thread]);
    assert_eq!(captured_clients, HashSet::from([client_id]));
}

#[test]
fn captured_keys_are_taken_only_while_nothing_else_holds_the_keyboard() {
    let mut mock_screen = MockScreen::new(Size {
        cols: 121,
        rows: 20,
    });
    let mut session_metadata = mock_screen.clone_session_metadata();
    session_metadata
        .current_input_modes
        .insert(1, InputMode::Scroll);
    assert!(!session_metadata.scroll_jump_takes_keys(1));
    session_metadata
        .scroll_jump_captures
        .lock()
        .expect("TEST")
        .insert(1);
    assert!(session_metadata.scroll_jump_takes_keys(1));
    assert!(!session_metadata.scroll_jump_takes_keys(2));

    session_metadata.popup_clients.insert(1);
    assert!(!session_metadata.scroll_jump_takes_keys(1));
    session_metadata.popup_clients.clear();

    session_metadata
        .current_input_modes
        .insert(1, InputMode::Normal);
    assert!(!session_metadata.scroll_jump_takes_keys(1));
    session_metadata
        .current_input_modes
        .insert(1, InputMode::Search);
    assert!(session_metadata.scroll_jump_takes_keys(1));

    session_metadata.remove_key_passthrough_client(1);
    assert!(!session_metadata.scroll_jump_takes_keys(1));
    mock_screen.screen_receiver.take();
}
