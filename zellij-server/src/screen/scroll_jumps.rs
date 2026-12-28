use super::Screen;
use crate::panes::PaneId;
use crate::ClientId;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use zellij_utils::data::InputMode;
use zellij_utils::errors::prelude::*;
use zellij_utils::input::mouse::{MouseEvent, MouseEventType};

pub type SharedScrollJumpCaptures = Arc<Mutex<HashSet<ClientId>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScrollJumpInput {
    Text(String),
    Erase,
    Cancel,
}

#[derive(Default)]
pub(super) struct ScrollJumps {
    panes: HashMap<ClientId, PaneId>,
    pub(super) captures: SharedScrollJumpCaptures,
    cancelling_presses: HashSet<ClientId>,
}

pub(crate) fn mode_allows_scroll_jump(mode: InputMode) -> bool {
    matches!(mode, InputMode::Scroll | InputMode::Search)
}

impl Screen {
    pub(super) fn start_scroll_jump(&mut self, client_id: ClientId) -> Result<()> {
        self.reconcile_scroll_views()?;
        let pane_id = self
            .get_active_pane_id(&client_id)
            .filter(|_| self.client_mode_allows_scroll_jump(client_id));
        if let Some(pane_id) = pane_id {
            let replaced_clients: Vec<ClientId> = self
                .scroll_jumps
                .panes
                .iter()
                .filter(|(_, jump_pane_id)| **jump_pane_id == pane_id)
                .map(|(jumping_client_id, _)| *jumping_client_id)
                .collect();
            for replaced_client_id in replaced_clients {
                self.end_scroll_jump(replaced_client_id);
            }
            let started = self
                .tabs
                .values_mut()
                .any(|tab| tab.update_scroll_view(pane_id, |view| view.start_jump(client_id)));
            if started {
                self.scroll_jumps.panes.insert(client_id, pane_id);
            }
        }
        self.sync_scroll_jumps()?;
        self.render(None)
    }

    pub(super) fn handle_scroll_jump_input(
        &mut self,
        client_id: ClientId,
        input: ScrollJumpInput,
    ) -> Result<()> {
        self.reconcile_scroll_views()?;
        if let Some(pane_id) = self.scroll_jumps.panes.get(&client_id).copied() {
            match input {
                ScrollJumpInput::Cancel => self.end_scroll_jump(client_id),
                ScrollJumpInput::Text(text) => {
                    for tab in self.tabs.values_mut() {
                        tab.update_scroll_view(pane_id, |view| view.enter_jump_text(&text));
                    }
                },
                ScrollJumpInput::Erase => {
                    for tab in self.tabs.values_mut() {
                        tab.update_scroll_view(pane_id, |view| view.erase_jump_query());
                    }
                },
            }
        }
        self.sync_scroll_jumps()?;
        self.render(None)
    }

    pub(super) fn cancel_scroll_jump(&mut self, client_id: ClientId) -> Result<bool> {
        if !self.scroll_jumps.panes.contains_key(&client_id) {
            return Ok(false);
        }
        self.end_scroll_jump(client_id);
        self.sync_scroll_jumps()?;
        self.render(None)?;
        Ok(true)
    }

    pub(super) fn forget_scroll_jump_client(&mut self, client_id: ClientId) {
        self.end_scroll_jump(client_id);
        self.scroll_jumps.cancelling_presses.remove(&client_id);
        self.publish_scroll_jump_captures();
    }

    pub(super) fn sync_scroll_jumps(&mut self) -> Result<()> {
        let ended_clients: Vec<ClientId> = self
            .scroll_jumps
            .panes
            .iter()
            .filter(|(client_id, pane_id)| !self.scroll_jump_is_current(**client_id, **pane_id))
            .map(|(client_id, _)| *client_id)
            .collect();
        for client_id in ended_clients {
            self.end_scroll_jump(client_id);
        }
        self.publish_scroll_jump_captures();
        let client_ids: Vec<ClientId> = self.active_tab_ids.keys().copied().collect();
        for client_id in client_ids {
            self.report_scroll_jump(client_id)?;
        }
        Ok(())
    }

    pub(super) fn scroll_jump_consumes_mouse_event(
        &mut self,
        event: &MouseEvent,
        client_id: ClientId,
    ) -> bool {
        if self.scroll_jumps.cancelling_presses.contains(&client_id) {
            if event.event_type == MouseEventType::Press && event.left {
                self.scroll_jumps.cancelling_presses.remove(&client_id);
            } else if event.left {
                if event.event_type == MouseEventType::Release {
                    self.scroll_jumps.cancelling_presses.remove(&client_id);
                }
                return true;
            }
        }
        let Some(pane_id) = self.scroll_jumps.panes.get(&client_id).copied() else {
            return false;
        };
        let position = event.position;
        let is_over_jump_pane_content = self.get_active_tab_mut(client_id).is_ok_and(|tab| {
            let finishes_earlier_gesture =
                event.event_type != MouseEventType::Press && tab.mouse_gesture_is_held();
            !finishes_earlier_gesture && tab.position_is_in_pane_content(pane_id, &position)
        });
        if !is_over_jump_pane_content {
            return false;
        }
        if event.event_type == MouseEventType::Press && event.left {
            self.scroll_jumps.cancelling_presses.insert(client_id);
            self.cancel_scroll_jump(client_id).non_fatal();
        }
        true
    }

    fn client_mode_allows_scroll_jump(&self, client_id: ClientId) -> bool {
        self.get_client_input_mode(client_id)
            .is_some_and(mode_allows_scroll_jump)
    }

    fn scroll_jump_is_current(&self, client_id: ClientId, pane_id: PaneId) -> bool {
        self.active_tab_ids.contains_key(&client_id)
            && self.client_mode_allows_scroll_jump(client_id)
            && self.get_active_pane_id(&client_id) == Some(pane_id)
            && self
                .tabs
                .values()
                .find_map(|tab| tab.scroll_view_of_pane(pane_id))
                .is_some_and(|view| {
                    view.jump_client() == Some(client_id) && !view.view_moved_under_jump()
                })
    }

    fn end_scroll_jump(&mut self, client_id: ClientId) {
        let Some(pane_id) = self.scroll_jumps.panes.remove(&client_id) else {
            return;
        };
        for tab in self.tabs.values_mut() {
            tab.update_scroll_view(pane_id, |view| {
                if view.jump_client() == Some(client_id) {
                    view.cancel_jump();
                }
            });
        }
    }

    fn publish_scroll_jump_captures(&self) {
        if let Ok(mut captures) = self.scroll_jumps.captures.lock() {
            captures.clear();
            captures.extend(self.scroll_jumps.panes.keys().copied());
        }
    }

    fn report_scroll_jump(&mut self, client_id: ClientId) -> Result<()> {
        let scroll_jump_active = self.scroll_jumps.panes.contains_key(&client_id);
        let Some(mode_info) = self.mode_info.get(&client_id) else {
            return Ok(());
        };
        if mode_info.scroll_jump_active == scroll_jump_active {
            return Ok(());
        }
        let mut mode_info = mode_info.clone();
        mode_info.scroll_jump_active = scroll_jump_active;
        self.ensure_client_keybinds(client_id);
        self.update_client_mode_info(mode_info, client_id)
    }
}
