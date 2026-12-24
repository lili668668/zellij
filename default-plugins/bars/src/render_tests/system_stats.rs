use super::fixtures::*;
use super::harness::{Bar, CLIENT};
use crate::status_bar::system_stats::{Item, ITEM_CONTEXT_KEY, ROUND_CONTEXT_KEY};
use crate::timers::TimerOwner;
use std::collections::BTreeMap;
use zellij_tile::prelude::*;

const STATS_BAR: [(&str, &str); 2] = [("role", "status-bar"), ("stats_dir", "/scripts")];
const PMSET_AC: &str = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged; 0:00 remaining present: true\n";
const PMSET_BATTERY: &str = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t87%; discharging; 4:10 remaining present: true\n";
const READINGS: &str = " c: 91% m: 78% d: 102G b: 100% AC";

fn scene(mode: InputMode, prefix_pending: bool) -> Scene {
    Scene::default().with(|s| {
        s.mode = mode;
        s.prefix_pending = prefix_pending;
    })
}

fn stats_bar(scene: Scene) -> Bar {
    Bar::new(&STATS_BAR, scene)
}

fn result(bar: &Bar, item: Item, exit_code: i32, stdout: &str) -> Event {
    let round = bar.pending_stats_round().expect("a round is pending");
    Event::RunCommandResult(
        Some(exit_code),
        stdout.as_bytes().to_vec(),
        vec![],
        BTreeMap::from([
            (ITEM_CONTEXT_KEY.to_owned(), item.name().to_owned()),
            (ROUND_CONTEXT_KEY.to_owned(), round.to_string()),
        ]),
    )
}

fn answer(bar: &mut Bar, item: Item, stdout: &str) -> RenderResponse {
    let event = result(bar, item, 0, stdout);
    bar.send(event)
}

fn answer_all(bar: &mut Bar, pmset: &str) {
    answer(bar, Item::Cpu, "91\n");
    answer(bar, Item::Memory, "78\n");
    answer(bar, Item::Disk, "102G\n");
    answer(bar, Item::Battery, pmset);
}

fn filled(scene: Scene) -> Bar {
    let mut bar = stats_bar(scene);
    answer_all(&mut bar, PMSET_AC);
    bar
}

fn row(bar: &mut Bar, cols: usize) -> String {
    bar.text_rows(1, cols).remove(0).trim_end().to_owned()
}

#[test]
fn the_readings_take_the_place_of_the_key_hints() {
    for mode in [InputMode::Normal, InputMode::Locked] {
        let mut bar = filled(scene(mode, false));
        let expected = match mode {
            InputMode::Locked => format!(" LOCK{}", READINGS),
            _ => READINGS.to_owned(),
        };
        assert_eq!(row(&mut bar, 200), expected);
        bar.raw(1, 200);
        assert_eq!(bar.column_map(), "click regions\n\n");
    }
}

#[test]
fn the_lock_label_stands_out_from_the_readings() {
    let mut bar = filled(scene(InputMode::Locked, false));
    insta::assert_snapshot!(bar.screen(1, 60));
}

#[test]
fn hints_return_while_a_key_is_awaited_and_in_other_modes() {
    let pending = ALL_MODES
        .into_iter()
        .map(|mode| (mode, true))
        .chain(ALL_MODES.into_iter().map(|mode| (mode, false)))
        .filter(|(mode, prefix_pending)| {
            *prefix_pending || !matches!(mode, InputMode::Normal | InputMode::Locked)
        });
    for (mode, prefix_pending) in pending {
        let mut with_stats = filled(scene(mode, prefix_pending));
        let mut without = Bar::status_bar(scene(mode, prefix_pending));
        assert_eq!(
            with_stats.screen_and_columns(1, 200),
            without.screen_and_columns(1, 200),
            "{:?} {}",
            mode,
            prefix_pending
        );
    }
}

#[test]
fn awaiting_the_key_after_the_prefix_switches_between_readings_and_hints() {
    let mut bar = filled(scene(InputMode::Normal, false));
    assert_eq!(row(&mut bar, 200), READINGS);
    bar.send(Event::ModeUpdate(
        scene(InputMode::Normal, true).mode_info(),
    ));
    assert!(row(&mut bar, 200).contains("PANE"));
    bar.send(Event::ModeUpdate(
        scene(InputMode::Normal, false).mode_info(),
    ));
    assert_eq!(row(&mut bar, 200), READINGS);
}

#[test]
fn a_reading_not_had_is_shown_as_dashes() {
    let mut bar = stats_bar(Scene::default());
    assert_eq!(row(&mut bar, 200), " c: -- m: -- d: -- b: --");
    let failed = result(&bar, Item::Cpu, 1, "91\n");
    bar.send(failed);
    answer(&mut bar, Item::Memory, "lots\n");
    answer(&mut bar, Item::Disk, "\u{1b}[31m1G\n");
    answer(&mut bar, Item::Battery, "");
    assert_eq!(row(&mut bar, 200), " c: -- m: -- d: -- b: --");
}

#[test]
fn the_battery_names_its_power_source_and_is_left_out_without_one() {
    let mut on_battery = stats_bar(Scene::default());
    answer_all(&mut on_battery, PMSET_BATTERY);
    assert_eq!(
        row(&mut on_battery, 200),
        " c: 91% m: 78% d: 102G b: 87% BAT"
    );
    let mut desktop = stats_bar(Scene::default());
    answer_all(&mut desktop, "Now drawing from 'AC Power'\n");
    assert_eq!(row(&mut desktop, 200), " c: 91% m: 78% d: 102G");
}

#[test]
fn no_width_is_overrun_and_readings_are_left_out_whole() {
    let mut bar = filled(scene(InputMode::Locked, false));
    let full = format!(" LOCK{}", READINGS);
    let cuts = [" LOCK", " c: 91%", " m: 78%", " d: 102G", " b: 100% AC"];
    for cols in 1..=60 {
        let mut expected = String::new();
        for cut in cuts {
            if expected.len() + cut.len() > cols {
                break;
            }
            expected.push_str(cut);
        }
        assert!(full.starts_with(&expected));
        assert_eq!(row(&mut bar, cols), expected, "width {}", cols);
    }
}

fn watched_pane() -> Event {
    let mut pane = PaneInfo {
        id: 1,
        is_focused: true,
        ..Default::default()
    };
    pane.attention.watched = true;
    Event::PaneUpdate(PaneManifest {
        panes: std::collections::HashMap::from([(0, vec![pane])]),
    })
}

#[test]
fn passing_notes_are_shown_beside_the_readings() {
    let mut bar = filled(Scene::default());
    bar.send(watched_pane());
    let line = row(&mut bar, 120);
    assert!(line.starts_with(READINGS), "{}", line);
    assert!(line.ends_with("watching this pane"), "{}", line);
    assert_eq!(row(&mut bar, 40), READINGS);
}

#[test]
fn the_copied_message_and_nested_session_hints_still_take_the_whole_line() {
    let mut bar = filled(Scene::default());
    bar.send(Event::CopyToClipboard(CopyDestination::System));
    assert!(row(&mut bar, 200).starts_with("Text copied"));
    bar.send(Event::InputReceived);
    assert_eq!(row(&mut bar, 200), READINGS);
    bar.send(Event::SystemClipboardFailure);
    assert!(row(&mut bar, 200).contains("clipboard"));
    for nested in [
        Scene::default().with(|s| s.session_dimmed = true),
        Scene::default().with(|s| s.session_ascended = true),
    ] {
        assert_eq!(
            row(&mut filled(nested.clone()), 200),
            row(&mut Bar::status_bar(nested), 200)
        );
    }
}

#[test]
fn only_a_changed_reading_redraws_and_only_the_slots_showing_it() {
    let mut bar = stats_bar(Scene::default());
    bar.add_slot(2, &[("role", "tab-bar")]);
    bar.add_slot(3, &[("role", "status-bar")]);
    assert_eq!(
        answer(&mut bar, Item::Cpu, "91\n"),
        RenderResponse::Slots(vec![1])
    );
    assert_eq!(answer(&mut bar, Item::Memory, ""), RenderResponse::Nothing);
}

#[test]
fn slots_and_clients_share_one_round_and_one_timer() {
    let mut bar = stats_bar(Scene::default());
    assert_eq!(bar.pending_stats_round(), Some(1));
    bar.add_slot(2, &STATS_BAR);
    bar.connect(CLIENT);
    bar.connect(CLIENT + 1);
    assert_eq!(bar.pending_stats_round(), Some(1));
    assert_eq!(bar.pending_timers(TimerOwner::SystemStats), 1);
    answer_all(&mut bar, PMSET_AC);
    bar.broadcast(Event::Timer(5.0));
    assert_eq!(bar.pending_stats_round(), Some(2));
    assert_eq!(bar.pending_timers(TimerOwner::SystemStats), 1);
}

#[test]
fn polling_stops_while_detached_and_resumes_on_attach() {
    let mut bar = filled(Scene::default());
    bar.disconnect(CLIENT);
    bar.broadcast(Event::Timer(5.0));
    assert_eq!(bar.pending_stats_round(), None);
    assert_eq!(bar.pending_timers(TimerOwner::SystemStats), 0);
    bar.connect(CLIENT);
    assert_eq!(bar.pending_stats_round(), Some(2));
    assert_eq!(bar.pending_timers(TimerOwner::SystemStats), 1);
}

#[test]
fn a_result_for_a_client_that_left_brings_no_client_back() {
    let mut bar = stats_bar(Scene::default());
    let late = result(&bar, Item::Cpu, 0, "91\n");
    bar.disconnect(CLIENT);
    bar.send(late);
    bar.connect(CLIENT + 1);
    assert_eq!(bar.status_bar_clients(), vec![CLIENT + 1]);
}

#[test]
fn a_client_connected_before_the_first_slot_is_polled_for() {
    let mut bar = Bar::without_slots(Scene::default());
    bar.connect(CLIENT);
    assert_eq!(bar.pending_stats_round(), None);
    bar.add_slot(1, &STATS_BAR);
    assert_eq!(bar.pending_stats_round(), Some(1));
    assert_eq!(bar.pending_timers(TimerOwner::SystemStats), 1);
}

#[test]
fn nothing_is_polled_without_a_directory_or_for_a_classic_bar() {
    for configuration in [
        vec![("role", "status-bar")],
        vec![("role", "status-bar"), ("stats_dir", "")],
        vec![
            ("role", "status-bar"),
            ("classic", "true"),
            ("stats_dir", "/scripts"),
        ],
        vec![("role", "compact-bar"), ("stats_dir", "/scripts")],
        vec![("role", "tab-bar"), ("stats_dir", "/scripts")],
    ] {
        let bar = Bar::new(&configuration, Scene::default());
        assert_eq!(bar.pending_stats_round(), None, "{:?}", configuration);
        assert_eq!(bar.pending_timers(TimerOwner::SystemStats), 0);
    }
}

#[test]
fn a_classic_bar_and_a_bar_on_two_rows_are_unchanged() {
    let classic = [
        ("role", "status-bar"),
        ("classic", "true"),
        ("stats_dir", "/scripts"),
    ];
    let mut with_stats = Bar::new(&classic, Scene::default());
    let mut without = Bar::classic_status_bar(Scene::default());
    assert_eq!(with_stats.screen(2, 200), without.screen(2, 200));
    let mut with_stats = filled(Scene::default());
    let mut without = Bar::status_bar(Scene::default());
    assert_eq!(with_stats.screen(2, 200), without.screen(2, 200));
}
