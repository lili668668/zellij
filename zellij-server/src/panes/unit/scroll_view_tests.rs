use super::{ScrollPendingKey, ScrollPosition, ScrollView, ScrollYank};
use crate::panes::grid::Row;
use crate::panes::kitty_graphics::KittyImageStore;
use crate::panes::sixel::SixelImageStore;
use crate::panes::{LinkHandler, TerminalPane};
use crate::tab::Pane;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use zellij_utils::data::{Palette, ScrollCursorMotion, ScrollSelectionKind, Style};
use zellij_utils::pane_size::{PaneGeom, SizeInPixels};
use zellij_utils::position::Position;

use ScrollCursorMotion::*;
use ScrollSelectionKind::{Character, Line};

fn geom(rows: usize, columns: usize) -> PaneGeom {
    let mut geom = PaneGeom::default();
    geom.rows.set_inner(rows);
    geom.cols.set_inner(columns);
    geom
}

fn pane_with_image_store(
    rows: usize,
    columns: usize,
    kitty_image_store: Rc<RefCell<KittyImageStore>>,
) -> TerminalPane {
    TerminalPane::new(
        1,
        geom(rows, columns),
        Style::default(),
        0,
        String::new(),
        Rc::new(RefCell::new(LinkHandler::new())),
        Rc::new(RefCell::new(Some(SizeInPixels {
            width: 8,
            height: 16,
        }))),
        Rc::new(RefCell::new(SixelImageStore::default())),
        kitty_image_store,
        Rc::new(RefCell::new(Palette::default())),
        Rc::new(RefCell::new(HashMap::new())),
        None,
        None,
        false,
        true,
        true,
        true,
        false,
        None,
    )
}

fn pane_with_output(rows: usize, columns: usize, output: &str) -> TerminalPane {
    let mut pane = pane_with_image_store(
        rows,
        columns,
        Rc::new(RefCell::new(KittyImageStore::default())),
    );
    write(&mut pane, output);
    pane
}

fn write(pane: &mut TerminalPane, output: &str) {
    pane.handle_pty_bytes(output.as_bytes().to_vec());
}

fn frozen_pane(rows: usize, columns: usize, output: &str) -> TerminalPane {
    let mut pane = pane_with_output(rows, columns, output);
    pane.create_scroll_view();
    pane
}

fn numbered_lines(count: usize) -> String {
    (0..count)
        .map(|number| format!("line {number}"))
        .collect::<Vec<_>>()
        .join("\r\n")
}

fn view(pane: &mut TerminalPane) -> &mut ScrollView {
    pane.scroll_view_mut().unwrap()
}

fn cursor(pane: &mut TerminalPane) -> (usize, usize) {
    let ScrollPosition { line, column } = view(pane).cursor();
    (line, column)
}

fn move_cursor(pane: &mut TerminalPane, motion: ScrollCursorMotion) -> (usize, usize) {
    view(pane).move_cursor(motion);
    cursor(pane)
}

fn positions(
    pane: &mut TerminalPane,
    motion: ScrollCursorMotion,
    count: usize,
) -> Vec<(usize, usize)> {
    (0..count).map(|_| move_cursor(pane, motion)).collect()
}

fn go_to_first_cell(pane: &mut TerminalPane) {
    move_cursor(pane, ScrollbackTop);
    move_cursor(pane, LineStart);
}

fn selected_text(pane: &mut TerminalPane) -> Option<String> {
    view(pane).selected_text()
}

fn row_texts<'a>(rows: impl Iterator<Item = &'a Row>) -> Vec<String> {
    rows.map(|row| {
        row.columns
            .iter()
            .map(|character| character.character)
            .collect::<String>()
            .trim_end()
            .to_owned()
    })
    .collect()
}

fn live_rows(pane: &TerminalPane) -> Vec<String> {
    row_texts(
        pane.grid
            .lines_above
            .iter()
            .chain(pane.grid.viewport.iter()),
    )
}

fn frozen_rows(pane: &mut TerminalPane) -> Vec<String> {
    let grid = view(pane).grid();
    row_texts(
        grid.lines_above
            .iter()
            .chain(grid.viewport.iter())
            .chain(grid.lines_below.iter()),
    )
}

#[test]
fn horizontal_motions_stay_on_their_row_and_stop_at_the_last_character() {
    let mut pane = frozen_pane(5, 20, "abc   \r\n\r\ndef");
    go_to_first_cell(&mut pane);
    assert_eq!(move_cursor(&mut pane, Left), (0, 0));
    assert_eq!(positions(&mut pane, Right, 3), [(0, 1), (0, 2), (0, 2)]);
    assert_eq!(move_cursor(&mut pane, Down), (1, 0));
    assert_eq!(move_cursor(&mut pane, Right), (1, 0));
}

#[test]
fn vertical_motions_remember_the_column_and_stick_to_line_ends() {
    let mut pane = frozen_pane(8, 20, "abcdefgh\r\nab\r\n\r\nabcdefghij\r\nabc");
    go_to_first_cell(&mut pane);
    positions(&mut pane, Right, 5);
    assert_eq!(positions(&mut pane, Down, 3), [(1, 1), (2, 0), (3, 5)]);
    go_to_first_cell(&mut pane);
    assert_eq!(move_cursor(&mut pane, LineEnd), (0, 7));
    assert_eq!(
        positions(&mut pane, Down, 5),
        [(1, 1), (2, 0), (3, 9), (4, 2), (4, 2)]
    );
    assert_eq!(move_cursor(&mut pane, Up), (3, 9));
}

#[test]
fn wide_characters_and_emoji_are_single_cursor_stops() {
    let mut pane = frozen_pane(5, 20, "中文a😀b");
    go_to_first_cell(&mut pane);
    assert_eq!(
        positions(&mut pane, Right, 4),
        [(0, 2), (0, 4), (0, 5), (0, 7)]
    );
    assert_eq!(positions(&mut pane, Left, 3), [(0, 5), (0, 4), (0, 2)]);
}

#[test]
fn word_motions_separate_words_from_punctuation() {
    let mut pane = frozen_pane(5, 20, "foo.bar  baz");
    go_to_first_cell(&mut pane);
    assert_eq!(
        positions(&mut pane, NextWordStart, 4),
        [(0, 3), (0, 4), (0, 9), (0, 11)]
    );
    assert_eq!(
        positions(&mut pane, PreviousWordStart, 5),
        [(0, 9), (0, 4), (0, 3), (0, 0), (0, 0)]
    );
    assert_eq!(
        positions(&mut pane, NextWordEnd, 4),
        [(0, 2), (0, 3), (0, 6), (0, 11)]
    );
}

#[test]
fn consecutive_cjk_characters_are_one_word() {
    let mut pane = frozen_pane(5, 30, "中文字abc 中");
    go_to_first_cell(&mut pane);
    assert_eq!(positions(&mut pane, NextWordStart, 2), [(0, 6), (0, 10)]);
    go_to_first_cell(&mut pane);
    assert_eq!(
        positions(&mut pane, NextWordEnd, 3),
        [(0, 4), (0, 8), (0, 10)]
    );
}

#[test]
fn word_motions_cross_lines_and_stop_on_empty_lines() {
    let mut pane = frozen_pane(5, 20, "one\r\n\r\ntwo");
    go_to_first_cell(&mut pane);
    assert_eq!(positions(&mut pane, NextWordStart, 2), [(1, 0), (2, 0)]);
    assert_eq!(positions(&mut pane, PreviousWordStart, 2), [(1, 0), (0, 0)]);
    assert_eq!(positions(&mut pane, NextWordEnd, 2), [(0, 2), (2, 2)]);
}

#[test]
fn word_motions_treat_a_wrapped_word_as_one() {
    let mut pane = frozen_pane(5, 10, "abcdefghijklmno next");
    go_to_first_cell(&mut pane);
    assert_eq!(move_cursor(&mut pane, NextWordEnd), (1, 4));
    assert_eq!(move_cursor(&mut pane, PreviousWordStart), (0, 0));
    assert_eq!(move_cursor(&mut pane, NextWordStart), (1, 6));
}

#[test]
fn long_word_motions_only_stop_at_whitespace_and_word_separators() {
    let mut pane = frozen_pane(5, 40, "cat /foo/bar.rs:12 (next)");
    go_to_first_cell(&mut pane);
    assert_eq!(move_cursor(&mut pane, NextLongWordStart), (0, 4));
    assert_eq!(move_cursor(&mut pane, NextLongWordEnd), (0, 17));
    assert_eq!(move_cursor(&mut pane, NextLongWordStart), (0, 20));
    assert_eq!(move_cursor(&mut pane, PreviousLongWordStart), (0, 4));
}

#[test]
fn line_motions_cover_the_whole_wrapped_line() {
    let mut pane = frozen_pane(5, 10, "  abcdefghijklmno");
    assert_eq!(move_cursor(&mut pane, LineStart), (0, 0));
    assert_eq!(move_cursor(&mut pane, FirstNonBlank), (0, 2));
    assert_eq!(move_cursor(&mut pane, LineEnd), (1, 6));
    assert_eq!(move_cursor(&mut pane, LineStart), (0, 0));
}

#[test]
fn scrollback_and_viewport_motions_scroll_only_as_far_as_needed() {
    let mut pane = frozen_pane(10, 20, &numbered_lines(30));
    assert_eq!(cursor(&mut pane).0, 29);
    assert_eq!(move_cursor(&mut pane, ViewportTop).0, 20);
    assert_eq!(move_cursor(&mut pane, ViewportMiddle).0, 24);
    assert_eq!(move_cursor(&mut pane, ViewportBottom).0, 29);
    assert_eq!(move_cursor(&mut pane, ScrollbackTop).0, 0);
    assert!(pane.is_scrolled());
    assert_eq!(view(&mut pane).cursor_coordinates().unwrap().1, 0);
    assert_eq!(move_cursor(&mut pane, ScrollbackBottom).0, 29);
    assert!(!pane.is_scrolled());
    assert_eq!(view(&mut pane).cursor_coordinates().unwrap().1, 9);
    move_cursor(&mut pane, ViewportTop);
    move_cursor(&mut pane, Up);
    assert_eq!(view(&mut pane).cursor_coordinates().unwrap().1, 0);
    assert_eq!(view(&mut pane).grid().lines_below.len(), 1);
}

#[test]
fn going_to_the_top_needs_the_key_twice() {
    let mut pane = frozen_pane(10, 20, &numbered_lines(30));
    assert_eq!(move_cursor(&mut pane, ScrollbackTopOnDoublePress).0, 29);
    view(&mut pane).cancel_pending_key_unless(None);
    assert_eq!(move_cursor(&mut pane, ScrollbackTopOnDoublePress).0, 29);
    view(&mut pane).cancel_pending_key_unless(Some(ScrollPendingKey::ScrollbackTop));
    assert_eq!(move_cursor(&mut pane, ScrollbackTopOnDoublePress).0, 0);
}

#[test]
fn the_cursor_does_not_go_below_the_content() {
    let mut pane = frozen_pane(10, 20, "one\r\ntwo");
    assert_eq!(move_cursor(&mut pane, Down).0, 1);
    assert_eq!(move_cursor(&mut pane, ViewportBottom).0, 1);
    assert_eq!(move_cursor(&mut pane, ScrollbackBottom).0, 1);
}

#[test]
fn paging_keeps_the_cursor_on_its_screen_row() {
    let mut pane = frozen_pane(10, 20, &numbered_lines(30));
    move_cursor(&mut pane, ViewportTop);
    move_cursor(&mut pane, Down);
    pane.page_scroll_up(5, 1);
    assert_eq!(cursor(&mut pane).0, 16);
    pane.page_scroll_down(5, 1);
    assert_eq!(cursor(&mut pane).0, 21);
    pane.page_scroll_down(5, 1);
    assert_eq!(cursor(&mut pane).0, 29);
    pane.page_scroll_up(100, 1);
    pane.page_scroll_up(5, 1);
    assert_eq!(cursor(&mut pane).0, 0);
}

#[test]
fn line_scrolling_carries_the_cursor_and_stops_it_at_the_edge() {
    let mut pane = frozen_pane(10, 20, &numbered_lines(30));
    move_cursor(&mut pane, ViewportMiddle);
    pane.scroll_up(3, 1);
    assert_eq!(cursor(&mut pane).0, 24);
    pane.scroll_up(10, 1);
    assert_eq!(cursor(&mut pane).0, 16);
    pane.scroll_down(10, 1);
    assert_eq!(cursor(&mut pane).0, 17);
}

#[test]
fn a_character_selection_includes_both_ends() {
    let mut pane = frozen_pane(5, 20, "abcdef");
    go_to_first_cell(&mut pane);
    view(&mut pane).toggle_selection(Character);
    assert_eq!(selected_text(&mut pane).as_deref(), Some("a"));
    positions(&mut pane, Right, 2);
    assert_eq!(selected_text(&mut pane).as_deref(), Some("abc"));
}

#[test]
fn a_character_selection_includes_a_whole_wide_character() {
    let mut pane = frozen_pane(5, 20, "a中b");
    go_to_first_cell(&mut pane);
    view(&mut pane).toggle_selection(Character);
    move_cursor(&mut pane, Right);
    assert_eq!(selected_text(&mut pane).as_deref(), Some("a中"));
}

#[test]
fn selections_extend_over_several_screens() {
    let mut pane = frozen_pane(5, 20, &numbered_lines(20));
    move_cursor(&mut pane, LineStart);
    view(&mut pane).toggle_selection(Line);
    move_cursor(&mut pane, ScrollbackTop);
    assert_eq!(
        selected_text(&mut pane).unwrap(),
        format!("{}\n", numbered_lines(20).replace('\r', ""))
    );
    go_to_first_cell(&mut pane);
    view(&mut pane).toggle_selection(Line);
    view(&mut pane).toggle_selection(Line);
    move_cursor(&mut pane, ScrollbackBottom);
    assert_eq!(
        selected_text(&mut pane).unwrap(),
        format!("{}\n", numbered_lines(20).replace('\r', ""))
    );
}

#[test]
fn switching_the_selection_kind_keeps_its_start() {
    let mut pane = frozen_pane(5, 20, "abcdef\r\nghijkl");
    go_to_first_cell(&mut pane);
    move_cursor(&mut pane, Right);
    view(&mut pane).toggle_selection(Character);
    move_cursor(&mut pane, Down);
    assert_eq!(selected_text(&mut pane).as_deref(), Some("bcdef\ngh"));
    view(&mut pane).toggle_selection(Line);
    assert_eq!(view(&mut pane).selection_kind(), Some(Line));
    assert_eq!(
        selected_text(&mut pane).as_deref(),
        Some("abcdef\nghijkl\n")
    );
    view(&mut pane).toggle_selection(Character);
    assert_eq!(selected_text(&mut pane).as_deref(), Some("bcdef\ngh"));
    view(&mut pane).toggle_selection(Character);
    assert_eq!(view(&mut pane).selection_kind(), None);
    assert_eq!(selected_text(&mut pane), None);
}

#[test]
fn a_line_selection_takes_the_whole_wrapped_line() {
    let mut pane = frozen_pane(8, 10, "abcdefghijklmno\r\nsecond");
    go_to_first_cell(&mut pane);
    view(&mut pane).toggle_selection(Line);
    assert_eq!(
        selected_text(&mut pane).as_deref(),
        Some("abcdefghijklmno\n")
    );
    move_cursor(&mut pane, Down);
    assert_eq!(
        selected_text(&mut pane).as_deref(),
        Some("abcdefghijklmno\n")
    );
    move_cursor(&mut pane, Down);
    assert_eq!(
        selected_text(&mut pane).as_deref(),
        Some("abcdefghijklmno\nsecond\n")
    );
}

#[test]
fn yanking_a_selection_returns_to_where_it_started() {
    let mut pane = frozen_pane(5, 20, &numbered_lines(20));
    move_cursor(&mut pane, ScrollbackTop);
    move_cursor(&mut pane, LineStart);
    view(&mut pane).toggle_selection(Character);
    move_cursor(&mut pane, ScrollbackBottom);
    assert!(!pane.is_scrolled());
    assert!(matches!(view(&mut pane).yank(), ScrollYank::Selection(_)));
    assert_eq!(cursor(&mut pane), (0, 0));
    assert!(pane.is_scrolled());
    assert!(!view(&mut pane).has_highlight());
}

#[test]
fn yanking_twice_copies_the_whole_line() {
    let mut pane = frozen_pane(8, 10, "abcdefghijklmno\r\n\r\nlast");
    go_to_first_cell(&mut pane);
    move_cursor(&mut pane, Down);
    assert_eq!(view(&mut pane).yank(), ScrollYank::AwaitingSecondKey);
    assert_eq!(
        view(&mut pane).yank(),
        ScrollYank::Line("abcdefghijklmno\n".to_owned())
    );
    move_cursor(&mut pane, Down);
    view(&mut pane).yank();
    assert_eq!(view(&mut pane).yank(), ScrollYank::Line("\n".to_owned()));
}

#[test]
fn another_key_cancels_a_pending_yank() {
    let mut pane = frozen_pane(5, 20, "abc");
    view(&mut pane).yank();
    view(&mut pane).cancel_pending_key_unless(None);
    assert_eq!(view(&mut pane).yank(), ScrollYank::AwaitingSecondKey);
    view(&mut pane).cancel_pending_key_unless(Some(ScrollPendingKey::Yank));
    assert_eq!(view(&mut pane).yank(), ScrollYank::Line("abc\n".to_owned()));
}

#[test]
fn a_mouse_highlight_is_cancelled_by_moving_the_cursor() {
    let mut pane = frozen_pane(5, 20, "abcdef");
    pane.start_selection(&Position::new(0, 0), 1);
    pane.update_selection(&Position::new(0, 3), 1);
    pane.end_selection(&Position::new(0, 3), 1);
    assert_eq!(selected_text(&mut pane).as_deref(), Some("abc"));
    move_cursor(&mut pane, Left);
    assert!(!view(&mut pane).has_highlight());
}

#[test]
fn a_click_moves_the_cursor() {
    let mut pane = frozen_pane(5, 20, "abcdef\r\nghijkl");
    pane.start_selection(&Position::new(0, 3), 1);
    pane.end_selection(&Position::new(0, 3), 1);
    assert_eq!(cursor(&mut pane), (0, 3));
}

#[test]
fn a_mouse_drag_ends_a_keyboard_selection() {
    let mut pane = frozen_pane(5, 20, "abcdef\r\nghijkl");
    go_to_first_cell(&mut pane);
    view(&mut pane).toggle_selection(Line);
    pane.start_selection(&Position::new(1, 1), 1);
    pane.update_selection(&Position::new(1, 4), 1);
    pane.end_selection(&Position::new(1, 4), 1);
    assert_eq!(view(&mut pane).selection_kind(), None);
    assert_eq!(selected_text(&mut pane).as_deref(), Some("hij"));
}

#[test]
fn output_does_not_reach_the_frozen_copy() {
    let mut pane = frozen_pane(5, 20, &numbered_lines(10));
    let frozen_before = frozen_rows(&mut pane);
    write(&mut pane, "\r\n");
    write(&mut pane, &numbered_lines(7_500));
    assert_eq!(frozen_rows(&mut pane), frozen_before);
    assert!(!pane.is_scrolled());
    pane.discard_scroll_view();
    let live = live_rows(&pane);
    assert_eq!(live.len(), 10 + 7_500);
    assert_eq!(live.last().unwrap(), "line 7499");
    assert!(!pane.is_scrolled());
}

#[test]
fn entering_a_scrolled_pane_freezes_the_position_and_resets_the_live_one() {
    let mut pane = pane_with_output(5, 20, &numbered_lines(20));
    pane.scroll_up(4, 1);
    assert!(pane.create_scroll_view());
    assert!(!pane.is_live_scrolled());
    assert!(pane.is_scrolled());
    assert_eq!(view(&mut pane).grid().lines_below.len(), 4);
    assert_eq!(cursor(&mut pane), (15, 0));
}

#[test]
fn the_alternate_screen_is_frozen_too() {
    let mut pane = pane_with_output(5, 20, "primary\x1b[?1049h\x1b[Halternate");
    pane.create_scroll_view();
    write(&mut pane, "\x1b[?1049l");
    assert_eq!(frozen_rows(&mut pane)[0], "alternate");
    assert_eq!(live_rows(&pane)[0], "primary");
}

#[test]
fn resizing_reflows_the_copy_and_ends_the_selection() {
    let mut pane = frozen_pane(5, 20, "abcdefghijklmnop\r\nshort");
    go_to_first_cell(&mut pane);
    move_cursor(&mut pane, LineEnd);
    view(&mut pane).toggle_selection(Character);
    pane.set_geom(geom(5, 8));
    assert_eq!(view(&mut pane).selection_kind(), None);
    assert!(!view(&mut pane).has_highlight());
    assert_eq!(frozen_rows(&mut pane), ["abcdefgh", "ijklmnop", "short"]);
    assert!(cursor(&mut pane).1 < 8);
}

#[test]
fn searching_moves_the_cursor_to_the_match() {
    let mut pane = frozen_pane(5, 20, &numbered_lines(20));
    pane.update_search_term("line 3");
    pane.search_up();
    assert_eq!(cursor(&mut pane), (3, 0));
    assert!(pane.is_scrolled());
}

#[test]
fn a_released_copy_is_kept_only_while_scrolled_up() {
    let mut pane = frozen_pane(5, 20, &numbered_lines(20));
    move_cursor(&mut pane, ScrollbackTop);
    view(&mut pane).toggle_selection(Line);
    pane.release_scroll_view();
    assert!(!view(&mut pane).is_active());
    assert_eq!(view(&mut pane).selection_kind(), None);
    assert!(pane.is_scrolled());
    pane.scroll_down(100, 1);
    pane.release_scroll_view();
    assert!(pane.scroll_view().is_none());
}

#[test]
fn discarding_the_copy_keeps_the_images_of_the_program() {
    let kitty_image_store = Rc::new(RefCell::new(KittyImageStore::default()));
    let mut pane = pane_with_image_store(5, 20, kitty_image_store.clone());
    write(&mut pane, "\x1b_Ga=T,f=32,s=1,v=1,i=7,q=2;AAAAAA==\x1b\\");
    let placement_refs = || {
        (0..8)
            .filter_map(|id| kitty_image_store.borrow().refcount(id))
            .collect::<Vec<_>>()
    };
    assert_eq!(placement_refs(), [1]);
    pane.create_scroll_view();
    assert_eq!(placement_refs(), [2]);
    pane.discard_scroll_view();
    assert_eq!(placement_refs(), [1]);
}

#[test]
fn the_cursor_shows_even_when_the_program_hides_it() {
    let mut pane = pane_with_output(5, 20, "abc\x1b[?25l");
    assert_eq!(Pane::cursor_coordinates(&pane, None), Some((3, 0, false)));
    pane.create_scroll_view();
    assert_eq!(Pane::cursor_coordinates(&pane, None), Some((3, 0, true)));
    assert_eq!(pane.cursor_shape_csi(), "\u{1b}[2 q");
    pane.discard_scroll_view();
    assert_eq!(Pane::cursor_coordinates(&pane, None), Some((3, 0, false)));
}

const TWO_PROMPTS_AFTER_ECHO: &str = "\x1b]133;A\x07$ \x1b]133;B\x07echo hi\x1b]133;C\x07\r\nhi\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07";

#[test]
fn an_empty_character_selection_has_no_text() {
    let mut pane = frozen_pane(5, 20, "\r\n   ");
    move_cursor(&mut pane, ScrollbackTop);
    view(&mut pane).toggle_selection(Character);
    assert_eq!(selected_text(&mut pane), None);
    view(&mut pane).toggle_selection(Character);
    move_cursor(&mut pane, Down);
    move_cursor(&mut pane, Right);
    view(&mut pane).toggle_selection(Character);
    assert_eq!(view(&mut pane).yank(), ScrollYank::Selection(String::new()));
}

#[test]
fn a_copied_command_output_still_flashes_after_leaving() {
    let mut pane = frozen_pane(10, 30, TWO_PROMPTS_AFTER_ECHO);
    write(
        &mut pane,
        "echo bye\x1b]133;C\x07\r\nbye\r\n\x1b]133;D;0\x07",
    );
    let output = Pane::copy_last_command_output(&mut pane).unwrap();
    assert_eq!(output.trim_end(), "hi");
    pane.discard_scroll_view();
    assert!(pane.grid.clear_command_output_flash());
}

#[test]
fn no_flash_is_left_when_the_program_no_longer_shows_the_output() {
    let mut pane = frozen_pane(10, 30, TWO_PROMPTS_AFTER_ECHO);
    write(&mut pane, "\x1b[H\x1b[2J\x1b[3J");
    assert!(Pane::copy_last_command_output(&mut pane).is_some());
    pane.discard_scroll_view();
    assert!(!pane.grid.clear_command_output_flash());
}
