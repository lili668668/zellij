use crate::compact_bar::keybind_utils::is_ribbon_mode;
use crate::compact_bar::tooltip::{TableSpace, TooltipRenderer};
use crate::keybinds::KeybindStore;
use std::collections::{BTreeMap, BTreeSet};
use zellij_tile::graphemes::display_width;
use zellij_tile::prelude::*;

#[derive(Default)]
pub struct ModeHints {
    slots: BTreeSet<SlotId>,
    mode_infos: BTreeMap<ClientId, ModeInfo>,
    requested_sizes: BTreeMap<SlotId, (usize, usize)>,
    viewports: BTreeMap<ClientId, ViewportSize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportSize {
    pub rows: usize,
    pub cols: usize,
}

impl ViewportSize {
    pub fn for_hints_in(tab: &TabInfo) -> Self {
        let rows_below_the_top_row = match tab.display_area_rows.saturating_sub(1) {
            0 => tab.viewport_rows,
            rows => rows,
        };
        ViewportSize {
            rows: tab.viewport_rows.min(rows_below_the_top_row),
            cols: tab.viewport_columns,
        }
    }
}

const UNKNOWN_VIEWPORT: ViewportSize = ViewportSize {
    rows: usize::MAX,
    cols: usize::MAX,
};

pub fn mode_label(mode: InputMode) -> String {
    format!("{:?}", mode).to_uppercase()
}

fn content_size(mode_info: &ModeInfo, viewport: ViewportSize) -> (usize, usize) {
    let space = TableSpace {
        entry_rows: viewport.rows.saturating_sub(2),
        cols: viewport.cols.saturating_sub(4),
    };
    let (rows, cols) = TooltipRenderer::new(mode_info)
        .for_mode_hints_panel()
        .calculate_dimensions(mode_info.mode, space);
    let rows = if is_ribbon_mode(mode_info, mode_info.mode) {
        rows
    } else {
        rows.saturating_sub(2)
    };
    (cols, rows.max(1))
}

pub fn wanted_size(mode_info: &ModeInfo, viewport: Option<ViewportSize>) -> (usize, usize) {
    let viewport = viewport.unwrap_or(UNKNOWN_VIEWPORT);
    let (content_cols, content_rows) = content_size(mode_info, viewport);
    let title_cols = display_width(&mode_label(mode_info.mode)) + 4;
    (
        (content_cols.max(title_cols) + 4).min(viewport.cols),
        (content_rows + 2).min(viewport.rows),
    )
}

fn render_frame(title: &str, rows: usize, cols: usize) {
    if rows < 2 || cols < 2 {
        return;
    }
    let inner = cols - 2;
    let title_room = inner.saturating_sub(4);
    let title: String = title.chars().take(title_room).collect();
    let title_width = display_width(&title);
    let top = if title_width > 0 {
        format!(
            "╭─ {} {}╮",
            title,
            "─".repeat(inner.saturating_sub(title_width + 3))
        )
    } else {
        format!("╭{}╮", "─".repeat(inner))
    };
    let title_length = title.chars().count();
    crate::output::emit(&serialize_text_with_coordinates(
        &Text::from(top).color_range(2, 3..3 + title_length),
        0,
        0,
        Some(cols),
        None,
    ));
    for row in 1..rows - 1 {
        crate::output::emit(&serialize_text_with_coordinates(
            &Text::from("│"),
            0,
            row,
            Some(1),
            None,
        ));
        crate::output::emit(&serialize_text_with_coordinates(
            &Text::from("│"),
            cols - 1,
            row,
            Some(1),
            None,
        ));
    }
    crate::output::emit(&serialize_text_with_coordinates(
        &Text::from(format!("╰{}╯", "─".repeat(inner))),
        0,
        rows - 1,
        Some(cols),
        None,
    ));
}

impl ModeHints {
    pub fn has_slots(&self) -> bool {
        !self.slots.is_empty()
    }

    pub fn slot_added(&mut self, slot: &Slot) {
        self.slots.insert(slot.id);
        subscribe(&[
            EventType::ModeUpdate,
            EventType::TabUpdate,
            EventType::InitialKeybinds,
        ]);
    }

    pub fn slot_removed(&mut self, slot_id: SlotId) {
        self.slots.remove(&slot_id);
        self.requested_sizes.remove(&slot_id);
    }

    pub fn client_disconnected(&mut self, client_id: ClientId) {
        self.mode_infos.remove(&client_id);
        self.viewports.remove(&client_id);
    }

    fn all_slots(&self) -> RenderResponse {
        if self.slots.is_empty() {
            RenderResponse::Nothing
        } else {
            RenderResponse::Slots(self.slots.iter().copied().collect())
        }
    }

    pub fn update(&mut self, event: &Event, context: EventContext) -> RenderResponse {
        match event {
            Event::ModeUpdate(mode_info) => {
                let Some(client_id) = context.client_id else {
                    return RenderResponse::Nothing;
                };
                let mut mode_info = mode_info.clone();
                mode_info.keybinds = vec![];
                if self.mode_infos.get(&client_id) == Some(&mode_info) {
                    return RenderResponse::Nothing;
                }
                self.mode_infos.insert(client_id, mode_info);
                self.all_slots()
            },
            Event::InitialKeybinds(_) => self.all_slots(),
            Event::TabUpdate(tabs) => {
                let Some(client_id) = context.client_id else {
                    return RenderResponse::Nothing;
                };
                if self.viewport_changed(client_id, tabs) {
                    self.all_slots()
                } else {
                    RenderResponse::Nothing
                }
            },
            _ => RenderResponse::Nothing,
        }
    }

    fn viewport_changed(&mut self, client_id: ClientId, tabs: &[TabInfo]) -> bool {
        let Some(tab) = tabs.iter().find(|tab| tab.active) else {
            return false;
        };
        let viewport = ViewportSize::for_hints_in(tab);
        if viewport.rows == 0 || viewport.cols == 0 {
            self.viewports.remove(&client_id).is_some()
        } else {
            self.viewports.insert(client_id, viewport) != Some(viewport)
        }
    }

    pub fn render(
        &mut self,
        rows: usize,
        cols: usize,
        slot_id: SlotId,
        client_id: ClientId,
        keybinds: &mut KeybindStore,
    ) {
        let viewport = self.viewports.get(&client_id).copied();
        let Some(mode_info) = self.mode_infos.get_mut(&client_id) else {
            return;
        };
        let lent = keybinds.swap(client_id, &mut mode_info.keybinds);
        let wanted = wanted_size(mode_info, viewport);
        if self.requested_sizes.insert(slot_id, wanted) != Some(wanted) {
            crate::output::send_command(|| set_popup_size(wanted.0, wanted.1));
        }
        if rows > 2 && cols > 4 {
            let (content_rows, content_y) = if is_ribbon_mode(mode_info, mode_info.mode) {
                (rows - 2, 1)
            } else {
                (rows - 1, 0)
            };
            TooltipRenderer::new(mode_info)
                .for_mode_hints_panel()
                .at(2, content_y)
                .render(content_rows, cols - 4, None);
        }
        render_frame(&mode_label(mode_info.mode), rows, cols);
        if lent {
            keybinds.swap(client_id, &mut mode_info.keybinds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode_info_with_keys(mode: InputMode) -> ModeInfo {
        ModeInfo {
            mode,
            base_mode: Some(InputMode::Normal),
            keybinds: vec![(
                InputMode::Pane,
                vec![(
                    KeyWithModifier::new(BareKey::Char('x')),
                    vec![actions::Action::CloseFocus],
                )],
            )],
            ..Default::default()
        }
    }

    fn pane_mode_info(key_count: usize) -> ModeInfo {
        ModeInfo {
            mode: InputMode::Pane,
            base_mode: Some(InputMode::Normal),
            keybinds: vec![(
                InputMode::Pane,
                (0..key_count)
                    .map(|index| {
                        (
                            KeyWithModifier::new(BareKey::F(index as u8 + 1)),
                            vec![actions::Action::GoToTabName {
                                name: index.to_string(),
                                create: false,
                            }],
                        )
                    })
                    .chain([
                        (
                            KeyWithModifier::new(BareKey::Char('x')),
                            vec![actions::Action::CloseFocus],
                        ),
                        (
                            KeyWithModifier::new(BareKey::Char('f')),
                            vec![actions::Action::ToggleFocusFullscreen],
                        ),
                        (
                            KeyWithModifier::new(BareKey::Char('w')),
                            vec![actions::Action::ToggleFloatingPanes],
                        ),
                        (
                            KeyWithModifier::new(BareKey::Char('e')),
                            vec![actions::Action::TogglePaneEmbedOrFloating],
                        ),
                    ])
                    .collect(),
            )],
            ..Default::default()
        }
    }

    fn tab_update(viewport_rows: usize, viewport_columns: usize) -> Event {
        Event::TabUpdate(vec![TabInfo {
            active: true,
            viewport_rows,
            viewport_columns,
            ..Default::default()
        }])
    }

    #[test]
    fn a_grown_window_makes_the_hints_ask_for_more_room_again() {
        let context = EventContext {
            slot_id: None,
            client_id: Some(1),
        };
        let mut hints = ModeHints::default();
        hints.slot_added(&Slot {
            id: 7,
            kind: SlotKind::Pane,
            configuration: BTreeMap::new(),
        });
        let mut keybinds = KeybindStore::default();
        keybinds.set(1, pane_mode_info(0).keybinds);
        hints.update(&Event::ModeUpdate(pane_mode_info(0)), context);
        let mut requested_after = |event: Event, rows: usize, cols: usize| {
            hints.update(&event, context);
            crate::output::take_captured();
            hints.render(rows, cols, 7, 1, &mut keybinds);
            hints.requested_sizes[&7]
        };
        let roomy = requested_after(tab_update(40, 120), 6, 30);
        assert_eq!(roomy.1, 6);
        let cramped = requested_after(tab_update(4, 30), 4, 30);
        assert_eq!(cramped.1, 4);
        assert!(cramped.0 <= 30);
        assert_eq!(requested_after(tab_update(40, 120), 4, 30), roomy);
    }

    #[test]
    fn a_viewport_that_stays_the_same_redraws_nothing() {
        let context = EventContext {
            slot_id: None,
            client_id: Some(1),
        };
        let mut hints = ModeHints::default();
        hints.slot_added(&Slot {
            id: 7,
            kind: SlotKind::Pane,
            configuration: BTreeMap::new(),
        });
        assert_ne!(
            hints.update(&tab_update(40, 120), context),
            RenderResponse::Nothing
        );
        assert_eq!(
            hints.update(&tab_update(40, 120), context),
            RenderResponse::Nothing
        );
        assert_ne!(
            hints.update(&tab_update(20, 120), context),
            RenderResponse::Nothing
        );
    }

    #[test]
    fn the_hints_never_ask_for_more_than_the_viewport() {
        for rows in 1..12 {
            for cols in [1, 2, 5, 12, 30, 80] {
                let viewport = ViewportSize { rows, cols };
                let (wanted_cols, wanted_rows) = wanted_size(&pane_mode_info(12), Some(viewport));
                assert!(wanted_cols <= cols, "{:?}: {}", viewport, wanted_cols);
                assert!(wanted_rows <= rows, "{:?}: {}", viewport, wanted_rows);
            }
        }
    }

    #[test]
    fn the_hints_leave_the_top_row_of_the_terminal_free() {
        let hint_rows = |display_area_rows: usize, viewport_rows: usize| {
            let viewport = ViewportSize::for_hints_in(&TabInfo {
                display_area_rows,
                viewport_rows,
                viewport_columns: 40,
                ..Default::default()
            });
            wanted_size(&pane_mode_info(12), Some(viewport)).1
        };
        assert_eq!(hint_rows(6, 6), 5);
        assert_eq!(hint_rows(6, 5), 5);
        assert_eq!(hint_rows(6, 4), 4);
    }

    #[test]
    fn the_hints_are_wide_enough_for_the_mode_name_and_the_keys() {
        let mode_info = mode_info_with_keys(InputMode::Pane);
        let (cols, rows) = wanted_size(&mode_info, None);
        assert!(cols >= display_width("PANE") + 8);
        assert!(rows >= 3);
    }

    #[test]
    fn a_mode_without_keys_still_gets_room_for_its_name() {
        let mode_info = ModeInfo {
            mode: InputMode::RenameTab,
            ..Default::default()
        };
        let (cols, rows) = wanted_size(&mode_info, None);
        assert!(cols >= display_width("RENAMETAB") + 8);
        assert!(rows >= 3);
    }
}
