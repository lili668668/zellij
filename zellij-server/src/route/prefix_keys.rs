use std::collections::HashMap;
use std::sync::Mutex;

use crate::ClientId;
use zellij_utils::data::{BareKey, KeyModifier, KeyWithModifier};
use zellij_utils::input::actions::Action;

#[derive(Debug, Clone, PartialEq)]
pub struct PressedKey {
    pub key: KeyWithModifier,
    pub raw_bytes: Vec<u8>,
    pub is_kitty_keyboard_protocol: bool,
}

pub type PendingPrefixes = Mutex<HashMap<ClientId, PressedKey>>;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct KeyDelivery {
    pub terminal: Vec<PressedKey>,
    pub plugin: Option<PressedKey>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Keystroke {
    Direct(PressedKey),
    Prefixed {
        prefix: PressedKey,
        pressed: PressedKey,
    },
}

impl PressedKey {
    pub(crate) fn binding_key(&self) -> KeyWithModifier {
        if self.raw_bytes == [10] {
            KeyWithModifier::new(BareKey::Char('j')).with_ctrl_modifier()
        } else {
            self.key.clone()
        }
    }

    pub(crate) fn holds_ctrl(&self) -> bool {
        self.binding_key()
            .key_modifiers
            .contains(&KeyModifier::Ctrl)
    }

    pub(crate) fn with_prefix_applied(&self) -> PressedKey {
        let mut key = self.key.clone().with_ctrl_modifier();
        if let BareKey::Char(character) = key.bare_key {
            if character.is_ascii_uppercase() {
                key.bare_key = BareKey::Char(character.to_ascii_lowercase());
                key.key_modifiers.insert(KeyModifier::Shift);
            }
        }
        let raw_bytes = key
            .serialize_non_kitty()
            .map(|serialized| serialized.into_bytes())
            .unwrap_or_default();
        PressedKey {
            key,
            raw_bytes,
            is_kitty_keyboard_protocol: false,
        }
    }

    pub(crate) fn write_action(&self) -> Action {
        Action::Write {
            key_with_modifier: Some(self.key.clone()),
            bytes: self.raw_bytes.clone(),
            is_kitty_keyboard_protocol: self.is_kitty_keyboard_protocol,
        }
    }
}

pub(crate) fn advance_prefix(
    pending: &mut HashMap<ClientId, PressedKey>,
    client_id: ClientId,
    pressed: PressedKey,
    keys_pass_through: bool,
) -> (Option<Keystroke>, Option<bool>) {
    let prefix = pending.remove(&client_id);
    if keys_pass_through {
        let changed = prefix.map(|_| false);
        return (Some(Keystroke::Direct(pressed)), changed);
    }
    match prefix {
        Some(prefix) => (Some(Keystroke::Prefixed { prefix, pressed }), Some(false)),
        None if pressed.key.is_prefix() => {
            pending.insert(client_id, pressed);
            (None, Some(true))
        },
        None => (Some(Keystroke::Direct(pressed)), None),
    }
}
