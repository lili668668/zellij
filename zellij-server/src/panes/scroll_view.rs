use crate::panes::grapheme_join;
use crate::panes::grid::{Grid, Row};
use crate::panes::labeled_jump::{JumpCharacter, JumpRow, LabeledJump, VisibleArea};
use crate::panes::terminal_character::TerminalCharacter;
use crate::ClientId;
use zellij_utils::data::{ScrollCursorMotion, ScrollSelectionKind};
use zellij_utils::position::Position;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollPendingKey {
    Yank,
    ScrollbackTop,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ScrollYank {
    AwaitingSecondKey,
    Selection(String),
    Line(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScrollPosition {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Copy)]
enum DesiredColumn {
    At(usize),
    LineEnd,
}

#[derive(Clone, Copy)]
struct Unit {
    column: usize,
    width: usize,
    first_cell: usize,
    end_cell: usize,
    character: char,
    is_blank: bool,
}

struct ActiveJump {
    client_id: ClientId,
    jump: LabeledJump,
    top_line: usize,
    cursor: ScrollPosition,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharacterClass {
    Blank,
    Punctuation,
    Word,
    Cjk,
}

#[derive(Clone, Copy)]
enum WordSize {
    Short,
    Long,
}

struct WordUnit {
    position: ScrollPosition,
    class: CharacterClass,
}

pub struct ScrollView {
    grid: Grid,
    cursor: ScrollPosition,
    desired_column: DesiredColumn,
    selection: Option<(ScrollSelectionKind, ScrollPosition)>,
    pending_key: Option<ScrollPendingKey>,
    mouse_press: Option<Position>,
    rows_below_terminal_cursor: usize,
    is_active: bool,
    active_jump: Option<ActiveJump>,
}

impl ScrollView {
    pub fn new(live_grid: &Grid) -> Self {
        let grid = live_grid.frozen_copy();
        let (cursor_x, cursor_y) = grid.cursor_cell();
        let mut view = ScrollView {
            grid,
            cursor: ScrollPosition { line: 0, column: 0 },
            desired_column: DesiredColumn::At(0),
            selection: None,
            pending_key: None,
            mouse_press: None,
            rows_below_terminal_cursor: 0,
            is_active: true,
            active_jump: None,
        };
        let line_count = view.line_count();
        let terminal_cursor_line = if view.grid.lines_below.is_empty() {
            view.top_line() + cursor_y
        } else {
            line_count.saturating_sub(view.grid.height) + cursor_y
        }
        .min(line_count.saturating_sub(1));
        view.rows_below_terminal_cursor = line_count.saturating_sub(1 + terminal_cursor_line);
        let top = view.top_line();
        let initial_position = if (top..top + view.grid.height).contains(&terminal_cursor_line) {
            let column = cursor_x.min(view.grid.width.saturating_sub(1));
            ScrollPosition {
                line: terminal_cursor_line,
                column: view.unit_start(terminal_cursor_line, column),
            }
        } else {
            ScrollPosition {
                line: (top + view.grid.height.saturating_sub(1)).min(view.bottom_line()),
                column: 0,
            }
        };
        view.move_to(initial_position);
        view
    }
    pub fn grid(&self) -> &Grid {
        &self.grid
    }
    pub fn grid_mut(&mut self) -> &mut Grid {
        &mut self.grid
    }
    pub fn is_scrolled(&self) -> bool {
        !self.grid.lines_below.is_empty()
    }
    pub fn is_active(&self) -> bool {
        self.is_active
    }
    pub fn activate(&mut self) {
        self.is_active = true;
    }
    pub fn deactivate(&mut self) {
        self.cancel_jump();
        self.end_selection();
        self.pending_key = None;
        self.is_active = false;
    }
    pub fn cursor(&self) -> ScrollPosition {
        self.cursor
    }
    pub fn pending_key(&self) -> Option<ScrollPendingKey> {
        self.pending_key
    }
    pub fn cancel_pending_key_unless(&mut self, key: Option<ScrollPendingKey>) {
        if self.pending_key != key {
            self.pending_key = None;
        }
    }
    pub fn cursor_coordinates(&self) -> Option<(usize, usize)> {
        if !self.is_active {
            return None;
        }
        let row = self.cursor.line.checked_sub(self.top_line())?;
        (row < self.grid.height).then(|| {
            (
                self.cursor.column.min(self.grid.width.saturating_sub(1)),
                row,
            )
        })
    }
    pub fn character_under_cursor(&self) -> Option<TerminalCharacter> {
        let row = self.row(self.cursor.line)?;
        let mut end_column = 0;
        row.columns
            .iter()
            .find(|character| {
                end_column += character.width();
                end_column > self.cursor.column
            })
            .cloned()
    }

    pub fn move_cursor(&mut self, motion: ScrollCursorMotion) {
        if motion == ScrollCursorMotion::ScrollbackTopOnDoublePress
            && self.pending_key != Some(ScrollPendingKey::ScrollbackTop)
        {
            self.pending_key = Some(ScrollPendingKey::ScrollbackTop);
            return;
        }
        self.pending_key = None;
        self.drop_highlight_outside_selection();
        let top = self.top_line();
        let last_screen_row = self.grid.height.saturating_sub(1);
        match motion {
            ScrollCursorMotion::Left => self.move_left(),
            ScrollCursorMotion::Right => self.move_right(),
            ScrollCursorMotion::Up => self.move_vertically(self.cursor.line.saturating_sub(1)),
            ScrollCursorMotion::Down => self.move_vertically(self.cursor.line + 1),
            ScrollCursorMotion::NextWordStart => {
                self.move_to(self.next_word_start(WordSize::Short))
            },
            ScrollCursorMotion::PreviousWordStart => {
                self.move_to(self.previous_word_start(WordSize::Short))
            },
            ScrollCursorMotion::NextWordEnd => self.move_to(self.next_word_end(WordSize::Short)),
            ScrollCursorMotion::NextLongWordStart => {
                self.move_to(self.next_word_start(WordSize::Long))
            },
            ScrollCursorMotion::PreviousLongWordStart => {
                self.move_to(self.previous_word_start(WordSize::Long))
            },
            ScrollCursorMotion::NextLongWordEnd => self.move_to(self.next_word_end(WordSize::Long)),
            ScrollCursorMotion::LineStart => self.move_to(self.line_start()),
            ScrollCursorMotion::FirstNonBlank => self.move_to(self.first_non_blank()),
            ScrollCursorMotion::LineEnd => {
                self.move_to(self.line_end());
                self.desired_column = DesiredColumn::LineEnd;
            },
            ScrollCursorMotion::ScrollbackTop | ScrollCursorMotion::ScrollbackTopOnDoublePress => {
                self.go_to_line(0)
            },
            ScrollCursorMotion::ScrollbackBottom => self.go_to_line(self.last_content_line()),
            ScrollCursorMotion::ViewportTop => self.go_to_line(top.min(self.bottom_line())),
            ScrollCursorMotion::ViewportMiddle => {
                self.go_to_line((top + last_screen_row / 2).min(self.bottom_line()))
            },
            ScrollCursorMotion::ViewportBottom => {
                self.go_to_line((top + last_screen_row).min(self.bottom_line()))
            },
        }
        self.reveal_cursor();
        self.refresh_highlight();
    }
    pub fn keep_cursor_in_view(&mut self) {
        let top = self.top_line();
        let lowest_visible_line = (top + self.grid.height.saturating_sub(1))
            .min(self.bottom_line())
            .max(top);
        let line = self.cursor.line.clamp(top, lowest_visible_line);
        if line != self.cursor.line {
            self.go_to_line(line);
        }
        self.refresh_highlight();
    }
    pub fn page_up(&mut self, rows: usize) {
        self.scroll_page(rows, Grid::move_viewport_up, 0);
    }
    pub fn page_down(&mut self, rows: usize) {
        let bottom_line = self.bottom_line();
        self.scroll_page(rows, Grid::move_viewport_down, bottom_line);
    }
    pub fn scroll_to_previous_prompt(&mut self) {
        if self.grid.scroll_to_previous_prompt() {
            self.drop_highlight_outside_selection();
            self.move_to(ScrollPosition {
                line: self.top_line(),
                column: 0,
            });
            self.refresh_highlight();
        }
    }
    pub fn scroll_to_next_prompt(&mut self) {
        let Some(prompt_row) = self.grid.next_prompt_line() else {
            return;
        };
        let prompt_line = self.top_line() + prompt_row;
        if self.grid.scroll_to_next_prompt() {
            self.drop_highlight_outside_selection();
            self.move_to(ScrollPosition {
                line: prompt_line.min(self.bottom_line()),
                column: 0,
            });
            self.refresh_highlight();
        }
    }
    pub fn move_cursor_to_search_result(&mut self) {
        let Some(active_result) = self.grid.search_results.active else {
            self.keep_cursor_in_view();
            return;
        };
        self.drop_highlight_outside_selection();
        let line = (self.top_line() as isize + active_result.start.line.0).max(0) as usize;
        self.move_to(ScrollPosition {
            line: line.min(self.line_count().saturating_sub(1)),
            column: active_result.start.column.0,
        });
        self.reveal_cursor();
        self.refresh_highlight();
    }

    pub fn start_jump(&mut self, client_id: ClientId) {
        self.pending_key = None;
        self.active_jump = Some(ActiveJump {
            client_id,
            jump: LabeledJump::default(),
            top_line: self.top_line(),
            cursor: self.cursor,
        });
        self.refresh_jump();
    }
    pub fn jump_client(&self) -> Option<ClientId> {
        self.active_jump
            .as_ref()
            .map(|active_jump| active_jump.client_id)
    }
    pub fn jump(&self) -> Option<&LabeledJump> {
        self.active_jump
            .as_ref()
            .map(|active_jump| &active_jump.jump)
    }
    pub fn view_moved_under_jump(&self) -> bool {
        self.active_jump.as_ref().is_some_and(|active_jump| {
            active_jump.top_line != self.top_line() || active_jump.cursor != self.cursor
        })
    }
    pub fn cancel_jump(&mut self) -> bool {
        let was_jumping = self.active_jump.take().is_some();
        if was_jumping {
            self.grid.set_jump_targets(None);
        }
        was_jumping
    }
    pub fn enter_jump_text(&mut self, text: &str) {
        let Some(active_jump) = self.active_jump.as_mut() else {
            return;
        };
        let mut characters = text.chars();
        let label = match (characters.next(), characters.next()) {
            (Some(label), None) => active_jump.jump.target_for_label(label),
            _ => None,
        };
        match label {
            Some(target) => {
                self.cancel_jump();
                self.pending_key = None;
                self.drop_highlight_outside_selection();
                self.move_to(ScrollPosition {
                    line: target.line,
                    column: target.column,
                });
                self.refresh_highlight();
            },
            None => {
                active_jump.jump.push_text(text);
                self.refresh_jump();
            },
        }
    }
    pub fn erase_jump_query(&mut self) {
        let Some(active_jump) = self.active_jump.as_mut() else {
            return;
        };
        if active_jump.jump.pop_character() {
            self.refresh_jump();
        } else {
            self.cancel_jump();
        }
    }
    fn refresh_jump(&mut self) {
        let Some(mut active_jump) = self.active_jump.take() else {
            return;
        };
        let top = self.top_line();
        let area = VisibleArea {
            lines: top..top + self.grid.height,
            columns: self.grid.width,
        };
        let rows = self.jump_rows(&area, active_jump.jump.query_length());
        active_jump
            .jump
            .refresh(&rows, &area, (self.cursor.line, self.cursor.column));
        active_jump.top_line = top;
        active_jump.cursor = self.cursor;
        self.grid
            .set_jump_targets(Some(active_jump.jump.targets().to_vec()));
        self.active_jump = Some(active_jump);
    }
    fn jump_rows(&self, area: &VisibleArea, query_length: usize) -> Vec<JumpRow> {
        let mut rows = vec![];
        let mut characters_past_visible_area = 0;
        for line in area.lines.start..self.line_count() {
            let Some(row) = self.row(line) else {
                break;
            };
            let is_past_visible_area = !area.lines.contains(&line);
            if is_past_visible_area
                && (row.is_canonical || characters_past_visible_area >= query_length)
            {
                break;
            }
            let jump_row = self.jump_row(line, row);
            if is_past_visible_area {
                characters_past_visible_area += jump_row.characters.len();
            }
            rows.push(jump_row);
        }
        rows
    }
    fn jump_row(&self, line: usize, row: &Row) -> JumpRow {
        let mut units = row_units(row);
        if !self.is_continued(line) {
            let content_length = units
                .iter()
                .rposition(|unit| !unit.is_blank)
                .map_or(0, |index| index + 1);
            units.truncate(content_length);
        }
        let mut characters = vec![];
        let mut text = String::new();
        for unit in units {
            text.clear();
            for cell in &row.columns[unit.first_cell..unit.end_cell] {
                cell.push_text_to(&mut text);
            }
            if text.is_empty() {
                text.push(unit.character);
            }
            characters.extend(
                text.chars()
                    .enumerate()
                    .map(|(index, character)| JumpCharacter {
                        character,
                        column: unit.column,
                        width: unit.width,
                        starts_unit: index == 0,
                    }),
            );
        }
        JumpRow {
            line,
            continues_previous_row: !row.is_canonical,
            characters,
        }
    }

    pub fn has_highlight(&self) -> bool {
        self.selection.is_some() || !self.grid.selection.is_empty()
    }
    pub fn toggle_selection(&mut self, kind: ScrollSelectionKind) {
        self.pending_key = None;
        self.selection = match self.selection {
            Some((current_kind, _)) if current_kind == kind => None,
            Some((_, anchor)) => Some((kind, anchor)),
            None => Some((kind, self.cursor)),
        };
        self.grid.highlight_range(None);
        self.refresh_highlight();
    }
    pub fn end_selection(&mut self) {
        self.selection = None;
        self.mouse_press = None;
        self.grid.highlight_range(None);
    }
    pub fn cancel_highlight(&mut self) -> bool {
        self.pending_key = None;
        if !self.has_highlight() {
            return false;
        }
        self.end_selection();
        true
    }
    pub fn selection_kind(&self) -> Option<ScrollSelectionKind> {
        self.selection.map(|(kind, _anchor)| kind)
    }
    pub fn keep_grid_highlight_only(&mut self) {
        self.selection = None;
        self.mouse_press = None;
    }
    pub fn selected_text(&self) -> Option<String> {
        let text = self.grid.get_selected_text();
        match self.selection_kind() {
            Some(ScrollSelectionKind::Line) if self.mouse_press.is_none() => {
                Some(format!("{}\n", text.unwrap_or_default()))
            },
            _ => text.filter(|text| !text.is_empty()),
        }
    }
    pub fn mouse_selected_text(&self) -> Option<String> {
        if self.selection.is_some() {
            return None;
        }
        self.grid.get_selected_text()
    }
    pub fn yank(&mut self) -> ScrollYank {
        if self.has_highlight() {
            let text = self.selected_text().unwrap_or_default();
            let selection_start = self.selected_range().map(|(start, _end)| start);
            self.end_selection();
            self.pending_key = None;
            if let Some(selection_start) = selection_start {
                self.move_to(selection_start);
                self.reveal_cursor();
            }
            return ScrollYank::Selection(text);
        }
        if self.pending_key.take() != Some(ScrollPendingKey::Yank) {
            self.pending_key = Some(ScrollPendingKey::Yank);
            return ScrollYank::AwaitingSecondKey;
        }
        let (start, end) = self.logical_lines_range(self.cursor.line, self.cursor.line);
        let (start, end) = (self.viewport_position(start), self.viewport_position(end));
        let text = format!(
            "{}\n",
            self.grid.text_in_range(start, end).unwrap_or_default()
        );
        self.grid.set_command_output_flash(start, end);
        ScrollYank::Line(text)
    }

    pub fn mouse_press(&mut self, position: &Position) {
        self.pending_key = None;
        self.grid.start_selection(position);
        if self.grid.selection.is_empty() {
            self.mouse_press = Some(*position);
        } else {
            self.selection = None;
            self.mouse_press = None;
        }
    }
    pub fn mouse_drag(&mut self, position: &Position) {
        if self.mouse_press.is_some_and(|press| press != *position) {
            self.mouse_press = None;
            self.selection = None;
        }
    }
    pub fn mouse_release(&mut self, position: &Position) {
        self.grid.end_selection(position);
        if self.mouse_press.take().is_some() {
            if self.grid.selection.is_empty() {
                self.move_to_clicked_position(position);
            } else {
                self.selection = None;
            }
        }
        self.keep_cursor_in_view();
    }

    pub fn resize(&mut self, rows: usize, columns: usize) {
        if rows == 0 || columns == 0 || (rows == self.grid.height && columns == self.grid.width) {
            return;
        }
        let screen_row = self.cursor.line.saturating_sub(self.top_line());
        self.end_selection();
        self.grid.change_size(rows, columns);
        self.grid.normalize_frozen_rows();
        let line = (self.top_line() + screen_row.min(rows - 1)).min(self.bottom_line());
        let column = self.cursor.column.min(self.max_column(line));
        self.move_to(ScrollPosition {
            line,
            column: self.unit_start(line, column),
        });
        if let Some(active_jump) = self.active_jump.as_mut() {
            active_jump.jump.forget_labels();
            self.refresh_jump();
        }
    }

    fn top_line(&self) -> usize {
        self.grid.lines_above.len()
    }
    fn line_count(&self) -> usize {
        self.grid.lines_above.len() + self.grid.viewport.len() + self.grid.lines_below.len()
    }
    fn row(&self, line: usize) -> Option<&Row> {
        let lines_above = self.grid.lines_above.len();
        let lines_above_and_viewport = lines_above + self.grid.viewport.len();
        if line < lines_above {
            self.grid.lines_above.get(line)
        } else if line < lines_above_and_viewport {
            self.grid.viewport.get(line - lines_above)
        } else {
            self.grid.lines_below.get(line - lines_above_and_viewport)
        }
    }
    fn units(&self, line: usize) -> Vec<Unit> {
        self.row(line).map(row_units).unwrap_or_default()
    }
    fn is_continued(&self, line: usize) -> bool {
        self.row(line + 1).is_some_and(|row| !row.is_canonical)
    }
    fn logical_line_start(&self, mut line: usize) -> usize {
        while line > 0 && self.row(line).is_some_and(|row| !row.is_canonical) {
            line -= 1;
        }
        line
    }
    fn logical_line_end(&self, mut line: usize) -> usize {
        while self.is_continued(line) {
            line += 1;
        }
        line
    }
    fn logical_lines_range(
        &self,
        first_line: usize,
        last_line: usize,
    ) -> (ScrollPosition, ScrollPosition) {
        let start_line = self.logical_line_start(first_line);
        let end_line = self.logical_line_end(last_line);
        let end_column = self
            .row(end_line)
            .map(|row| row.width())
            .unwrap_or(0)
            .max(self.grid.width);
        (
            ScrollPosition {
                line: start_line,
                column: 0,
            },
            ScrollPosition {
                line: end_line,
                column: end_column,
            },
        )
    }
    fn last_content_line(&self) -> usize {
        (0..self.line_count())
            .rev()
            .find(|line| {
                self.row(*line)
                    .is_some_and(|row| row.columns.iter().any(|cell| !is_blank(cell)))
            })
            .unwrap_or(0)
    }
    fn bottom_line(&self) -> usize {
        let last_line = self.line_count().saturating_sub(1);
        let last_reachable_line =
            self.top_line() + self.grid.lines_below.len() + self.grid.height.saturating_sub(1);
        let terminal_cursor_line = last_line.saturating_sub(self.rows_below_terminal_cursor);
        self.last_content_line()
            .max(terminal_cursor_line)
            .min(last_reachable_line)
            .min(last_line)
    }
    fn max_column(&self, line: usize) -> usize {
        let units = self.units(line);
        let last_unit = if self.is_continued(line) {
            units.last()
        } else {
            units.iter().rev().find(|unit| !unit.is_blank)
        };
        last_unit.map(|unit| unit.column).unwrap_or(0)
    }
    fn unit_start(&self, line: usize, column: usize) -> usize {
        self.units(line)
            .iter()
            .find(|unit| unit.column <= column && column < unit.column + unit.width)
            .map(|unit| unit.column)
            .unwrap_or(column)
    }
    fn viewport_position(&self, position: ScrollPosition) -> Position {
        let line = position.line as isize - self.top_line() as isize;
        Position::new(line as i32, position.column.min(u16::MAX as usize) as u16)
    }

    fn move_to(&mut self, position: ScrollPosition) {
        self.cursor = position;
        self.desired_column = DesiredColumn::At(position.column);
    }
    fn go_to_line(&mut self, line: usize) {
        let max_column = self.max_column(line);
        let column = match self.desired_column {
            DesiredColumn::LineEnd => max_column,
            DesiredColumn::At(column) => self.unit_start(line, column.min(max_column)),
        };
        self.cursor = ScrollPosition { line, column };
    }
    fn move_vertically(&mut self, target_line: usize) {
        let target_line = target_line.min(self.bottom_line());
        if target_line != self.cursor.line {
            self.go_to_line(target_line);
        }
    }
    fn move_left(&mut self) {
        let line = self.cursor.line;
        let column = self
            .units(line)
            .iter()
            .rev()
            .find(|unit| unit.column < self.cursor.column)
            .map(|unit| unit.column.min(self.max_column(line)))
            .unwrap_or(self.cursor.column);
        self.move_to(ScrollPosition { line, column });
    }
    fn move_right(&mut self) {
        let line = self.cursor.line;
        let max_column = self.max_column(line);
        let column = self
            .units(line)
            .iter()
            .find(|unit| unit.column > self.cursor.column && unit.column <= max_column)
            .map(|unit| unit.column)
            .unwrap_or(self.cursor.column);
        self.move_to(ScrollPosition { line, column });
    }
    fn move_to_clicked_position(&mut self, position: &Position) {
        let row = (position.line.0.max(0) as usize).min(self.grid.height.saturating_sub(1));
        let line = (self.top_line() + row).min(self.bottom_line());
        let column = position.column.0.min(self.max_column(line));
        self.move_to(ScrollPosition {
            line,
            column: self.unit_start(line, column),
        });
    }
    fn scroll_page(&mut self, rows: usize, scroll: fn(&mut Grid, usize), line_when_stuck: usize) {
        if rows == 0 {
            return;
        }
        self.drop_highlight_outside_selection();
        let previous_top = self.top_line();
        let screen_row = self
            .cursor
            .line
            .saturating_sub(previous_top)
            .min(self.grid.height.saturating_sub(1));
        scroll(&mut self.grid, rows);
        let top = self.top_line();
        let line = if top == previous_top {
            line_when_stuck
        } else {
            (top + screen_row).min(self.bottom_line())
        };
        self.go_to_line(line);
        self.reveal_cursor();
        self.refresh_highlight();
    }
    fn reveal_cursor(&mut self) {
        let top = self.top_line();
        let height = self.grid.height;
        if self.cursor.line < top {
            self.grid.move_viewport_up(top - self.cursor.line);
        } else if self.cursor.line >= top + height {
            self.grid
                .move_viewport_down(self.cursor.line + 1 - top - height);
        }
    }

    fn selected_range(&self) -> Option<(ScrollPosition, ScrollPosition)> {
        let (kind, anchor) = self.selection?;
        let (first, last) = (anchor.min(self.cursor), anchor.max(self.cursor));
        match kind {
            ScrollSelectionKind::Character => {
                let width = self
                    .units(last.line)
                    .iter()
                    .find(|unit| unit.column == last.column)
                    .map(|unit| unit.width)
                    .unwrap_or(1);
                Some((
                    first,
                    ScrollPosition {
                        line: last.line,
                        column: last.column + width,
                    },
                ))
            },
            ScrollSelectionKind::Line => Some(self.logical_lines_range(first.line, last.line)),
        }
    }
    fn refresh_highlight(&mut self) {
        if self.mouse_press.is_some() {
            return;
        }
        if let Some((start, end)) = self.selected_range() {
            let range = (self.viewport_position(start), self.viewport_position(end));
            self.grid.highlight_range(Some(range));
        }
    }
    fn drop_highlight_outside_selection(&mut self) {
        if self.selection.is_none() {
            self.grid.highlight_range(None);
        }
    }

    fn word_units(&self, line_start: usize, size: WordSize) -> Vec<WordUnit> {
        let mut word_units = vec![];
        let mut content_length = 0;
        for line in line_start..=self.logical_line_end(line_start) {
            for unit in self.units(line) {
                word_units.push(WordUnit {
                    position: ScrollPosition {
                        line,
                        column: unit.column,
                    },
                    class: self.character_class(&unit, size),
                });
                if !unit.is_blank {
                    content_length = word_units.len();
                }
            }
        }
        word_units.truncate(content_length);
        word_units
    }
    fn character_class(&self, unit: &Unit, size: WordSize) -> CharacterClass {
        if unit.is_blank {
            return CharacterClass::Blank;
        }
        match size {
            WordSize::Long if self.grid.is_long_word_boundary(unit.character) => {
                CharacterClass::Blank
            },
            WordSize::Long => CharacterClass::Word,
            WordSize::Short if is_cjk(unit.character) => CharacterClass::Cjk,
            WordSize::Short if unit.character.is_alphanumeric() || unit.character == '_' => {
                CharacterClass::Word
            },
            WordSize::Short => CharacterClass::Punctuation,
        }
    }
    fn next_word_start(&self, size: WordSize) -> ScrollPosition {
        let bottom_line = self.bottom_line();
        let mut line_start = self.logical_line_start(self.cursor.line);
        let mut units = self.word_units(line_start, size);
        let mut index = units
            .iter()
            .position(|unit| unit.position >= self.cursor)
            .unwrap_or(units.len());
        if let Some(class) = units
            .get(index)
            .map(|unit| unit.class)
            .filter(|class| *class != CharacterClass::Blank)
        {
            while units.get(index).is_some_and(|unit| unit.class == class) {
                index += 1;
            }
        }
        let mut last_position = units.last().map(|unit| unit.position);
        loop {
            while units
                .get(index)
                .is_some_and(|unit| unit.class == CharacterClass::Blank)
            {
                index += 1;
            }
            if let Some(unit) = units.get(index) {
                return unit.position;
            }
            line_start = self.logical_line_end(line_start) + 1;
            if line_start > bottom_line {
                return last_position
                    .filter(|position| *position > self.cursor)
                    .unwrap_or(self.cursor);
            }
            units = self.word_units(line_start, size);
            index = 0;
            if units.is_empty() {
                return ScrollPosition {
                    line: line_start,
                    column: 0,
                };
            }
            last_position = units.last().map(|unit| unit.position);
        }
    }
    fn previous_word_start(&self, size: WordSize) -> ScrollPosition {
        let mut line_start = self.logical_line_start(self.cursor.line);
        let mut units = self.word_units(line_start, size);
        let mut index = units
            .iter()
            .position(|unit| unit.position >= self.cursor)
            .unwrap_or(units.len());
        loop {
            if index == 0 {
                if line_start == 0 {
                    return ScrollPosition { line: 0, column: 0 };
                }
                line_start = self.logical_line_start(line_start - 1);
                units = self.word_units(line_start, size);
                if units.is_empty() {
                    return ScrollPosition {
                        line: line_start,
                        column: 0,
                    };
                }
                index = units.len();
            }
            index -= 1;
            if units[index].class != CharacterClass::Blank {
                break;
            }
        }
        let class = units[index].class;
        while index > 0 && units[index - 1].class == class {
            index -= 1;
        }
        units[index].position
    }
    fn next_word_end(&self, size: WordSize) -> ScrollPosition {
        let bottom_line = self.bottom_line();
        let mut line_start = self.logical_line_start(self.cursor.line);
        let mut units = self.word_units(line_start, size);
        let mut index = units
            .iter()
            .position(|unit| unit.position > self.cursor)
            .unwrap_or(units.len());
        loop {
            match units.get(index) {
                Some(unit) if unit.class == CharacterClass::Blank => index += 1,
                Some(_) => break,
                None => {
                    line_start = self.logical_line_end(line_start) + 1;
                    if line_start > bottom_line {
                        return self.cursor;
                    }
                    units = self.word_units(line_start, size);
                    index = 0;
                },
            }
        }
        let class = units[index].class;
        while units.get(index + 1).is_some_and(|unit| unit.class == class) {
            index += 1;
        }
        units[index].position
    }
    fn line_start(&self) -> ScrollPosition {
        ScrollPosition {
            line: self.logical_line_start(self.cursor.line),
            column: 0,
        }
    }
    fn first_non_blank(&self) -> ScrollPosition {
        let line_start = self.line_start();
        self.word_units(line_start.line, WordSize::Short)
            .iter()
            .find(|unit| unit.class != CharacterClass::Blank)
            .map(|unit| unit.position)
            .unwrap_or(line_start)
    }
    fn line_end(&self) -> ScrollPosition {
        let line_start = self.line_start();
        self.word_units(line_start.line, WordSize::Short)
            .last()
            .map(|unit| unit.position)
            .unwrap_or(line_start)
    }
}

fn is_blank(cell: &TerminalCharacter) -> bool {
    cell.character.is_whitespace() && !cell.has_attached()
}

fn row_units(row: &Row) -> Vec<Unit> {
    let cells = &row.columns;
    let mut units = Vec::with_capacity(cells.len());
    let mut index = 0;
    let mut column = 0;
    while index < cells.len() {
        let end = if row.may_have_groups {
            grapheme_join::group_end(cells, index, |_, _| true)
        } else {
            index + 1
        };
        let width = cells[index..end].iter().map(|cell| cell.width()).sum();
        if width > 0 {
            units.push(Unit {
                column,
                width,
                first_cell: index,
                end_cell: end,
                character: cells[index].character,
                is_blank: is_blank(&cells[index]),
            });
        }
        column += width;
        index = end;
    }
    units.extend((column..row.width()).map(|column| Unit {
        column,
        width: 1,
        first_cell: cells.len(),
        end_cell: cells.len(),
        character: ' ',
        is_blank: true,
    }));
    units
}

fn is_cjk(character: char) -> bool {
    matches!(
        u32::from(character),
        0x1100..=0x11FF
            | 0x3005..=0x3007
            | 0x3040..=0x309F
            | 0x30A1..=0x30FA
            | 0x30FC..=0x30FF
            | 0x3105..=0x318F
            | 0x31F0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFF66..=0xFF9F
            | 0x20000..=0x3FFFF
    )
}

#[cfg(test)]
#[path = "./unit/scroll_view_tests.rs"]
mod scroll_view_tests;
