use super::fixtures::*;
use super::harness::Bar;
use zellij_tile::prelude::*;

const WIDTHS: [usize; 12] = [6, 12, 24, 40, 55, 72, 90, 114, 135, 160, 200, 260];

fn scene(preset: Preset, mode: InputMode, prefix_pending: bool) -> Scene {
    Scene::default().with(|s| {
        s.preset = preset;
        s.mode = mode;
        s.base_mode = Some(match preset {
            Preset::UnlockFirst => InputMode::Locked,
            _ => InputMode::Normal,
        });
        s.prefix_pending = prefix_pending;
    })
}

fn tooltip_scene(preset: Preset, mode: InputMode, prefix_pending: bool) -> Scene {
    scene(preset, mode, prefix_pending).with(|s| {
        s.base_mode = Some(match mode {
            InputMode::Normal => InputMode::Locked,
            _ => InputMode::Normal,
        });
    })
}

fn status_bars() -> [(&'static str, fn(Scene) -> Bar, usize); 2] {
    [
        ("one line", Bar::status_bar, 1),
        ("classic", Bar::classic_status_bar, 2),
    ]
}

fn first_row(bar: &mut Bar, cols: usize) -> String {
    bar.text_rows(1, cols).remove(0)
}

#[test]
fn the_default_preset_names_the_prefix_in_front_of_the_tiles() {
    for (title, status_bar, rows) in status_bars() {
        let row = status_bar(scene(Preset::Default, InputMode::Normal, false))
            .text_rows(rows, 200)
            .remove(0);
        assert!(row.starts_with(" Ctrl a +"), "{}: {}", title, row);
        assert!(row.contains("<g> LOCK"), "{}: {}", title, row);
        assert!(row.contains("<p> PANE"), "{}: {}", title, row);
    }
}

#[test]
fn unlock_first_names_the_prefix_of_the_unlock_key() {
    let locked = scene(Preset::UnlockFirst, InputMode::Locked, false);
    let one_line = first_row(&mut Bar::status_bar(locked.clone()), 200);
    assert!(one_line.contains("Ctrl a + g"), "{}", one_line);
    assert!(one_line.contains("UNLOCK"), "{}", one_line);
    let classic = Bar::classic_status_bar(locked).text_rows(2, 200).remove(0);
    assert!(classic.starts_with(" Ctrl a +"), "{}", classic);
    assert!(classic.contains("<g> "), "{}", classic);
}

#[test]
fn a_mixed_set_of_keys_claims_no_shared_prefix() {
    let normal = scene(Preset::UnlockFirst, InputMode::Normal, false);
    let one_line = first_row(&mut Bar::status_bar(normal.clone()), 260);
    assert!(one_line.contains("Ctrl a + g"), "{}", one_line);
    assert!(one_line.contains("Ctrl a + q"), "{}", one_line);
    assert!(one_line.contains(" p "), "{}", one_line);
    let classic = Bar::classic_status_bar(normal).text_rows(2, 260).remove(0);
    assert!(classic.contains("<Ctrl a> <g> LOCK"), "{}", classic);
    assert!(classic.contains("<p> PANE"), "{}", classic);
}

#[test]
fn awaiting_the_key_after_the_prefix_recolours_it_without_moving_anything() {
    let cases = [
        (Preset::Default, InputMode::Normal),
        (Preset::Default, InputMode::Pane),
        (Preset::Default, InputMode::Locked),
        (Preset::UnlockFirst, InputMode::Locked),
        (Preset::UnlockFirst, InputMode::Normal),
    ];
    for (title, status_bar, rows) in status_bars() {
        for (preset, mode) in cases {
            for simplified_ui in [false, true] {
                let build = |prefix_pending| {
                    status_bar(
                        scene(preset, mode, prefix_pending)
                            .with(|s| s.simplified_ui = simplified_ui),
                    )
                };
                let (mut idle, mut pending) = (build(false), build(true));
                for cols in WIDTHS {
                    let text = idle.text_rows(rows, cols);
                    assert_eq!(text, pending.text_rows(rows, cols));
                    if text[0].contains("Ctrl a") {
                        assert_ne!(
                            idle.screen(rows, cols),
                            pending.screen(rows, cols),
                            "{} {:?} {:?} {}",
                            title,
                            preset,
                            mode,
                            cols
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_narrow_status_bar_still_writes_every_control_key_after_the_prefix() {
    for (title, status_bar, rows) in status_bars() {
        for preset in [Preset::Default, Preset::UnlockFirst] {
            for mode in [InputMode::Normal, InputMode::Locked, InputMode::Pane] {
                let mut bar = status_bar(scene(preset, mode, false));
                for cols in 1..=200 {
                    let row = bar.text_rows(rows, cols).join(" ");
                    assert!(
                        row.match_indices("Ctrl ")
                            .all(|(at, _)| row[at..].starts_with("Ctrl a")
                                || "Ctrl a".starts_with(row[at..].trim_end_matches([' ', '.']))),
                        "{} {:?} {:?} {}: {}",
                        title,
                        preset,
                        mode,
                        cols,
                        row
                    );
                }
            }
        }
    }
}

#[test]
fn the_compact_bar_shows_the_prefix_in_place_of_its_name_while_awaiting_a_key() {
    for preset in [Preset::Default, Preset::UnlockFirst] {
        let mut idle = Bar::compact_bar(scene(preset, InputMode::Normal, false));
        let mut pending = Bar::compact_bar(scene(preset, InputMode::Normal, true));
        for cols in [40, 80, 120, 200] {
            let idle_row = first_row(&mut idle, cols);
            let pending_row = first_row(&mut pending, cols);
            assert!(idle_row.starts_with(" Zellij "), "{}", idle_row);
            assert!(pending_row.starts_with(" Ctrl a "), "{}", pending_row);
            assert_eq!(
                idle_row.strip_prefix(" Zellij "),
                pending_row.strip_prefix(" Ctrl a ")
            );
        }
    }
}

#[test]
fn the_tooltip_indicator_of_the_compact_bar_names_the_pressed_keys() {
    let mut idle =
        Bar::compact_bar_with_tooltip_key(scene(Preset::Default, InputMode::Normal, false));
    let mut pending =
        Bar::compact_bar_with_tooltip_key(scene(Preset::Default, InputMode::Normal, true));
    let idle_row = first_row(&mut idle, 200);
    assert!(idle_row.contains("Ctrl a + y"), "{}", idle_row);
    assert!(idle_row.contains("Tooltip"), "{}", idle_row);
    assert_eq!(
        idle_row.replacen(" Zellij ", " Ctrl a ", 1),
        first_row(&mut pending, 200)
    );
}

#[test]
fn the_tooltip_and_the_mode_hints_recolour_the_prefix_without_moving_anything() {
    let builders: [fn(Scene) -> Bar; 2] = [Bar::compact_tooltip, Bar::mode_hints];
    for build in builders {
        for (preset, mode) in [
            (Preset::Default, InputMode::Normal),
            (Preset::Default, InputMode::Scroll),
            (Preset::UnlockFirst, InputMode::Normal),
            (Preset::UnlockFirst, InputMode::Scroll),
        ] {
            let mut idle = build(tooltip_scene(preset, mode, false));
            let mut pending = build(tooltip_scene(preset, mode, true));
            assert_eq!(idle.text_rows(20, 200), pending.text_rows(20, 200));
            assert!(idle.text_rows(20, 200).join("\n").contains("Ctrl a"));
            assert_ne!(idle.screen(20, 200), pending.screen(20, 200));
        }
    }
    let locked = |prefix_pending| {
        Bar::mode_hints(scene(
            Preset::UnlockFirst,
            InputMode::Locked,
            prefix_pending,
        ))
    };
    assert_eq!(
        locked(false).text_rows(5, 40),
        locked(true).text_rows(5, 40)
    );
    assert_ne!(locked(false).screen(5, 40), locked(true).screen(5, 40));
}

#[test]
fn the_tooltip_writes_a_shared_prefix_once() {
    let mut tooltip =
        Bar::compact_tooltip(tooltip_scene(Preset::Default, InputMode::Normal, false));
    let rows = tooltip.text_rows(3, 200).join("\n");
    assert!(rows.contains("Ctrl a + g"), "{}", rows);
    assert_eq!(rows.matches("Ctrl a").count(), 1, "{}", rows);
}

#[test]
fn a_tooltip_table_writes_the_keys_to_press_one_after_the_other() {
    let mut tooltip =
        Bar::compact_tooltip(tooltip_scene(Preset::Default, InputMode::Scroll, false));
    let rows = tooltip.text_rows(18, 100).join("\n");
    assert!(rows.contains("<Ctrl a> <b>/<Ctrl a> <f>"), "{}", rows);
}

#[test]
fn the_way_into_a_nested_session_is_written_as_the_keys_to_press() {
    let keys = vec![
        KeyWithModifier::new(BareKey::Char('o')).with_ctrl_modifier(),
        KeyWithModifier::new(BareKey::Esc),
    ];
    let nested = Scene::default().with(|s| {
        s.session_dimmed = true;
        s.nested_ascend_keys = keys.clone();
    });
    for (title, status_bar, rows) in status_bars() {
        let row = status_bar(nested.clone()).text_rows(rows, 200).join(" ");
        assert!(row.contains("<Ctrl a> + <o> + <ESC>"), "{}: {}", title, row);
    }
    let row = first_row(&mut Bar::compact_bar(nested), 200);
    assert!(row.contains("<Ctrl a> + <o> + <ESC>"), "{}", row);
}
