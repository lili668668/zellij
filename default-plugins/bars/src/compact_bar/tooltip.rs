use crate::click_actions::ClickRegion;
use crate::compact_bar::action_types::clipped;
use crate::compact_bar::keybind_utils::{
    is_ribbon_mode, KeybindProcessor, TooltipEntry, TooltipKeyChunk, BACK_DESCRIPTION,
    PRESSED_KEY_SEPARATOR,
};
use crate::painting::highlight_pending_prefix;
use crate::status_bar::is_prefix_pending;
use zellij_tile::graphemes::display_width;
use zellij_tile::prelude::actions::Action;
use zellij_tile::prelude::*;

const COLUMN_GAP: usize = 2;
const NARROWEST_DESCRIPTION: usize = 3;
const HIDE_HINTS_DESCRIPTION: &str = "Hide hints";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableSpace {
    pub entry_rows: usize,
    pub cols: usize,
}

struct TableColumn {
    x: usize,
    rows: Vec<Option<TooltipEntry>>,
    key_width: usize,
    width: usize,
}

impl TableColumn {
    fn new(x: usize, rows: Vec<Option<TooltipEntry>>, more_label: &str) -> Self {
        let mut key_width = 1;
        let mut description_width = 1;
        for entry in rows.iter().flatten() {
            key_width = key_width.max(display_width(&entry.key_text()));
            description_width =
                description_width.max(display_width(&format!("- {}", entry.description)));
        }
        let mut width = key_width + 1 + description_width;
        if rows.iter().any(Option::is_none) {
            width = width.max(display_width(more_label));
        }
        TableColumn {
            x,
            rows,
            key_width,
            width,
        }
    }
}

struct TableLayout {
    columns: Vec<TableColumn>,
    more_label: String,
}

impl TableLayout {
    fn fit(entries: Vec<TooltipEntry>, space: TableSpace) -> Self {
        if entries.len() > space.entry_rows {
            let two_columns = Self::arrange(entries.clone(), space.entry_rows, 2);
            if two_columns.width() <= space.cols {
                return two_columns;
            }
        }
        let mut one_column = Self::arrange(entries, space.entry_rows, 1);
        if one_column.width() > space.cols {
            one_column.clip(space.cols);
        }
        one_column
    }

    fn arrange(mut entries: Vec<TooltipEntry>, entry_rows: usize, column_count: usize) -> Self {
        let capacity = entry_rows.saturating_mul(column_count);
        let mut more_label = String::new();
        let rows: Vec<Option<TooltipEntry>> = if entries.len() <= capacity {
            entries.into_iter().map(Some).collect()
        } else {
            let back = if entries
                .last()
                .is_some_and(|entry| entry.description == BACK_DESCRIPTION)
            {
                entries.pop()
            } else {
                None
            };
            let shows_more = capacity > usize::from(back.is_some());
            let shown = capacity
                .saturating_sub(usize::from(back.is_some()) + usize::from(shows_more))
                .min(entries.len());
            more_label = format!("… +{} more", entries.len() - shown);
            entries.truncate(shown);
            entries
                .into_iter()
                .map(Some)
                .chain(shows_more.then_some(None))
                .chain(back.map(Some))
                .take(capacity)
                .collect()
        };
        let mut columns: Vec<TableColumn> = vec![];
        let mut x = 0;
        for column_rows in rows.chunks(entry_rows.max(1)) {
            let column = TableColumn::new(x, column_rows.to_vec(), &more_label);
            x += column.width + COLUMN_GAP;
            columns.push(column);
        }
        TableLayout {
            columns,
            more_label,
        }
    }

    fn clip(&mut self, max_width: usize) {
        self.more_label = clipped(&self.more_label, max_width);
        for column in &mut self.columns {
            let longest_key = max_width.saturating_sub(NARROWEST_DESCRIPTION + 1).max(1);
            let key_width = column.key_width.min(longest_key);
            let longest_description = max_width.saturating_sub(key_width + 1);
            let mut rows = std::mem::take(&mut column.rows);
            for entry in rows.iter_mut().flatten() {
                clip_keys(entry, longest_key);
                entry.description =
                    clipped(&entry.description, longest_description.saturating_sub(2));
            }
            *column = TableColumn::new(column.x, rows, &self.more_label);
        }
    }

    fn width(&self) -> usize {
        self.columns
            .last()
            .map(|column| column.x + column.width)
            .unwrap_or(0)
    }

    fn row_count(&self) -> usize {
        self.columns
            .iter()
            .map(|column| column.rows.len())
            .max()
            .unwrap_or(0)
    }

    fn origin(&self, rows: usize, cols: usize) -> (usize, usize) {
        (
            cols.saturating_sub(self.width()) / 2,
            rows.saturating_sub(self.row_count() + 1) / 2,
        )
    }
}

fn clip_keys(entry: &mut TooltipEntry, max_width: usize) {
    if display_width(&entry.key_text()) <= max_width {
        return;
    }
    let mut room = max_width.saturating_sub(1);
    for chunk in &mut entry.chunks {
        let width = display_width(&chunk.text);
        if width <= room {
            room -= width;
        } else {
            chunk.text.clear();
            room = 0;
        }
    }
    entry.chunks.push(TooltipKeyChunk::plain("…"));
}

fn table_space(rows: usize, cols: usize) -> TableSpace {
    TableSpace {
        entry_rows: rows.saturating_sub(1),
        cols,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TooltipRegion {
    pub row: usize,
    pub region: ClickRegion,
}

pub fn tooltip_region_at(
    regions: &[TooltipRegion],
    row: usize,
    col: usize,
) -> Option<&ClickRegion> {
    regions
        .iter()
        .find(|r| r.row == row && r.region.contains(col))
        .map(|r| &r.region)
}

struct NormalComponent {
    entry: TooltipEntry,
    x: usize,
    is_first: bool,
}

impl NormalComponent {
    fn key_text(&self) -> String {
        if self.is_first {
            format!("{} ", self.entry.key_text())
        } else {
            format!(" {} ", self.entry.key_text())
        }
    }
    fn key_offset(&self) -> usize {
        if self.is_first {
            0
        } else {
            1
        }
    }
}

fn take_shared_prefix(entries: &mut [TooltipEntry]) -> Option<String> {
    let prefix = format!("{}{}", PREFIX_KEY_LABEL, PRESSED_KEY_SEPARATOR);
    let all_need_prefix = !entries.is_empty()
        && entries
            .iter()
            .flat_map(|entry| &entry.chunks)
            .filter(|chunk| chunk.actions.is_some())
            .all(|chunk| chunk.text.starts_with(&prefix));
    if !all_need_prefix {
        return None;
    }
    for chunk in entries.iter_mut().flat_map(|entry| &mut entry.chunks) {
        if let Some(key) = chunk.text.strip_prefix(&prefix) {
            chunk.text = key.to_owned();
        }
    }
    Some(prefix)
}

fn is_hovered(hovered: Option<&Vec<Action>>, actions: &Option<Vec<Action>>) -> bool {
    match (hovered, actions) {
        (Some(hovered), Some(actions)) => hovered == actions,
        _ => false,
    }
}

fn styled_key_text(
    text: String,
    entry: &TooltipEntry,
    offset: usize,
    hovered: Option<&Vec<Action>>,
) -> (Text, bool) {
    let mut hovered_ranges = vec![];
    let mut plain_ranges = vec![];
    for (start, end, chunk) in entry.chunk_ranges() {
        if is_hovered(hovered, &chunk.actions) {
            hovered_ranges.push((start + offset, end + offset));
        } else {
            plain_ranges.push((start + offset, end + offset));
        }
    }
    if hovered_ranges.is_empty() {
        return (Text::from(text).color_all(3), false);
    }
    let mut styled = Text::from(text);
    for (start, end) in plain_ranges {
        styled = styled.color_range(3, start..end);
    }
    for (start, end) in hovered_ranges {
        styled = styled.color_range(0, start..end);
    }
    (styled.selected(), true)
}

pub struct TooltipRenderer<'a> {
    mode_info: &'a ModeInfo,
    origin: (usize, usize),
    is_mode_hints_panel: bool,
}

impl<'a> TooltipRenderer<'a> {
    pub fn new(mode_info: &'a ModeInfo) -> Self {
        Self {
            mode_info,
            origin: (0, 0),
            is_mode_hints_panel: false,
        }
    }

    pub fn for_mode_hints_panel(mut self) -> Self {
        self.is_mode_hints_panel = true;
        self
    }

    pub fn at(mut self, x: usize, y: usize) -> Self {
        self.origin = (x, y);
        self
    }

    fn entries(&self, mode: InputMode) -> Vec<TooltipEntry> {
        let mut entries = KeybindProcessor::get_tooltip_entries(self.mode_info, mode);
        if self.is_mode_hints_panel {
            for entry in entries
                .iter_mut()
                .filter(|entry| entry.toggles_mode_hints())
            {
                entry.description = HIDE_HINTS_DESCRIPTION.to_owned();
            }
        }
        entries
    }

    fn normal_components(&self, mode: InputMode) -> (Option<String>, Vec<NormalComponent>, usize) {
        let mut entries = self.entries(mode);
        let header = take_shared_prefix(&mut entries);
        let mut running_x = header.as_deref().map(display_width).unwrap_or(0);
        let mut components = Vec::new();
        let mut max_columns = running_x;
        for (index, entry) in entries.into_iter().enumerate() {
            let is_first = index == 0;
            let key_len = display_width(&entry.key_text());
            let description_len = display_width(&entry.description);
            let line_length = if is_first {
                key_len + description_len
            } else {
                key_len + 1 + description_len
            };
            components.push(NormalComponent {
                entry,
                x: running_x,
                is_first,
            });
            running_x += line_length + 5;
            max_columns = max_columns.max(running_x);
        }
        (header, components, max_columns)
    }

    pub fn regions(&self, rows: usize, cols: usize) -> Vec<TooltipRegion> {
        let current_mode = self.mode_info.mode;
        let mut regions = vec![];
        if is_ribbon_mode(self.mode_info, current_mode) {
            let (_, components, tooltip_columns) = self.normal_components(current_mode);
            let base_x = cols.saturating_sub(tooltip_columns) / 2;
            let base_y = rows.saturating_sub(1) / 2;
            for component in components {
                let text_width = display_width(&component.key_text());
                let ribbon_total_width = display_width(&component.entry.description) + 4;
                let start = base_x + component.x;
                if start + text_width + ribbon_total_width + 1 > cols {
                    break;
                }
                let key_start = start + component.key_offset();
                for (chunk_start, chunk_end, chunk) in component.entry.column_ranges() {
                    if let Some(actions) = &chunk.actions {
                        regions.push(TooltipRegion {
                            row: base_y,
                            region: ClickRegion::new(
                                key_start + chunk_start,
                                key_start + chunk_end,
                                actions.clone(),
                            ),
                        });
                    }
                }
                if let Some(actions) = component.entry.description_actions() {
                    regions.push(TooltipRegion {
                        row: base_y,
                        region: ClickRegion::new(
                            start + text_width,
                            start + text_width + ribbon_total_width,
                            actions,
                        ),
                    });
                }
            }
        } else {
            let layout = TableLayout::fit(self.entries(current_mode), table_space(rows, cols));
            let (base_x, base_y) = layout.origin(rows, cols);
            for column in &layout.columns {
                let column_x = base_x + column.x;
                for (index, entry) in column.rows.iter().enumerate() {
                    let Some(entry) = entry else {
                        continue;
                    };
                    let row = base_y + 1 + index;
                    for (chunk_start, chunk_end, chunk) in entry.column_ranges() {
                        if let Some(actions) = &chunk.actions {
                            regions.push(TooltipRegion {
                                row,
                                region: ClickRegion::new(
                                    column_x + chunk_start,
                                    column_x + chunk_end,
                                    actions.clone(),
                                ),
                            });
                        }
                    }
                    if let Some(actions) = entry.description_actions() {
                        let start = column_x + column.key_width + 1;
                        let end = start + display_width(&format!("- {}", entry.description));
                        regions.push(TooltipRegion {
                            row,
                            region: ClickRegion::new(start, end, actions),
                        });
                    }
                }
            }
        }
        regions
    }

    pub fn render(&self, rows: usize, cols: usize, hovered: Option<&Vec<Action>>) {
        let current_mode = self.mode_info.mode;

        if is_ribbon_mode(self.mode_info, current_mode) {
            let (header, components, tooltip_columns) = self.normal_components(current_mode);
            let base_x = cols.saturating_sub(tooltip_columns) / 2;
            let base_y = rows.saturating_sub(1) / 2;
            let (origin_x, origin_y) = self.origin;
            let pending = is_prefix_pending(self.mode_info);

            if let Some(header) = header {
                let header = highlight_pending_prefix(Text::from(header).opaque(), pending);
                crate::output::emit(&serialize_text_with_coordinates(
                    &header,
                    origin_x + base_x,
                    origin_y + base_y,
                    Some(cols.saturating_sub(base_x)),
                    None,
                ));
            }

            for component in components {
                let key_text = component.key_text();
                let text_width = display_width(&key_text);
                let ribbon_content_width = display_width(&component.entry.description);
                let ribbon_total_width = ribbon_content_width + 4;
                let total_element_width = text_width + ribbon_total_width + 1;
                let x = component.x;

                if base_x + x + total_element_width > cols {
                    let remaining_space = cols.saturating_sub(base_x + x);
                    let ellipsis = Text::from("...").opaque();
                    crate::output::emit(&serialize_text_with_coordinates(
                        &ellipsis,
                        origin_x + base_x + x,
                        origin_y + base_y,
                        Some(remaining_space),
                        None,
                    ));
                    break;
                }

                let (text, _) =
                    styled_key_text(key_text, &component.entry, component.key_offset(), hovered);
                let text = highlight_pending_prefix(text, pending);
                let ribbon = Text::from(component.entry.description.clone());
                let ribbon = if is_hovered(hovered, &component.entry.description_actions()) {
                    ribbon.selected()
                } else {
                    ribbon
                };
                crate::output::emit(&serialize_text_with_coordinates(
                    &text.opaque(),
                    origin_x + base_x + x,
                    origin_y + base_y,
                    None,
                    None,
                ));
                crate::output::emit(&serialize_ribbon_with_coordinates(
                    &ribbon,
                    origin_x + base_x + x + text_width,
                    origin_y + base_y,
                    None,
                    None,
                ));
            }
        } else {
            let entries = self.entries(current_mode);
            if entries.is_empty() {
                let text = self.text_without_entries();
                let base_x = cols.saturating_sub(display_width(&text)) / 2;
                let table = Table::new()
                    .add_row(vec![" ".to_owned(); 2])
                    .add_styled_row(vec![Text::from(text).color_all(0)]);
                let base_y = rows.saturating_sub(2) / 2;
                crate::output::emit(&serialize_table_with_coordinates(
                    &table,
                    self.origin.0 + base_x,
                    self.origin.1 + base_y,
                    None,
                    None,
                ));
            } else {
                let layout = TableLayout::fit(entries, table_space(rows, cols));
                let (base_x, base_y) = layout.origin(rows, cols);
                for column in &layout.columns {
                    self.render_column(
                        column,
                        &layout.more_label,
                        self.origin.0 + base_x + column.x,
                        self.origin.1 + base_y,
                        hovered,
                    );
                }
            }
        }
    }

    pub fn calculate_dimensions(
        &self,
        current_mode: InputMode,
        space: TableSpace,
    ) -> (usize, usize) {
        if is_ribbon_mode(self.mode_info, current_mode) {
            let (_, _, tooltip_cols) = self.normal_components(current_mode);
            return (1, tooltip_cols);
        }
        let entries = self.entries(current_mode);
        if entries.is_empty() {
            return (3, display_width(&self.text_without_entries()));
        }
        let layout = TableLayout::fit(entries, space);
        (layout.row_count() + 2, layout.width())
    }

    fn text_without_entries(&self) -> String {
        match self.mode_info.mode {
            InputMode::EnterSearch => "Entering search term...".to_owned(),
            InputMode::RenameTab => "Renaming tab...".to_owned(),
            InputMode::RenamePane => "Renaming pane...".to_owned(),
            InputMode::RenameSession => "Renaming session...".to_owned(),
            _ => format!("{:?}", self.mode_info.mode),
        }
    }

    fn render_column(
        &self,
        column: &TableColumn,
        more_label: &str,
        x: usize,
        y: usize,
        hovered: Option<&Vec<Action>>,
    ) {
        let mut table = Table::new().add_row(vec![" ".to_owned(); 2]);
        for entry in &column.rows {
            let Some(entry) = entry else {
                table = table.add_row(vec![" ".to_owned(); 2]);
                continue;
            };
            let description = Text::from(format!("- {}", entry.description));
            let description = if is_hovered(hovered, &entry.description_actions()) {
                description.selected()
            } else {
                description
            };
            let (key, _) = styled_key_text(entry.key_text(), entry, 0, hovered);
            let key = highlight_pending_prefix(key, is_prefix_pending(self.mode_info));
            table = table.add_styled_row(vec![key, description]);
        }
        crate::output::emit(&serialize_table_with_coordinates(&table, x, y, None, None));
        for (index, entry) in column.rows.iter().enumerate() {
            if entry.is_none() {
                crate::output::emit(&serialize_text_with_coordinates(
                    &Text::from(more_label).color_all(0),
                    x,
                    y + 1 + index,
                    None,
                    None,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNBOUNDED_SPACE: TableSpace = TableSpace {
        entry_rows: usize::MAX,
        cols: usize::MAX,
    };

    fn key(bare_key: BareKey) -> KeyWithModifier {
        KeyWithModifier::new(bare_key)
    }

    fn resize(resize: Resize, direction: Option<Direction>) -> Vec<Action> {
        vec![Action::Resize { resize, direction }]
    }

    fn resize_mode_info() -> ModeInfo {
        ModeInfo {
            mode: InputMode::Resize,
            base_mode: Some(InputMode::Normal),
            keybinds: vec![(
                InputMode::Resize,
                vec![
                    (key(BareKey::Char('+')), resize(Resize::Increase, None)),
                    (key(BareKey::Char('-')), resize(Resize::Decrease, None)),
                    (
                        key(BareKey::Left),
                        resize(Resize::Increase, Some(Direction::Left)),
                    ),
                    (
                        key(BareKey::Right),
                        resize(Resize::Increase, Some(Direction::Right)),
                    ),
                ],
            )],
            ..Default::default()
        }
    }

    fn normal_mode_info() -> ModeInfo {
        ModeInfo {
            mode: InputMode::Normal,
            base_mode: Some(InputMode::Normal),
            keybinds: vec![(
                InputMode::Normal,
                vec![
                    (
                        KeyWithModifier::new(BareKey::Char('g')).with_ctrl_modifier(),
                        vec![Action::SwitchToMode {
                            input_mode: InputMode::Locked,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char('p')).with_ctrl_modifier(),
                        vec![Action::SwitchToMode {
                            input_mode: InputMode::Pane,
                        }],
                    ),
                ],
            )],
            ..Default::default()
        }
    }

    fn function_keys_mode_info(key_count: u8) -> ModeInfo {
        let back = vec![Action::SwitchToMode {
            input_mode: InputMode::Normal,
        }];
        ModeInfo {
            mode: InputMode::Session,
            base_mode: Some(InputMode::Normal),
            keybinds: vec![(
                InputMode::Session,
                (1..=key_count)
                    .map(|index| {
                        let run = Action::Run {
                            command: actions::RunCommandAction {
                                command: format!("tool{:02}", index - 1).into(),
                                ..Default::default()
                            },
                            near_current_pane: false,
                            no_focus: false,
                        };
                        (key(BareKey::F(index)), vec![run])
                    })
                    .chain([(key(BareKey::Esc), back)])
                    .collect(),
            )],
            ..Default::default()
        }
    }

    fn screen_lines(layout: &TableLayout) -> Vec<Vec<String>> {
        layout
            .columns
            .iter()
            .map(|column| {
                column
                    .rows
                    .iter()
                    .map(|entry| match entry {
                        Some(entry) => entry.description.clone(),
                        None => layout.more_label.clone(),
                    })
                    .collect()
            })
            .collect()
    }

    fn fitted(key_count: u8, entry_rows: usize, cols: usize) -> Vec<Vec<String>> {
        let mode_info = function_keys_mode_info(key_count);
        let entries = KeybindProcessor::get_tooltip_entries(&mode_info, InputMode::Session);
        screen_lines(&TableLayout::fit(entries, TableSpace { entry_rows, cols }))
    }

    #[test]
    fn the_hints_toggle_reads_as_hiding_only_in_the_mode_hints_panel() {
        let mode_info = ModeInfo {
            mode: InputMode::Pane,
            keybinds: vec![(
                InputMode::Pane,
                vec![(
                    KeyWithModifier::new(BareKey::Char('?')),
                    vec![Action::ToggleModeHints],
                )],
            )],
            ..Default::default()
        };
        let descriptions = |renderer: TooltipRenderer| -> Vec<String> {
            renderer
                .entries(InputMode::Pane)
                .into_iter()
                .map(|entry| entry.description)
                .collect()
        };
        assert_eq!(
            descriptions(TooltipRenderer::new(&mode_info)),
            ["Show/hide hints"]
        );
        assert_eq!(
            descriptions(TooltipRenderer::new(&mode_info).for_mode_hints_panel()),
            ["Hide hints"]
        );
    }

    #[test]
    fn a_short_space_takes_a_second_column_and_fills_the_first_one_first() {
        assert_eq!(fitted(4, 5, 80).len(), 1);
        assert_eq!(
            fitted(4, 3, 80),
            [
                vec!["Run tool00", "Run tool01", "Run tool02"],
                vec!["Run tool03", "Back"],
            ]
        );
    }

    #[test]
    fn what_does_not_fit_is_counted_above_the_way_back() {
        assert_eq!(
            fitted(9, 3, 80),
            [
                vec!["Run tool00", "Run tool01", "Run tool02"],
                vec!["Run tool03", "… +5 more", "Back"],
            ]
        );
        assert_eq!(
            fitted(9, 4, 20),
            [vec!["Run tool00", "Run tool01", "… +7 more", "Back"]]
        );
        let mut mode_info = function_keys_mode_info(9);
        mode_info.keybinds[0].1.pop();
        let entries = KeybindProcessor::get_tooltip_entries(&mode_info, InputMode::Session);
        let layout = TableLayout::fit(
            entries,
            TableSpace {
                entry_rows: 4,
                cols: 20,
            },
        );
        assert_eq!(
            screen_lines(&layout),
            [vec!["Run tool00", "Run tool01", "Run tool02", "… +6 more"]]
        );
    }

    #[test]
    fn a_tiny_space_is_never_overrun() {
        let mode_info = function_keys_mode_info(9);
        let renderer = TooltipRenderer::new(&mode_info);
        for rows in 0..6 {
            for cols in 0..30 {
                let entries = KeybindProcessor::get_tooltip_entries(&mode_info, InputMode::Session);
                let layout = TableLayout::fit(entries, table_space(rows, cols));
                assert!(layout.row_count() <= rows.saturating_sub(1));
                renderer.render(rows, cols, None);
                for region in renderer.regions(rows, cols) {
                    assert!(region.row < rows, "{}x{}: {:?}", rows, cols, region);
                }
                crate::output::take_captured();
            }
        }
    }

    #[test]
    fn regions_of_the_second_column_start_after_the_first_one() {
        let mode_info = function_keys_mode_info(4);
        let renderer = TooltipRenderer::new(&mode_info);
        let space = TableSpace {
            entry_rows: 3,
            cols: 80,
        };
        let (rows, cols) = renderer.calculate_dimensions(InputMode::Session, space);
        assert_eq!(rows, 5);
        let regions = renderer.regions(4, cols);
        let first_column: Vec<&TooltipRegion> =
            regions.iter().filter(|r| r.region.start == 0).collect();
        assert_eq!(first_column.len(), 3);
        let back = vec![Action::SwitchToMode {
            input_mode: InputMode::Normal,
        }];
        let back_regions: Vec<&TooltipRegion> = regions
            .iter()
            .filter(|r| r.region.actions == back)
            .collect();
        let second_column_start = "<F1> - Run tool00".len() + COLUMN_GAP;
        assert_eq!(back_regions[0].row, 2);
        assert_eq!(back_regions[0].region.start, second_column_start);
        assert_eq!(
            tooltip_region_at(&regions, 2, second_column_start).map(|r| &r.actions),
            Some(&back)
        );
        assert_eq!(
            back_regions[1].region.start,
            second_column_start + "<ESC> ".len()
        );
        assert_eq!(
            back_regions[1].region.end,
            second_column_start + "<ESC> - Back".len()
        );
    }

    #[test]
    fn each_arrow_and_plus_minus_in_the_tooltip_has_its_own_region() {
        let mode_info = resize_mode_info();
        let renderer = TooltipRenderer::new(&mode_info);
        let regions = renderer.regions(10, 60);
        let find = |actions: &Vec<Action>| {
            regions
                .iter()
                .find(|r| &r.region.actions == actions)
                .cloned()
                .unwrap_or_else(|| panic!("{:?} not in {:?}", actions, regions))
        };
        let increase = find(&resize(Resize::Increase, None));
        let decrease = find(&resize(Resize::Decrease, None));
        assert_eq!(increase.row, decrease.row);
        assert_eq!(increase.region.end - increase.region.start, 1);
        assert_eq!(decrease.region.start, increase.region.end);
        let left = find(&resize(Resize::Increase, Some(Direction::Left)));
        let right = find(&resize(Resize::Increase, Some(Direction::Right)));
        assert_eq!(left.row, right.row);
        assert_ne!(left.row, increase.row);
        assert_eq!(right.region.start, left.region.end);
        assert!(regions
            .iter()
            .all(|r| r.region.actions != resize(Resize::Increase, None)
                || r.region.end - r.region.start == 1));
        assert_eq!(
            tooltip_region_at(&regions, left.row, left.region.start).map(|r| r.actions.clone()),
            Some(resize(Resize::Increase, Some(Direction::Left)))
        );
        assert_eq!(tooltip_region_at(&regions, left.row, 0), None);
    }

    #[test]
    fn table_regions_match_the_table_layout() {
        let mode_info = resize_mode_info();
        let renderer = TooltipRenderer::new(&mode_info);
        let (rows, cols) = renderer.calculate_dimensions(InputMode::Resize, UNBOUNDED_SPACE);
        let regions = renderer.regions(rows, cols + 10);
        let first_row = regions.iter().map(|r| r.row).min().unwrap();
        assert_eq!(first_row, (rows - 3) / 2 + 1);
        let increase = regions
            .iter()
            .find(|r| r.region.actions == resize(Resize::Increase, None))
            .unwrap();
        assert_eq!(increase.region.start, 5 + 1);
    }

    #[test]
    fn normal_mode_tooltip_entries_are_clickable_on_key_and_description() {
        let mode_info = normal_mode_info();
        let renderer = TooltipRenderer::new(&mode_info);
        let regions = renderer.regions(1, 80);
        let lock = vec![Action::SwitchToMode {
            input_mode: InputMode::Locked,
        }];
        let lock_regions: Vec<&TooltipRegion> = regions
            .iter()
            .filter(|r| r.region.actions == lock)
            .collect();
        assert_eq!(lock_regions.len(), 2);
        assert_eq!(lock_regions[0].region.end, lock_regions[1].region.start - 1);
        assert!(regions.iter().any(|r| r.region.actions
            == vec![Action::SwitchToMode {
                input_mode: InputMode::Pane
            }]));
    }

    #[test]
    fn hovering_marks_the_hovered_chunk_and_leaves_others_alone() {
        let mode_info = resize_mode_info();
        let entries = KeybindProcessor::get_tooltip_entries(&mode_info, InputMode::Resize);
        let plus_minus = entries
            .iter()
            .find(|e| e.key_text() == "<+->")
            .unwrap_or_else(|| panic!("{:?}", entries));
        let hovered = resize(Resize::Decrease, None);
        let (_, is_hovered) = styled_key_text(plus_minus.key_text(), plus_minus, 0, Some(&hovered));
        assert!(is_hovered);
        let (_, not_hovered) = styled_key_text(
            plus_minus.key_text(),
            plus_minus,
            0,
            Some(&vec![Action::Detach]),
        );
        assert!(!not_hovered);
        assert_eq!(plus_minus.description_actions(), None);
    }

    #[test]
    fn wide_key_chunks_get_column_regions_and_character_highlights() {
        use crate::compact_bar::keybind_utils::TooltipKeyChunk;
        let wide = resize(Resize::Increase, None);
        let narrow = resize(Resize::Decrease, None);
        let entry = TooltipEntry {
            chunks: vec![
                TooltipKeyChunk {
                    text: "<".to_owned(),
                    actions: None,
                },
                TooltipKeyChunk {
                    text: "日".to_owned(),
                    actions: Some(wide.clone()),
                },
                TooltipKeyChunk {
                    text: "ü".to_owned(),
                    actions: Some(narrow.clone()),
                },
                TooltipKeyChunk {
                    text: ">".to_owned(),
                    actions: None,
                },
            ],
            description: "Größe".to_owned(),
        };
        let columns: Vec<(usize, usize)> = entry
            .column_ranges()
            .into_iter()
            .map(|(start, end, _)| (start, end))
            .collect();
        assert_eq!(columns, vec![(0, 1), (1, 3), (3, 4), (4, 5)]);
        let characters: Vec<(usize, usize)> = entry
            .chunk_ranges()
            .into_iter()
            .map(|(start, end, _)| (start, end))
            .collect();
        assert_eq!(characters, vec![(0, 1), (1, 2), (2, 3), (3, 4)]);
        let (_, is_hovered) = styled_key_text(entry.key_text(), &entry, 0, Some(&narrow));
        assert!(is_hovered);
    }
}
