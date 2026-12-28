use super::Screen;
use crate::panes::PaneId;
use crate::route::NotificationEnd;
use crate::{ClientId, ServerInstruction};
use std::collections::{HashMap, HashSet};
use zellij_utils::data::{InputMode, ScrollSelectionKind};
use zellij_utils::errors::prelude::*;

#[derive(Default)]
pub(super) struct ScrollViews {
    panes: HashSet<PaneId>,
    client_panes: HashMap<ClientId, PaneId>,
    pending_mode_syncs: HashMap<ClientId, InputMode>,
}

impl ScrollViews {
    pub(super) fn forget_client(&mut self, client_id: ClientId) {
        self.client_panes.remove(&client_id);
        self.pending_mode_syncs.remove(&client_id);
    }
    pub(super) fn take_pending_mode_sync(&mut self, client_id: ClientId, mode: InputMode) -> bool {
        if self.pending_mode_syncs.get(&client_id) != Some(&mode) {
            return false;
        }
        self.pending_mode_syncs.remove(&client_id);
        true
    }
}

pub(super) fn is_scroll_related_mode(mode: InputMode) -> bool {
    matches!(
        mode,
        InputMode::Scroll | InputMode::EnterSearch | InputMode::Search
    )
}

impl Screen {
    pub(super) fn default_input_mode(&self) -> InputMode {
        self.default_mode_info
            .base_mode
            .unwrap_or(self.default_mode_info.mode)
    }

    fn base_mode_for_client(&self, client_id: ClientId) -> InputMode {
        self.mode_info
            .get(&client_id)
            .and_then(|mode_info| mode_info.base_mode)
            .unwrap_or_else(|| self.default_input_mode())
    }

    fn client_is_in_scroll_mode(&self, client_id: ClientId) -> bool {
        self.mode_info.get(&client_id).is_some_and(|mode_info| {
            is_scroll_related_mode(mode_info.mode)
                && mode_info.mode != self.base_mode_for_client(client_id)
        })
    }

    pub(crate) fn reconcile_scroll_views(&mut self) -> Result<()> {
        let client_panes: HashMap<ClientId, PaneId> = self
            .active_tab_ids
            .keys()
            .copied()
            .filter(|client_id| {
                !self.scroll_views.pending_mode_syncs.contains_key(client_id)
                    && self.client_is_in_scroll_mode(*client_id)
            })
            .filter_map(|client_id| {
                self.get_active_pane_id(&client_id)
                    .map(|pane_id| (client_id, pane_id))
            })
            .collect();
        let wanted_panes: HashSet<PaneId> = client_panes
            .values()
            .copied()
            .filter(|pane_id| matches!(pane_id, PaneId::Terminal(_)))
            .collect();
        self.scroll_views.client_panes = client_panes;
        for pane_id in &wanted_panes {
            for tab in self.tabs.values_mut() {
                if tab.create_scroll_view(*pane_id)? {
                    break;
                }
            }
        }
        for pane_id in self.scroll_views.panes.difference(&wanted_panes) {
            for tab in self.tabs.values_mut() {
                tab.release_scroll_view(*pane_id);
            }
        }
        let tabs = &self.tabs;
        self.scroll_views.panes.extend(wanted_panes);
        self.scroll_views
            .panes
            .retain(|pane_id| tabs.values().any(|tab| tab.has_scroll_view(*pane_id)));
        self.report_scroll_selections()?;
        self.sync_scroll_jumps()
    }

    pub(super) fn report_scroll_selections(&mut self) -> Result<()> {
        let client_ids: Vec<ClientId> = self.active_tab_ids.keys().copied().collect();
        for client_id in client_ids {
            let scroll_selection =
                self.scroll_views
                    .client_panes
                    .get(&client_id)
                    .and_then(|pane_id| {
                        self.tabs
                            .values()
                            .find_map(|tab| tab.scroll_selection_kind(*pane_id))
                    });
            self.set_scroll_selection(client_id, scroll_selection)?;
        }
        Ok(())
    }

    fn set_scroll_selection(
        &mut self,
        client_id: ClientId,
        scroll_selection: Option<ScrollSelectionKind>,
    ) -> Result<()> {
        let Some(mode_info) = self.mode_info.get(&client_id) else {
            return Ok(());
        };
        if mode_info.scroll_selection == scroll_selection {
            return Ok(());
        }
        let mut mode_info = mode_info.clone();
        mode_info.scroll_selection = scroll_selection;
        self.ensure_client_keybinds(client_id);
        self.update_client_mode_info(mode_info, client_id)
    }

    pub(super) fn discard_scroll_view_of_pane(&mut self, pane_id: PaneId) {
        for tab in self.tabs.values_mut() {
            tab.discard_scroll_view(pane_id);
        }
        self.scroll_views.panes.remove(&pane_id);
    }

    pub(super) fn discard_scroll_view_of_client(&mut self, client_id: ClientId) {
        let active_pane_id = self.get_active_pane_id(&client_id);
        let Some(pane_id) = self
            .scroll_views
            .client_panes
            .remove(&client_id)
            .or(active_pane_id)
        else {
            return;
        };
        if active_pane_id != Some(pane_id) {
            return;
        }
        let another_client_is_looking = self
            .scroll_views
            .client_panes
            .values()
            .any(|client_pane_id| *client_pane_id == pane_id);
        if !another_client_is_looking {
            self.discard_scroll_view_of_pane(pane_id);
        }
    }

    pub(super) fn discard_scroll_view_for_input(&mut self, pane_id: PaneId) -> Result<()> {
        if !self.scroll_views.panes.contains(&pane_id) {
            return Ok(());
        }
        self.discard_scroll_view_of_pane(pane_id);
        if !self.scroll_mode_sync {
            return Ok(());
        }
        let client_ids: Vec<ClientId> = self.active_tab_ids.keys().copied().collect();
        for client_id in client_ids {
            if self.get_active_pane_id(&client_id) == Some(pane_id)
                && self.client_is_in_scroll_mode(client_id)
            {
                self.request_mode_sync(client_id, self.base_mode_for_client(client_id))?;
            }
        }
        Ok(())
    }

    pub(super) fn request_mode_sync(&mut self, client_id: ClientId, mode: InputMode) -> Result<()> {
        self.scroll_views.pending_mode_syncs.insert(client_id, mode);
        self.bus
            .senders
            .send_to_server(ServerInstruction::ChangeMode(client_id, mode, None))
            .with_context(|| format!("failed to sync scroll mode for client {client_id}"))
    }

    pub(super) fn cancel_scroll_selection(
        &mut self,
        client_id: ClientId,
        completion: Option<NotificationEnd>,
    ) -> Result<()> {
        self.reconcile_scroll_views()?;
        if self.cancel_scroll_jump(client_id)? {
            return Ok(());
        }
        let cancelled = self
            .get_active_tab_mut(client_id)
            .is_ok_and(|tab| tab.cancel_scroll_selection(client_id));
        if cancelled {
            self.report_scroll_selections()?;
            return self.render(None);
        }
        let base_mode = self.base_mode_for_client(client_id);
        self.bus
            .senders
            .send_to_server(ServerInstruction::ChangeMode(
                client_id, base_mode, completion,
            ))
            .with_context(|| format!("failed to leave scroll mode for client {client_id}"))
    }

    pub(super) fn focus_left_scroll_pane(&self, client_id: ClientId) -> bool {
        self.scroll_views.client_panes.get(&client_id).copied()
            != self.get_active_pane_id(&client_id)
    }

    pub(super) fn has_kept_scroll_position(&self, client_id: ClientId) -> bool {
        let Some(pane_id) = self.get_active_pane_id(&client_id) else {
            return false;
        };
        self.scroll_views.panes.contains(&pane_id) && self.active_pane_is_scrolled(client_id)
    }

    pub(super) fn sync_scroll_mode_after_wheel(
        &mut self,
        client_id: ClientId,
        was_scrolled: bool,
    ) -> Result<()> {
        let is_scrolled = self.active_pane_is_scrolled(client_id);
        if is_scrolled || !was_scrolled {
            return self.sync_scroll_mode_if_scroll_changed(client_id, was_scrolled);
        }
        let default_mode = self.default_input_mode();
        let is_in_scroll_mode = self
            .mode_info
            .get(&client_id)
            .is_some_and(|mode_info| mode_info.mode == InputMode::Scroll);
        let has_highlight = self
            .get_active_tab(client_id)
            .is_ok_and(|tab| tab.active_pane_has_scroll_highlight(client_id));
        if self.scroll_mode_sync
            && default_mode != InputMode::Scroll
            && is_in_scroll_mode
            && !has_highlight
        {
            self.request_mode_sync(client_id, default_mode)?;
        }
        Ok(())
    }
}
