use super::*;
use crate::screen::hidden_bars::is_mode_hints_run;
use crate::tab::{PopupBehavior, PopupPlacement};

type PluginReceiver = Receiver<(PluginInstruction, ErrorContext)>;

struct HintsRequest {
    client_id: ClientId,
    tab_id: usize,
    run_plugin_or_alias: RunPluginOrAlias,
    placement: PopupPlacement,
    behavior: PopupBehavior,
    size: Size,
}

#[derive(Default)]
struct PluginTraffic {
    requests: Vec<HintsRequest>,
    unloaded: Vec<u32>,
}

fn traffic(plugin_receiver: &PluginReceiver) -> PluginTraffic {
    let mut traffic = PluginTraffic::default();
    for (instruction, _) in plugin_receiver.try_iter() {
        match instruction {
            PluginInstruction::LoadPopup {
                run_plugin_or_alias,
                tab_id,
                client_id,
                placement,
                behavior,
                size,
                ..
            } if is_mode_hints_run(&Some(Run::Plugin(run_plugin_or_alias.clone()))) => {
                traffic.requests.push(HintsRequest {
                    client_id,
                    tab_id,
                    run_plugin_or_alias,
                    placement,
                    behavior,
                    size,
                })
            },
            PluginInstruction::Unload(plugin_id) => traffic.unloaded.push(plugin_id),
            _ => {},
        }
    }
    traffic
}

fn requesting_clients(plugin_receiver: &PluginReceiver) -> Vec<ClientId> {
    traffic(plugin_receiver)
        .requests
        .iter()
        .map(|request| request.client_id)
        .collect()
}

fn finish_loading(screen: &mut Screen, plugin_id: u32, request: &HintsRequest) {
    screen
        .add_popup(
            plugin_id,
            request.client_id,
            request.tab_id,
            request.run_plugin_or_alias.clone(),
            request.placement,
            request.behavior,
            request.size.cols,
            request.size.rows,
            None,
        )
        .expect("TEST");
}

fn open_hints(screen: &Screen, client_id: ClientId) -> Vec<u32> {
    screen
        .get_active_tab(client_id)
        .expect("TEST")
        .popup_plugin_ids_for_client(client_id)
}

fn enter(screen: &mut Screen, client_id: ClientId, mode: InputMode) {
    screen.change_mode(mode, None, client_id).expect("TEST");
}

fn press_and_load(
    screen: &mut Screen,
    plugin_receiver: &PluginReceiver,
    client_id: ClientId,
    plugin_id: u32,
) {
    screen.toggle_mode_hints(client_id);
    let requests = traffic(plugin_receiver).requests;
    assert_eq!(requests.len(), 1);
    finish_loading(screen, plugin_id, &requests[0]);
    assert_eq!(open_hints(screen, client_id), [plugin_id]);
}

fn screen_with_a_hidden_status_bar() -> (Screen, PluginReceiver) {
    let size = Size {
        cols: 121,
        rows: 20,
    };
    let mut screen = create_new_screen(size, true, true);
    let (to_plugin, plugin_receiver): ChannelWithContext<PluginInstruction> = channels::unbounded();
    screen
        .bus
        .senders
        .replace_to_plugin(SenderWithContext::new(to_plugin));
    let layout = Layout::from_kdl(
        r#"
        layout {
            pane
            pane size=1 borderless=true {
                plugin location="zellij:status-bar"
            }
        }
        "#,
        None,
        None,
        None,
    )
    .expect("TEST");
    let (tiled_layout, floating_layout) = layout.template.expect("TEST");
    let status_bar =
        RunPluginOrAlias::from_url("zellij:status-bar", &None, None, None).expect("TEST");
    screen
        .new_tab(0, (vec![], vec![]), None, Some(1))
        .expect("TEST");
    screen
        .apply_layout(
            tiled_layout,
            floating_layout,
            vec![(1, None)],
            vec![],
            HashMap::from([(status_bar, vec![100])]),
            0,
            true,
            (1, false),
            None,
        )
        .expect("TEST");
    screen.hide_bars(&[], 1);
    assert!(screen.get_active_tab(1).expect("TEST").has_hidden_bar());
    traffic(&plugin_receiver);
    (screen, plugin_receiver)
}

#[test]
fn pressing_the_toggle_opens_the_hints_and_pressing_it_again_closes_them() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    enter(&mut screen, 1, InputMode::Pane);
    assert_eq!(requesting_clients(&plugin_receiver), Vec::<ClientId>::new());

    press_and_load(&mut screen, &plugin_receiver, 1, 10);
    screen.toggle_mode_hints(1);

    assert_eq!(open_hints(&screen, 1), Vec::<u32>::new());
    let after = traffic(&plugin_receiver);
    assert_eq!(after.unloaded, [10]);
    assert!(after.requests.is_empty());
}

#[test]
fn returning_to_the_base_mode_closes_the_hints_and_forgets_the_choice() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    enter(&mut screen, 1, InputMode::Pane);
    press_and_load(&mut screen, &plugin_receiver, 1, 10);

    enter(&mut screen, 1, InputMode::Normal);

    assert_eq!(open_hints(&screen, 1), Vec::<u32>::new());
    assert!(screen.mode_hints_overrides.is_empty());
    assert_eq!(traffic(&plugin_receiver).unloaded, [10]);
    enter(&mut screen, 1, InputMode::Pane);
    assert_eq!(requesting_clients(&plugin_receiver), Vec::<ClientId>::new());
}

#[test]
fn switching_to_another_mode_keeps_the_hints_open() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    enter(&mut screen, 1, InputMode::Pane);
    press_and_load(&mut screen, &plugin_receiver, 1, 10);

    for mode in [InputMode::Tab, InputMode::Scroll, InputMode::Session] {
        enter(&mut screen, 1, mode);
        assert_eq!(open_hints(&screen, 1), [10], "{mode:?}");
    }

    let after = traffic(&plugin_receiver);
    assert!(after.requests.is_empty());
    assert!(after.unloaded.is_empty());
}

#[test]
fn each_client_toggles_only_its_own_hints() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    screen.add_client(2, false).expect("TEST");
    enter(&mut screen, 1, InputMode::Pane);
    enter(&mut screen, 2, InputMode::Pane);
    press_and_load(&mut screen, &plugin_receiver, 1, 10);
    assert_eq!(open_hints(&screen, 2), Vec::<u32>::new());

    press_and_load(&mut screen, &plugin_receiver, 2, 11);
    screen.toggle_mode_hints(1);

    assert_eq!(open_hints(&screen, 1), Vec::<u32>::new());
    assert_eq!(open_hints(&screen, 2), [11]);
    assert_eq!(traffic(&plugin_receiver).unloaded, [10]);
    enter(&mut screen, 1, InputMode::Normal);
    assert_eq!(open_hints(&screen, 2), [11]);
}

#[test]
fn hints_shown_for_a_hidden_bar_stay_closed_until_the_base_mode() {
    let (mut screen, plugin_receiver) = screen_with_a_hidden_status_bar();
    enter(&mut screen, 1, InputMode::Pane);
    let requests = traffic(&plugin_receiver).requests;
    assert_eq!(requests.len(), 1);
    finish_loading(&mut screen, 10, &requests[0]);

    screen.toggle_mode_hints(1);
    assert_eq!(open_hints(&screen, 1), Vec::<u32>::new());
    enter(&mut screen, 1, InputMode::Tab);
    assert_eq!(requesting_clients(&plugin_receiver), Vec::<ClientId>::new());

    enter(&mut screen, 1, InputMode::Normal);
    enter(&mut screen, 1, InputMode::Pane);
    assert_eq!(requesting_clients(&plugin_receiver), [1]);
}

#[test]
fn the_toggle_opens_the_hints_while_automatic_hints_are_turned_off() {
    let (mut screen, plugin_receiver) = screen_with_a_hidden_status_bar();
    screen.mode_hints_when_bars_hidden = false;
    enter(&mut screen, 1, InputMode::Pane);
    assert_eq!(requesting_clients(&plugin_receiver), Vec::<ClientId>::new());

    press_and_load(&mut screen, &plugin_receiver, 1, 10);
}

#[test]
fn pressing_the_toggle_in_the_base_or_prompt_mode_does_nothing() {
    for (mode, base_mode) in [
        (InputMode::Normal, InputMode::Normal),
        (InputMode::Locked, InputMode::Locked),
        (InputMode::Prompt, InputMode::Normal),
    ] {
        let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
        screen.change_mode(mode, Some(base_mode), 1).expect("TEST");

        screen.toggle_mode_hints(1);

        assert!(screen.mode_hints_overrides.is_empty(), "{mode:?}");
        screen
            .change_mode(InputMode::Pane, Some(base_mode), 1)
            .expect("TEST");
        assert_eq!(
            requesting_clients(&plugin_receiver),
            Vec::<ClientId>::new(),
            "{mode:?}"
        );
    }
}

#[test]
fn normal_mode_has_hints_when_the_base_mode_is_locked() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    screen
        .change_mode(InputMode::Normal, Some(InputMode::Locked), 1)
        .expect("TEST");

    press_and_load(&mut screen, &plugin_receiver, 1, 10);
}

#[test]
fn pressing_repeatedly_while_the_hints_load_leaves_a_single_popup() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    enter(&mut screen, 1, InputMode::Pane);

    screen.toggle_mode_hints(1);
    screen.toggle_mode_hints(1);
    screen.toggle_mode_hints(1);
    let requests = traffic(&plugin_receiver).requests;
    assert_eq!(requests.len(), 2);
    finish_loading(&mut screen, 20, &requests[0]);
    finish_loading(&mut screen, 21, &requests[1]);

    assert_eq!(open_hints(&screen, 1), [20]);
    assert_eq!(traffic(&plugin_receiver).unloaded, [21]);
}

#[test]
fn hints_turned_off_while_loading_never_open() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    enter(&mut screen, 1, InputMode::Pane);

    screen.toggle_mode_hints(1);
    screen.toggle_mode_hints(1);
    let requests = traffic(&plugin_receiver).requests;
    assert_eq!(requests.len(), 1);
    finish_loading(&mut screen, 20, &requests[0]);

    assert_eq!(open_hints(&screen, 1), Vec::<u32>::new());
    assert_eq!(traffic(&plugin_receiver).unloaded, [20]);
    assert!(screen.mode_hints_requested.is_empty());
}

#[test]
fn hints_that_were_dismissed_open_again_with_a_single_press() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    enter(&mut screen, 1, InputMode::Pane);
    press_and_load(&mut screen, &plugin_receiver, 1, 10);
    assert!(screen.dismiss_info_popups(1));
    assert_eq!(open_hints(&screen, 1), Vec::<u32>::new());
    traffic(&plugin_receiver);

    press_and_load(&mut screen, &plugin_receiver, 1, 11);
}

#[test]
fn a_disconnecting_client_forgets_its_choice() {
    let (mut screen, plugin_receiver) = screen_capturing_plugin_instructions();
    enter(&mut screen, 1, InputMode::Pane);
    press_and_load(&mut screen, &plugin_receiver, 1, 10);

    screen.remove_client(1).expect("TEST");

    assert!(screen.mode_hints_overrides.is_empty());
}

#[test]
fn the_toggle_action_reaches_the_screen() {
    let size = Size { cols: 80, rows: 20 };
    let client_id = 1;
    let mut mock_screen = MockScreen::new(size);
    let session_metadata = mock_screen.clone_session_metadata();
    let plugin_receiver = mock_screen.plugin_receiver.take().expect("TEST");
    let screen_thread = mock_screen.run(Some(TiledPaneLayout::default()), vec![]);
    let _ = mock_screen.to_screen.send(ScreenInstruction::ChangeMode(
        InputMode::Pane,
        None,
        client_id,
        None,
    ));

    route_action(
        Action::ToggleModeHints,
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
    let requesting = requesting_clients(&plugin_receiver);

    mock_screen.teardown(vec![screen_thread]);
    assert_eq!(requesting, [client_id]);
}
