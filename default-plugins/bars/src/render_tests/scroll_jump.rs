use super::fixtures::*;
use super::harness::Bar;
use zellij_tile::prelude::*;

const PRESETS: [(Preset, &str); 2] = [(Preset::Default, "s"), (Preset::UnlockFirst, "f")];
const MODES: [InputMode; 2] = [InputMode::Scroll, InputMode::Search];
const SELECTIONS: [Option<ScrollSelectionKind>; 3] = [
    None,
    Some(ScrollSelectionKind::Character),
    Some(ScrollSelectionKind::Line),
];

fn scene(preset: Preset, mode: InputMode, jumping: bool) -> Scene {
    Scene::default().with(|s| {
        s.preset = preset;
        s.mode = mode;
        s.base_mode = Some(match preset {
            Preset::UnlockFirst => InputMode::Locked,
            _ => InputMode::Normal,
        });
        s.scroll_jump_active = jumping;
    })
}

fn one_line(scene: Scene, cols: usize) -> String {
    Bar::status_bar(scene)
        .text_rows(1, cols)
        .remove(0)
        .replace('\u{e0b0}', "")
}

fn classic_rows(scene: Scene, cols: usize) -> Vec<String> {
    Bar::classic_status_bar(scene).text_rows(2, cols)
}

fn compact(scene: Scene) -> String {
    Bar::compact_bar(scene).text_rows(1, 120).remove(0)
}

fn tooltip(scene: Scene) -> Vec<String> {
    Bar::compact_tooltip(scene)
        .text_rows(20, 80)
        .into_iter()
        .map(|row| row.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|row| !row.is_empty())
        .collect()
}

#[test]
fn every_bar_offers_the_jump_key_while_scrolling_and_searching() {
    for (preset, jump_key) in PRESETS {
        for mode in MODES {
            let resting = scene(preset, mode, false);
            let row = one_line(resting.clone(), 220);
            assert!(row.contains(&format!("  {}  Jump ", jump_key)), "{}", row);
            let row = classic_rows(resting.clone(), 220).remove(1);
            assert!(row.contains(&format!("<{}> Jump", jump_key)), "{}", row);
            let entries = tooltip(resting);
            assert!(
                entries.contains(&format!("<{}> - Jump", jump_key)),
                "{:?}",
                entries
            );
        }
    }
}

#[test]
fn a_jump_leaves_only_the_way_to_cancel_it() {
    for (preset, _) in PRESETS {
        for mode in MODES {
            for selection in SELECTIONS {
                let jumping = scene(preset, mode, true).with(|s| s.scroll_selection = selection);
                let row = one_line(jumping.clone(), 220);
                assert!(row.trim_end().ends_with(" JUMP   ESC  Cancel"), "{}", row);
                let row = compact(jumping.clone());
                assert!(row.starts_with(" Zellij (my-session) JUMP "), "{}", row);
                let rows = classic_rows(jumping.clone(), 220);
                assert_eq!(rows[1].trim_end(), " <ESC> Cancel");
                assert_eq!(tooltip(jumping), ["<ESC> - Cancel"]);
            }
        }
    }
}

#[test]
fn a_jump_is_not_announced_outside_the_modes_that_have_a_scroll_cursor() {
    for mode in [InputMode::EnterSearch, InputMode::Normal, InputMode::Pane] {
        let stale = scene(Preset::Default, mode, true);
        let resting = scene(Preset::Default, mode, false);
        assert_eq!(one_line(stale.clone(), 220), one_line(resting.clone(), 220));
        assert_eq!(compact(stale.clone()), compact(resting.clone()));
        assert_eq!(classic_rows(stale, 220), classic_rows(resting, 220));
    }
}

#[test]
fn clicking_the_jump_hint_starts_a_jump() {
    let mut bar = Bar::status_bar(scene(Preset::Default, InputMode::Scroll, false));
    bar.raw(1, 220);
    let clicks = bar.column_map();
    assert!(clicks.contains("[StartScrollJump]"), "{}", clicks);
}

#[test]
fn clicking_the_cancel_hint_of_a_jump_sends_nothing_after_the_press_ended_it() {
    for mode in MODES {
        let mut bar = Bar::status_bar(
            scene(Preset::Default, mode, true)
                .with(|s| s.scroll_selection = Some(ScrollSelectionKind::Character)),
        );
        bar.raw(1, 220);
        let clicks = bar.column_map();
        assert!(!clicks.contains("CancelScrollSelection"), "{}", clicks);

        let mut tooltip = Bar::compact_tooltip(scene(Preset::Default, mode, true));
        tooltip.raw(20, 80);
        let clicks = tooltip.column_map();
        assert!(!clicks.contains("CancelScrollSelection"), "{}", clicks);
    }
}
