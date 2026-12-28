use super::fixtures::*;
use super::harness::{Bar, Report};
use crate::mode_hints::{wanted_size, ViewportSize};
use insta::assert_snapshot;
use zellij_tile::prelude::*;

fn wanted_screen(scene: Scene) -> String {
    let viewport = scene
        .tabs
        .iter()
        .find(|tab| tab.active)
        .map(|tab| ViewportSize {
            rows: tab.viewport_rows,
            cols: tab.viewport_columns,
        });
    let (cols, rows) = wanted_size(&scene.mode_info(), viewport);
    Bar::mode_hints(scene).screen(rows, cols)
}

#[test]
fn mode_hints_in_every_mode() {
    let mut report = Report::new();
    for (theme, preset) in [
        (Theme::Rgb, Preset::Default),
        (Theme::EightBit, Preset::UnlockFirst),
    ] {
        for mode in ALL_MODES {
            let scene = Scene::default().with(|s| {
                s.theme = theme;
                s.preset = preset;
                s.mode = mode;
                if preset == Preset::UnlockFirst {
                    s.base_mode = Some(InputMode::Locked);
                }
            });
            report.add(
                &format!("{:?}, {:?}, {:?}", theme, preset, mode),
                wanted_screen(scene),
            );
        }
    }
    for (title, viewport_rows, viewport_columns) in [
        ("two columns", 16, 160),
        ("two columns truncated", 10, 160),
        ("one column truncated", 14, 60),
        ("room for one entry", 3, 60),
    ] {
        let scene = Scene::default().with(|s| {
            s.mode = InputMode::Scroll;
            s.active_tab_mut().viewport_rows = viewport_rows;
            s.active_tab_mut().viewport_columns = viewport_columns;
        });
        report.add(title, wanted_screen(scene));
    }
    let mut bar = Bar::mode_hints(Scene::default().with(|s| s.mode = InputMode::Pane));
    report.add("too small for content", bar.screen(2, 4));
    report.add("narrow", bar.screen(6, 10));
    assert_snapshot!(report.finish());
}
