use super::*;
use crate::tab::{directory_tab_name, Tab};

const CLIENT: ClientId = 1;
const OTHER_CLIENT: ClientId = 2;

fn size() -> Size {
    Size {
        cols: 121,
        rows: 20,
    }
}

fn screen_with_tab() -> Screen {
    let mut screen = create_new_screen(size(), true, true);
    new_tab(&mut screen, 1, 0);
    screen
}

fn set_directory(screen: &mut Screen, pid: u32, directory: &str) {
    screen.update_pane_directory(PaneId::Terminal(pid), Some(PathBuf::from(directory)));
}

fn tab_name(screen: &Screen, tab_id: usize) -> String {
    screen.tabs.get(&tab_id).unwrap().effective_name()
}

fn active_tab(screen: &mut Screen) -> &mut Tab {
    screen.get_active_tab_mut(CLIENT).unwrap()
}

fn split(screen: &mut Screen, pid: u32) {
    active_tab(screen)
        .vertical_split(PaneId::Terminal(pid), None, CLIENT, None, None)
        .unwrap();
}

fn focus(screen: &mut Screen, pid: u32, client_id: ClientId) {
    screen
        .get_active_tab_mut(client_id)
        .unwrap()
        .focus_pane_with_id(PaneId::Terminal(pid), false, false, client_id)
        .unwrap();
}

fn add_pane(screen: &mut Screen, pane_id: PaneId, placement: NewPanePlacement) {
    active_tab(screen)
        .new_pane(
            pane_id,
            None,
            None,
            false,
            true,
            placement,
            Some(CLIENT),
            None,
        )
        .unwrap();
}

fn set_mode(screen: &mut Screen, mode: InputMode) {
    screen.change_mode(mode, None, CLIENT).unwrap();
}

fn type_into_name(screen: &mut Screen, input: &str) {
    screen
        .update_active_tab_name(input.as_bytes().to_vec(), CLIENT)
        .unwrap();
}

fn undo_rename(screen: &mut Screen) {
    screen.undo_active_rename_tab(CLIENT).unwrap();
}

fn rename_tab(screen: &mut Screen, tab_id: usize, name: &str) {
    screen
        .tabs
        .get_mut(&tab_id)
        .unwrap()
        .rename(name.to_owned());
}

fn bar_names(screen: &mut Screen) -> Vec<String> {
    let (to_plugin, from_screen) = channels::unbounded::<(PluginInstruction, ErrorContext)>();
    let previous_sender = screen
        .bus
        .senders
        .to_plugin
        .replace(SenderWithContext::new(to_plugin));
    screen.state_report_target = Some((1, CLIENT));
    screen.generate_and_report_tab_state().unwrap();
    screen.state_report_target = None;
    screen.bus.senders.to_plugin = previous_sender;
    from_screen
        .try_iter()
        .find_map(|(instruction, _)| match instruction {
            PluginInstruction::Update(updates) => {
                updates.into_iter().find_map(|(_, _, event)| match event {
                    Event::TabUpdate(tabs) => Some(tabs.into_iter().map(|tab| tab.name).collect()),
                    _ => None,
                })
            },
            _ => None,
        })
        .expect("no TabUpdate was sent")
}

fn serialized_layout(screen: &Screen) -> String {
    zellij_utils::session_serialization::serialize_session_layout(
        screen.get_layout_metadata(None, None).into(),
    )
    .unwrap()
    .0
}

fn show_pane_titles_in_tab_name(screen: &mut Screen) {
    active_tab(screen).set_pane_frames(PaneFrameStyle::Titles);
}

fn set_pane_title(screen: &mut Screen, pid: u32, title: &str) {
    active_tab(screen)
        .handle_pty_bytes(pid, format!("\u{1b}]0;{}\u{7}", title).into_bytes())
        .unwrap();
}

#[test]
fn a_directory_is_named_by_its_last_component() {
    let home = vec![PathBuf::from("/Users/me")];
    let name = |directory: &str| directory_tab_name(&PathBuf::from(directory), &home);
    assert_eq!(name("/Users/me/work/zellij"), "zellij");
    assert_eq!(name("/Users/me"), "~");
    assert_eq!(name("/Users/me/"), "~");
    assert_eq!(name("/"), "/");
    assert_eq!(
        name("/tmp/with\u{1b}control\ncharacters"),
        "withcontrolcharacters"
    );
    let long_name = "a".repeat(200);
    assert_eq!(name(&format!("/tmp/{}", long_name)), long_name);
}

#[test]
fn an_unnamed_tab_takes_the_directory_of_its_focused_pane() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");
    assert_eq!(tab_name(&screen, 0), "first");
    assert_eq!(bar_names(&mut screen), vec!["first"]);

    split(&mut screen, 2);
    set_directory(&mut screen, 2, "/work/second");
    assert_eq!(tab_name(&screen, 0), "second");
    focus(&mut screen, 1, CLIENT);
    assert_eq!(tab_name(&screen, 0), "first");

    set_directory(&mut screen, 2, "/work/elsewhere");
    assert_eq!(tab_name(&screen, 0), "first");
}

#[test]
fn a_directory_that_arrives_before_its_pane_is_used_once_the_pane_exists() {
    let mut screen = create_new_screen(size(), true, true);
    set_directory(&mut screen, 1, "/work/early");
    new_tab(&mut screen, 1, 0);
    assert_eq!(tab_name(&screen, 0), "early");
}

#[test]
fn a_focused_floating_pane_names_the_tab() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/tiled");
    set_directory(&mut screen, 2, "/work/floating");
    assert_eq!(tab_name(&screen, 0), "tiled");

    add_pane(
        &mut screen,
        PaneId::Terminal(2),
        NewPanePlacement::Floating(None),
    );
    assert_eq!(tab_name(&screen, 0), "floating");

    active_tab(&mut screen)
        .toggle_floating_panes(Some(CLIENT), None, None)
        .unwrap();
    assert_eq!(tab_name(&screen, 0), "tiled");
}

#[test]
fn a_pane_without_a_directory_keeps_the_previous_directory_name() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");
    assert_eq!(tab_name(&screen, 0), "first");

    add_pane(
        &mut screen,
        PaneId::Plugin(1),
        NewPanePlacement::Floating(None),
    );
    assert_eq!(tab_name(&screen, 0), "first");

    screen.update_pane_directory(PaneId::Terminal(1), None);
    assert_eq!(tab_name(&screen, 0), "first");
}

#[test]
fn a_tab_with_no_known_directory_is_named_as_before() {
    let mut screen = screen_with_tab();
    show_pane_titles_in_tab_name(&mut screen);
    assert_eq!(tab_name(&screen, 0), "Tab #1");

    set_pane_title(&mut screen, 1, "program title");
    assert_eq!(bar_names(&mut screen), vec!["program title"]);
    assert_eq!(tab_name(&screen, 0), "Tab #1");

    set_directory(&mut screen, 1, "/work/first");
    assert_eq!(bar_names(&mut screen), vec!["first"]);
}

#[test]
fn a_tab_no_client_is_looking_at_follows_its_pane_too() {
    let mut screen = screen_with_tab();
    new_tab(&mut screen, 2, 1);
    set_directory(&mut screen, 1, "/work/background");
    assert_eq!(tab_name(&screen, 0), "background");
    set_directory(&mut screen, 1, "/work/moved");
    assert_eq!(tab_name(&screen, 0), "moved");
}

#[test]
fn an_explicit_name_stays_until_it_is_emptied() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    rename_tab(&mut screen, 0, "custom");
    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "custom");
    assert_eq!(bar_names(&mut screen), vec!["custom"]);

    rename_tab(&mut screen, 0, "");
    assert_eq!(tab_name(&screen, 0), "second");
}

#[test]
fn an_explicit_name_that_looks_like_a_default_one_is_kept() {
    let mut screen = screen_with_tab();
    show_pane_titles_in_tab_name(&mut screen);
    set_pane_title(&mut screen, 1, "program title");
    set_directory(&mut screen, 1, "/work/first");

    rename_tab(&mut screen, 0, "Tab #1");
    assert_eq!(tab_name(&screen, 0), "Tab #1");
    assert_eq!(bar_names(&mut screen), vec!["Tab #1"]);
}

#[test]
fn a_tab_created_with_a_name_keeps_it() {
    let mut screen = screen_with_tab();
    screen
        .new_tab(1, (vec![], vec![]), Some("given".to_owned()), None)
        .unwrap();
    set_directory(&mut screen, 1, "/work/first");
    assert_eq!(tab_name(&screen, 1), "given");
}

#[test]
fn a_cleared_name_shows_empty_while_renaming_and_follows_again_afterwards() {
    let mut screen = screen_with_tab();
    show_pane_titles_in_tab_name(&mut screen);
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    type_into_name(&mut screen, "\0");
    assert_eq!(bar_names(&mut screen), vec![""]);
    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(bar_names(&mut screen), vec![""]);

    set_mode(&mut screen, InputMode::Normal);
    assert_eq!(tab_name(&screen, 0), "second");
    set_directory(&mut screen, 1, "/work/third");
    assert_eq!(tab_name(&screen, 0), "third");
}

#[test]
fn a_name_typed_while_renaming_is_kept() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    type_into_name(&mut screen, "\0");
    type_into_name(&mut screen, "mi");
    set_directory(&mut screen, 1, "/work/second");
    type_into_name(&mut screen, "ne");
    assert_eq!(tab_name(&screen, 0), "mine");
    set_mode(&mut screen, InputMode::Normal);

    set_directory(&mut screen, 1, "/work/third");
    assert_eq!(tab_name(&screen, 0), "mine");
}

#[test]
fn retyping_the_directory_name_after_clearing_it_pins_it() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    type_into_name(&mut screen, "\0");
    type_into_name(&mut screen, "first");
    set_mode(&mut screen, InputMode::Normal);

    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "first");
}

#[test]
fn editing_without_clearing_starts_from_the_directory_name() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    assert_eq!(bar_names(&mut screen), vec!["first"]);
    type_into_name(&mut screen, "-x");
    assert_eq!(tab_name(&screen, 0), "first-x");
    set_mode(&mut screen, InputMode::Normal);

    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "first-x");
}

#[test]
fn leaving_the_rename_mode_without_a_change_keeps_following() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "first");
    set_mode(&mut screen, InputMode::Normal);
    assert_eq!(tab_name(&screen, 0), "second");

    set_mode(&mut screen, InputMode::RenameTab);
    type_into_name(&mut screen, "x");
    type_into_name(&mut screen, "\u{7f}");
    set_mode(&mut screen, InputMode::Normal);
    set_directory(&mut screen, 1, "/work/third");
    assert_eq!(tab_name(&screen, 0), "third");
}

#[test]
fn cancelling_a_rename_keeps_following() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    type_into_name(&mut screen, "\0");
    type_into_name(&mut screen, "discarded");
    undo_rename(&mut screen);
    assert_eq!(tab_name(&screen, 0), "first");
    set_mode(&mut screen, InputMode::Tab);

    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "second");
    assert!(serialized_layout(&screen).contains("tab name=\"Tab #1\""));
}

#[test]
fn cancelling_a_rename_of_a_named_tab_keeps_its_name() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");
    rename_tab(&mut screen, 0, "custom");

    set_mode(&mut screen, InputMode::RenameTab);
    type_into_name(&mut screen, "\0");
    type_into_name(&mut screen, "discarded");
    undo_rename(&mut screen);
    set_mode(&mut screen, InputMode::Tab);

    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "custom");
}

#[test]
fn undoing_a_finished_rename_returns_to_following() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    type_into_name(&mut screen, "-x");
    set_mode(&mut screen, InputMode::Normal);
    undo_rename(&mut screen);

    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "second");
    assert!(serialized_layout(&screen).contains("tab name=\"Tab #1\""));
}

#[test]
fn renaming_a_targeted_tab_and_typing_nothing_keeps_following() {
    let mut screen = screen_with_tab();
    new_tab(&mut screen, 2, 1);
    set_directory(&mut screen, 1, "/work/first");

    screen.start_rename_tab_with_tab_id(0, CLIENT);
    assert_eq!(tab_name(&screen, 0), "");
    set_mode(&mut screen, InputMode::RenameTab);
    assert_eq!(tab_name(&screen, 0), "");
    set_mode(&mut screen, InputMode::Normal);

    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "second");
}

#[test]
fn a_client_that_leaves_while_renaming_ends_the_rename() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    type_into_name(&mut screen, "\0");
    screen.remove_client(CLIENT).unwrap();

    assert_eq!(tab_name(&screen, 0), "first");
}

#[test]
fn renaming_from_the_command_line_pins_the_name_and_an_empty_one_releases_it() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    type_into_name(&mut screen, "\0");
    type_into_name(&mut screen, "from cli");
    set_directory(&mut screen, 1, "/work/second");
    assert_eq!(tab_name(&screen, 0), "from cli");

    type_into_name(&mut screen, "\0");
    type_into_name(&mut screen, "");
    assert_eq!(tab_name(&screen, 0), "second");
}

#[test]
fn the_tab_follows_the_client_that_last_changed_focus() {
    let (screen, _tty_stdin_bytes, _server_receiver) =
        create_new_screen_with_capture(size(), true, true, true, false);
    let mut screen = screen;
    new_tab(&mut screen, 1, 0);
    split(&mut screen, 2);
    set_directory(&mut screen, 1, "/work/left");
    set_directory(&mut screen, 2, "/work/right");
    focus(&mut screen, 1, CLIENT);
    assert_eq!(tab_name(&screen, 0), "left");

    screen.add_client(OTHER_CLIENT, false).unwrap();
    assert_eq!(tab_name(&screen, 0), "left");

    focus(&mut screen, 2, OTHER_CLIENT);
    assert_eq!(tab_name(&screen, 0), "right");

    focus(&mut screen, 2, CLIENT);
    assert_eq!(tab_name(&screen, 0), "right");
    focus(&mut screen, 1, CLIENT);
    assert_eq!(tab_name(&screen, 0), "left");

    focus(&mut screen, 1, OTHER_CLIENT);
    assert_eq!(tab_name(&screen, 0), "left");
    focus(&mut screen, 2, OTHER_CLIENT);
    assert_eq!(tab_name(&screen, 0), "right");

    screen.remove_client(OTHER_CLIENT).unwrap();
    assert_eq!(tab_name(&screen, 0), "left");
}

#[test]
fn the_exit_status_is_only_added_to_the_name_sent_to_the_bar() {
    let mut screen = screen_with_tab();
    show_pane_titles_in_tab_name(&mut screen);
    set_directory(&mut screen, 1, "/work/first");
    active_tab(&mut screen).hold_pane(PaneId::Terminal(1), Some(1), false, RunCommand::default());

    assert_eq!(bar_names(&mut screen), vec!["first [ EXIT CODE: 1 ] "]);
    assert_eq!(screen.tab_names_in_position_order(), vec!["first"]);
    assert_eq!(screen.get_tab_info(0).unwrap().name, "first");
    assert_eq!(screen.session_snapshot(None).tabs[0].name, "first");
    assert!(serialized_layout(&screen).contains("tab name=\"Tab #1\""));
}

#[test]
fn every_listing_reports_the_directory_name() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    assert_eq!(screen.tab_names_in_position_order(), vec!["first"]);
    assert_eq!(screen.get_tab_info(0).unwrap().name, "first");
    assert_eq!(screen.collect_tab_list(CLIENT).unwrap()[0].name, "first");
    assert_eq!(screen.collect_pane_list(true).unwrap()[0].tab_name, "first");
    assert_eq!(
        screen.get_current_tab_info(CLIENT).unwrap().unwrap().name,
        "first"
    );
    assert_eq!(
        screen.generate_and_report_tab_state().unwrap()[0].name,
        "first"
    );
    assert_eq!(screen.session_snapshot(None).tabs[0].name, "first");
}

#[test]
fn going_to_a_shared_name_picks_the_earliest_tab() {
    let mut screen = screen_with_tab();
    new_tab(&mut screen, 2, 1);
    new_tab(&mut screen, 3, 2);
    set_directory(&mut screen, 1, "/one/same");
    set_directory(&mut screen, 2, "/two/same");
    set_directory(&mut screen, 3, "/three/other");

    assert!(screen.go_to_tab_name("same".to_owned(), CLIENT).unwrap());
    assert_eq!(screen.get_active_tab(CLIENT).unwrap().id, 0);
    assert!(!screen.go_to_tab_name("Tab #2".to_owned(), CLIENT).unwrap());
}

#[test]
fn a_saved_session_keeps_default_and_explicit_names() {
    let mut screen = screen_with_tab();
    new_tab(&mut screen, 2, 1);
    set_directory(&mut screen, 1, "/work/first");
    set_directory(&mut screen, 2, "/work/second");
    rename_tab(&mut screen, 1, "custom");

    let layout = serialized_layout(&screen);
    assert!(layout.contains("tab name=\"Tab #1\""), "{}", layout);
    assert!(layout.contains("tab name=\"custom\""), "{}", layout);
    assert!(!layout.contains("tab name=\"first\""), "{}", layout);

    set_mode(&mut screen, InputMode::RenameTab);
    let layout = serialized_layout(&screen);
    assert!(layout.contains("tab name=\"custom\""), "{}", layout);
}

#[test]
fn a_tab_being_edited_is_still_saved_as_unnamed() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    set_mode(&mut screen, InputMode::RenameTab);
    assert!(serialized_layout(&screen).contains("tab name=\"Tab #1\""));
}

#[test]
fn a_default_name_from_a_layout_counts_as_no_name() {
    let mut screen = screen_with_tab();
    set_directory(&mut screen, 1, "/work/first");

    let tab = screen.tabs.get_mut(&0).unwrap();
    tab.apply_layout_name("Tab #7".to_owned());
    assert_eq!(tab_name(&screen, 0), "first");
    assert!(serialized_layout(&screen).contains("tab name=\"Tab #7\""));

    let tab = screen.tabs.get_mut(&0).unwrap();
    tab.apply_layout_name("Tab #seven".to_owned());
    assert_eq!(tab_name(&screen, 0), "Tab #seven");
}

#[test]
fn with_the_option_off_tabs_are_named_as_before() {
    let mut screen = screen_with_tab();
    screen.set_tab_name_follows_cwd(false);
    show_pane_titles_in_tab_name(&mut screen);
    set_directory(&mut screen, 1, "/work/first");
    set_pane_title(&mut screen, 1, "program title");

    assert_eq!(tab_name(&screen, 0), "Tab #1");
    assert_eq!(bar_names(&mut screen), vec!["program title"]);

    set_mode(&mut screen, InputMode::RenameTab);
    assert_eq!(tab_name(&screen, 0), "Tab #1");
    type_into_name(&mut screen, "\0");
    set_mode(&mut screen, InputMode::Normal);
    assert_eq!(tab_name(&screen, 0), "");
    assert_eq!(bar_names(&mut screen), vec![""]);

    type_into_name(&mut screen, "Tab #1");
    assert_eq!(bar_names(&mut screen), vec!["program title"]);
}

#[test]
fn switching_the_option_takes_effect_on_existing_tabs() {
    let mut screen = screen_with_tab();
    new_tab(&mut screen, 2, 1);
    set_directory(&mut screen, 1, "/work/first");
    set_directory(&mut screen, 2, "/work/second");
    rename_tab(&mut screen, 1, "custom");

    screen.set_tab_name_follows_cwd(false);
    assert_eq!(
        screen.tab_names_in_position_order(),
        vec!["Tab #1", "custom"]
    );
    assert!(screen.set_tab_name_follows_cwd(true));
    assert_eq!(
        screen.tab_names_in_position_order(),
        vec!["first", "custom"]
    );

    screen.set_tab_name_follows_cwd(false);
    new_tab(&mut screen, 3, 2);
    set_directory(&mut screen, 3, "/work/third");
    assert_eq!(tab_name(&screen, 2), "Tab #3");
    screen.set_tab_name_follows_cwd(true);
    assert_eq!(tab_name(&screen, 2), "third");
}

fn tab_names_reported_to(
    server_instructions: &Arc<Mutex<Vec<ServerInstruction>>>,
) -> Option<Vec<String>> {
    server_instructions
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|instruction| match instruction {
            ServerInstruction::Log(names, ..) => Some(names.clone()),
            _ => None,
        })
}

#[test]
fn only_default_names_that_come_with_a_layout_are_treated_as_unnamed() {
    let mut mock_screen = MockScreen::new(size());
    let client_id = mock_screen.main_client_id;
    let screen_thread = mock_screen.run(None, vec![]);
    let received_server_instructions = Arc::new(Mutex::new(vec![]));
    let server_receiver = mock_screen.server_receiver.take().unwrap();
    let server_thread = log_actions_in_thread!(
        received_server_instructions,
        ServerInstruction::KillSession,
        server_receiver
    );

    let new_tabs = [(Some(TiledPaneLayout::default()), 2), (None, 3)];
    for (tab_id, (layout, pid)) in (1..).zip(new_tabs) {
        let _ = mock_screen.to_screen.send(ScreenInstruction::NewTab(
            None,
            None,
            layout,
            vec![],
            Some("Tab #7".to_owned()),
            (Some(vec![]), Some(vec![])),
            None,
            false,
            true,
            (client_id, false),
            None,
        ));
        let _ = mock_screen.to_screen.send(ScreenInstruction::ApplyLayout(
            TiledPaneLayout::default(),
            vec![],
            vec![(pid, None)],
            vec![],
            HashMap::new(),
            tab_id,
            true,
            (client_id, false),
            None,
            None,
        ));
        let _ = mock_screen
            .to_screen
            .send(ScreenInstruction::UpdatePaneDirectory(
                PaneId::Terminal(pid),
                Some(PathBuf::from("/work/from-pty")),
            ));
    }
    let _ = mock_screen
        .to_screen
        .send(ScreenInstruction::QueryTabNames(client_id, None));
    std::thread::sleep(std::time::Duration::from_millis(200));

    mock_screen.teardown(vec![server_thread, screen_thread]);
    assert_eq!(
        tab_names_reported_to(&received_server_instructions),
        Some(vec![
            "Tab #1".to_owned(),
            "from-pty".to_owned(),
            "Tab #7".to_owned()
        ])
    );
}
