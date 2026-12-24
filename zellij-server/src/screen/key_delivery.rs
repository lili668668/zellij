use super::Screen;
use crate::plugins::{PluginId, PluginInstruction};
use crate::route::prefix_keys::{KeyDelivery, PressedKey};
use crate::route::{action_presses_escape, action_submits_input};
use crate::ClientId;
use zellij_utils::data::Event;
use zellij_utils::errors::prelude::*;

impl Screen {
    pub(crate) fn deliver_key(
        &mut self,
        delivery: KeyDelivery,
        client_id: ClientId,
        intercepting_plugin: Option<PluginId>,
    ) -> Result<()> {
        self.record_client_input(client_id);
        self.release_live_view_if_unreachable(client_id);
        let live_view_captured = self.live_views.borrow().captured_by(client_id).is_some();
        let popup_focused = self
            .get_active_tab(client_id)
            .map(|tab| tab.has_focused_popup_for_client(client_id))
            .unwrap_or(false);
        if popup_focused && !live_view_captured {
            if let Some(pressed) = delivery.plugin.clone() {
                self.report_keys_written(client_id, std::slice::from_ref(&pressed))?;
                if !self.send_key_to_popup(
                    client_id,
                    pressed.key,
                    pressed.raw_bytes,
                    pressed.is_kitty_keyboard_protocol,
                ) {
                    self.deliver_key_to_panes(delivery, client_id)?;
                }
                self.render(None)?;
            }
        } else if let Some(plugin_id) = intercepting_plugin {
            if let Some(pressed) = delivery.plugin {
                self.report_keys_written(client_id, std::slice::from_ref(&pressed))?;
                self.bus
                    .senders
                    .send_to_plugin(PluginInstruction::Update(vec![(
                        Some(plugin_id),
                        Some(client_id),
                        Event::InterceptedKeyPress(pressed.key),
                    )]))?;
            }
        } else if live_view_captured && !self.client_is_in_a_prompt(client_id) {
            self.deliver_key_to_live_view(delivery.terminal, client_id)?;
        } else {
            self.deliver_key_to_panes(delivery, client_id)?;
        }
        self.note_attention_input();
        Ok(())
    }

    fn deliver_key_to_live_view(
        &mut self,
        keys: Vec<PressedKey>,
        client_id: ClientId,
    ) -> Result<()> {
        if keys.is_empty() {
            return Ok(());
        }
        self.prepare_for_terminal_keys(client_id, &keys)?;
        for pressed in &keys {
            self.write_to_live_view(
                client_id,
                &Some(pressed.key.clone()),
                &pressed.raw_bytes,
                pressed.is_kitty_keyboard_protocol,
            );
        }
        self.finish_terminal_keys(client_id, &keys);
        self.render(None)
    }

    fn deliver_key_to_panes(&mut self, delivery: KeyDelivery, client_id: ClientId) -> Result<()> {
        let recipients = match self.get_active_tab(client_id) {
            Ok(tab) => tab.key_recipients(&delivery, client_id),
            Err(_) => return Ok(()),
        };
        let Some(keys) = recipients.first().map(|(_, keys)| keys.clone()) else {
            return Ok(());
        };
        self.prepare_for_terminal_keys(client_id, &keys)?;
        let state_changed = self
            .get_active_tab_mut(client_id)?
            .write_keys_to_panes(recipients, client_id)?;
        self.finish_terminal_keys(client_id, &keys);
        if state_changed {
            self.log_and_report_session_state()?;
        }
        self.render(None)
    }

    fn prepare_for_terminal_keys(
        &mut self,
        client_id: ClientId,
        keys: &[PressedKey],
    ) -> Result<()> {
        self.report_keys_written(client_id, keys)?;
        if keys
            .iter()
            .any(|pressed| action_presses_escape(&pressed.write_action()))
        {
            self.terminal_escape_pressed(client_id);
        }
        self.clear_scroll_for_client(client_id)
    }

    fn finish_terminal_keys(&mut self, client_id: ClientId, keys: &[PressedKey]) {
        if keys
            .iter()
            .any(|pressed| action_submits_input(&pressed.write_action()))
        {
            self.terminal_input_submitted(client_id);
        }
    }

    fn report_keys_written(&self, client_id: ClientId, keys: &[PressedKey]) -> Result<()> {
        for pressed in keys {
            self.bus
                .senders
                .send_to_plugin(PluginInstruction::UserInput {
                    client_id,
                    action: pressed.write_action(),
                    terminal_id: None,
                    cli_client_id: None,
                })?;
        }
        self.bus
            .senders
            .send_to_plugin(PluginInstruction::Update(vec![(
                None,
                Some(client_id),
                Event::InputReceived,
            )]))
    }
}
