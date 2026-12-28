use super::fixtures::*;
use super::harness::Bar;
use zellij_tile::prelude::actions::Action;
use zellij_tile::prelude::*;

const SELECTIONS: [(ScrollSelectionKind, &str); 2] = [
    (ScrollSelectionKind::Character, "VISUAL"),
    (ScrollSelectionKind::Line, "V-LINE"),
];

fn scene(preset: Preset, mode: InputMode, selection: Option<ScrollSelectionKind>) -> Scene {
    Scene::default().with(|s| {
        s.preset = preset;
        s.mode = mode;
        s.base_mode = Some(match preset {
            Preset::UnlockFirst => InputMode::Locked,
            _ => InputMode::Normal,
        });
        s.scroll_selection = selection;
    })
}

fn one_line(scene: Scene, cols: usize) -> String {
    Bar::status_bar(scene)
        .text_rows(1, cols)
        .remove(0)
        .replace('\u{e0b0}', "")
}

fn classic_hints(scene: Scene, cols: usize) -> String {
    Bar::classic_status_bar(scene).text_rows(2, cols).remove(1)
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
fn the_one_line_status_bar_offers_cursor_keys_while_scrolling() {
    for preset in [Preset::Default, Preset::UnlockFirst] {
        let row = one_line(scene(preset, InputMode::Scroll, None), 220);
        let jump_key = match preset {
            Preset::UnlockFirst => "f",
            _ => "s",
        };
        assert!(
            row.contains(&format!(
                " ←↓↑→  Move cursor  v|V  Select  yy  Copy line  {}  Jump  /  Enter search term  \
                 PgDn|PgUp|d|u  Scroll  a  Edit scrollback in default editor ",
                jump_key
            )),
            "{:?}: {}",
            preset,
            row
        );
        assert!(
            !row.contains("VISUAL") && !row.contains("V-LINE"),
            "{}",
            row
        );
    }
}

#[test]
fn the_one_line_status_bar_adds_cursor_keys_to_the_search_hints() {
    let row = one_line(scene(Preset::Default, InputMode::Search, None), 240);
    assert!(
        row.starts_with(
            " SEARCHING   ←↓↑→  Move cursor  v|V  Select  yy  Copy line  s  Jump  PgDn|PgUp  Scroll page "
        ),
        "{}",
        row
    );
    assert!(row.contains(" n  Search down  p  Search up "), "{}", row);
}

#[test]
fn the_one_line_status_bar_names_the_selection_and_how_to_end_it() {
    for preset in [Preset::Default, Preset::UnlockFirst] {
        for mode in [InputMode::Scroll, InputMode::Search] {
            for (kind, label) in SELECTIONS {
                let row = one_line(scene(preset, mode, Some(kind)), 220);
                let expected = format!(
                    " {}   y  Copy  ENTER  Copy and exit  ESC  Cancel selection  ?  More",
                    label
                );
                assert!(row.trim_end().ends_with(&expected), "{:?}: {}", mode, row);
                assert!(!row.contains("SEARCHING"), "{}", row);
            }
        }
    }
    let narrow = one_line(
        scene(
            Preset::Default,
            InputMode::Search,
            Some(ScrollSelectionKind::Line),
        ),
        60,
    );
    assert_eq!(
        narrow.trim_end(),
        " V-LINE   y  Copy  ENTER  Copy & exit  ?  More"
    );
}

#[test]
fn the_compact_bar_replaces_the_mode_with_the_selection() {
    for (mode, resting) in [
        (InputMode::Scroll, " SCROLL "),
        (InputMode::Search, " SEARCH "),
    ] {
        let row = compact(scene(Preset::Default, mode, None));
        assert!(row.starts_with(&format!(" Zellij (my-session){}", resting)));
        for (kind, label) in SELECTIONS {
            let row = compact(scene(Preset::Default, mode, Some(kind)));
            assert!(
                row.starts_with(&format!(" Zellij (my-session) {} ", label)),
                "{}",
                row
            );
            assert!(!row.contains(resting), "{}", row);
        }
    }
}

#[test]
fn the_classic_status_bar_only_changes_its_hints() {
    for mode in [InputMode::Scroll, InputMode::Search] {
        let resting = classic_hints(scene(Preset::Default, mode, None), 220);
        assert!(
            resting.starts_with(" <←↓↑→> Move cursor / <v|V> Select / <yy> Copy line / "),
            "{}",
            resting
        );
        for (kind, label) in SELECTIONS {
            let rows =
                Bar::classic_status_bar(scene(Preset::Default, mode, Some(kind))).text_rows(2, 220);
            assert_eq!(
                rows[1].trim_end(),
                " <y> Copy / <ENTER> Copy and exit / <ESC> Cancel selection / <?> More"
            );
            assert!(!rows.join("").contains(label), "{:?}", rows);
        }
    }
}

#[test]
fn the_classic_status_bar_offers_the_editor_with_both_presets() {
    for preset in [Preset::Default, Preset::UnlockFirst] {
        let row = classic_hints(scene(preset, InputMode::Scroll, None), 220);
        assert!(
            row.contains("<a> Edit scrollback in default editor"),
            "{:?}: {}",
            preset,
            row
        );
    }
}

#[test]
fn the_tooltip_follows_the_selection() {
    let scrolling = tooltip(scene(Preset::Default, InputMode::Scroll, None));
    assert_eq!(
        scrolling[..5],
        [
            "<hjkl>/<←↓↑→> - Move cursor",
            "<v>/<V> - Select",
            "<yy> - Copy line",
            "<s> - Jump",
            "</> - Search",
        ]
    );
    let searching = tooltip(scene(Preset::Default, InputMode::Search, None));
    assert_eq!(
        searching[..3],
        [
            "<hjkl>/<←↓↑→> - Move cursor",
            "<v>/<V> - Select",
            "<yy> - Copy line",
        ]
    );
    for mode in [InputMode::Scroll, InputMode::Search] {
        for (kind, _) in SELECTIONS {
            let selecting = scene(Preset::Default, mode, Some(kind));
            let entries: Vec<String> = Bar::compact_tooltip(selecting)
                .text_rows(40, 80)
                .into_iter()
                .map(|row| row.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|row| !row.is_empty())
                .collect();
            assert_eq!(
                entries[..5],
                [
                    "<y> - Copy",
                    "<ENTER> - Copy and exit",
                    "<ESC> - Cancel selection",
                    "<hjkl>/<←↓↑→> - Move cursor",
                    "<v>/<V> - Select",
                ]
            );
            for listed_once in ["<y>", "<ENTER>", "<ESC>"] {
                assert_eq!(
                    entries
                        .iter()
                        .filter(|entry| entry.contains(listed_once))
                        .count(),
                    1,
                    "{:?}",
                    entries
                );
            }
            assert!(!entries.iter().any(|entry| entry.contains("<yy>")));
            assert_eq!(entries.last().unwrap(), "<Ctrl a> <s> - Back");
        }
    }
}

#[test]
fn a_selection_is_not_announced_while_typing_a_search_term() {
    let typing = |selection| scene(Preset::Default, InputMode::EnterSearch, selection);
    for (kind, _) in SELECTIONS {
        assert_eq!(
            one_line(typing(Some(kind)), 220),
            one_line(typing(None), 220)
        );
        assert_eq!(compact(typing(Some(kind))), compact(typing(None)));
        assert_eq!(
            classic_hints(typing(Some(kind)), 220),
            classic_hints(typing(None), 220)
        );
    }
}

#[test]
fn clicking_the_copy_line_hint_presses_the_key_twice() {
    let mut bar = Bar::status_bar(scene(Preset::Default, InputMode::Scroll, None));
    bar.raw(1, 220);
    let clicks = bar.column_map();
    assert!(
        clicks.contains("[YankScrollSelection, YankScrollSelection]"),
        "{}",
        clicks
    );
    let mut bar = Bar::status_bar(scene(
        Preset::Default,
        InputMode::Scroll,
        Some(ScrollSelectionKind::Character),
    ));
    bar.raw(1, 220);
    let clicks = bar.column_map();
    assert!(clicks.contains("[YankScrollSelection]"), "{}", clicks);
    assert!(
        clicks.contains("[Copy, SwitchToMode { input_mode: Normal }]"),
        "{}",
        clicks
    );
    assert!(clicks.contains("[CancelScrollSelection]"), "{}", clicks);
}

fn rebound(mode: InputMode, selection: Option<ScrollSelectionKind>, keys: KeybindsVec) -> Scene {
    scene(Preset::Default, mode, selection).with(|s| s.keybinds = Some(keys))
}

#[test]
fn the_hints_name_the_keys_the_user_bound() {
    let bound = |mode| {
        vec![(
            mode,
            vec![
                (
                    key("m"),
                    vec![Action::MoveScrollCursor {
                        motion: ScrollCursorMotion::Left,
                    }],
                ),
                (
                    key("t"),
                    vec![Action::ToggleScrollSelection {
                        kind: ScrollSelectionKind::Line,
                    }],
                ),
                (key("Alt c"), vec![Action::YankScrollSelection]),
                (key("z"), vec![Action::CancelScrollSelection]),
                (
                    key("q"),
                    vec![
                        Action::Copy,
                        Action::SwitchToMode {
                            input_mode: InputMode::Normal,
                        },
                    ],
                ),
            ],
        )]
    };
    for mode in [InputMode::Scroll, InputMode::Search] {
        let row = one_line(rebound(mode, None, bound(mode)), 220);
        assert!(
            row.contains(" m  Move cursor  t  Select  Alt c Alt c  Copy line"),
            "{}",
            row
        );
        let row = classic_hints(rebound(mode, None, bound(mode)), 220);
        assert!(
            row.contains("<m> Move cursor / <t> Select / <Alt c Alt c> Copy line"),
            "{}",
            row
        );
        let selecting = rebound(mode, Some(ScrollSelectionKind::Line), bound(mode));
        assert!(one_line(selecting.clone(), 220)
            .contains(" Alt c  Copy  q  Copy and exit  z  Cancel selection"));
        assert_eq!(
            tooltip(selecting),
            [
                "<Alt c> - Copy",
                "<q> - Copy and exit",
                "<z> - Cancel selection",
                "<m> - Move cursor",
                "<t> - Select",
            ]
        );
    }
}

#[test]
fn unbound_actions_leave_no_empty_keys() {
    for mode in [InputMode::Scroll, InputMode::Search] {
        for selection in [None, Some(ScrollSelectionKind::Character)] {
            let scene = rebound(mode, selection, vec![(mode, vec![])]);
            let builders: [(fn(Scene) -> Bar, usize); 4] = [
                (Bar::status_bar, 1),
                (Bar::classic_status_bar, 2),
                (Bar::compact_bar, 1),
                (Bar::compact_tooltip, 10),
            ];
            for (build, rows) in builders {
                let mut bar = build(scene.clone());
                for cols in [1, 6, 12, 40, 80, 220] {
                    let screen = bar.text_rows(rows, cols).join("\n");
                    assert!(!screen.contains("<>"), "{}", screen);
                    assert!(!screen.contains("Copy"), "{}", screen);
                    assert!(!screen.contains("Move cursor"), "{}", screen);
                }
            }
        }
    }
}
