use super::prefix_keys::{Keystroke, PressedKey};
use crate::screen::ScrollJumpInput;
use zellij_utils::data::{BareKey, InputMode, KeyModifier, KeyWithModifier};
use zellij_utils::input::keybinds::Keybinds;

const LEGACY_BACKSPACE: [u8; 1] = [8];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScrollJumpKey {
    Input(ScrollJumpInput),
    Shortcut,
    Ignore,
}

pub(crate) fn classify_scroll_jump_key(
    keybinds: &Keybinds,
    current_mode: &InputMode,
    keystroke: &Keystroke,
) -> ScrollJumpKey {
    let is_bound = |key: &KeyWithModifier| {
        keybinds
            .get_actions_for_key_in_mode(current_mode, key)
            .is_some()
    };
    match keystroke {
        Keystroke::Direct(pressed) => classify_direct_key(pressed, is_bound),
        Keystroke::Prefixed { pressed, .. } => classify_prefixed_key(pressed, is_bound),
    }
}

fn classify_direct_key(
    pressed: &PressedKey,
    is_bound: impl Fn(&KeyWithModifier) -> bool,
) -> ScrollJumpKey {
    if pressed.raw_bytes == LEGACY_BACKSPACE {
        return ScrollJumpKey::Input(ScrollJumpInput::Erase);
    }
    let key = pressed.binding_key();
    let holds = |modifier| key.key_modifiers.contains(&modifier);
    if holds(KeyModifier::Alt) || holds(KeyModifier::Super) {
        return if is_bound(&key) {
            ScrollJumpKey::Shortcut
        } else {
            ScrollJumpKey::Ignore
        };
    }
    if holds(KeyModifier::Ctrl) {
        return match key.bare_key {
            BareKey::Char('[' | 'c') if !holds(KeyModifier::Shift) => {
                ScrollJumpKey::Input(ScrollJumpInput::Cancel)
            },
            _ => ScrollJumpKey::Ignore,
        };
    }
    match key.bare_key {
        BareKey::Esc => ScrollJumpKey::Input(ScrollJumpInput::Cancel),
        BareKey::Backspace => ScrollJumpKey::Input(ScrollJumpInput::Erase),
        BareKey::Char(character) if !character.is_control() => {
            let character = if holds(KeyModifier::Shift) {
                character.to_ascii_uppercase()
            } else {
                character
            };
            ScrollJumpKey::Input(ScrollJumpInput::Text(character.to_string()))
        },
        _ => ScrollJumpKey::Ignore,
    }
}

fn classify_prefixed_key(
    pressed: &PressedKey,
    is_bound: impl Fn(&KeyWithModifier) -> bool,
) -> ScrollJumpKey {
    let is_shortcut = !pressed.key.is_prefix()
        && !pressed.key.is_key_without_modifier(BareKey::Esc)
        && !pressed.holds_ctrl()
        && is_bound(&pressed.with_prefix_applied().key);
    if is_shortcut {
        ScrollJumpKey::Shortcut
    } else {
        ScrollJumpKey::Ignore
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use zellij_utils::input::config::Config;

    fn keybinds() -> Arc<Keybinds> {
        Config::from_kdl(
            r#"keybinds clear-defaults=true {
                scroll {
                    bind "Ctrl n" { NewPane; }
                    bind "Ctrl Shift h" { GoToNextTab; }
                    bind "Alt h" { MoveFocus "left"; }
                    bind "Enter" { Copy; }
                    bind "j" { ScrollDown; }
                }
            }"#,
            None,
        )
        .unwrap()
        .keybinds
    }

    fn press(key: KeyWithModifier, raw_bytes: &[u8]) -> PressedKey {
        PressedKey {
            key,
            raw_bytes: raw_bytes.to_vec(),
            is_kitty_keyboard_protocol: false,
        }
    }

    fn key(bare_key: BareKey) -> KeyWithModifier {
        KeyWithModifier::new(bare_key)
    }

    fn character(character: char) -> KeyWithModifier {
        key(BareKey::Char(character))
    }

    fn direct(key: KeyWithModifier) -> ScrollJumpKey {
        classify_scroll_jump_key(
            &keybinds(),
            &InputMode::Scroll,
            &Keystroke::Direct(press(key, &[])),
        )
    }

    fn prefixed(key: KeyWithModifier) -> ScrollJumpKey {
        classify_scroll_jump_key(
            &keybinds(),
            &InputMode::Scroll,
            &Keystroke::Prefixed {
                prefix: press(KeyWithModifier::prefix(), &[1]),
                pressed: press(key, &[]),
            },
        )
    }

    fn text(text: &str) -> ScrollJumpKey {
        ScrollJumpKey::Input(ScrollJumpInput::Text(text.to_owned()))
    }

    const CANCEL: ScrollJumpKey = ScrollJumpKey::Input(ScrollJumpInput::Cancel);
    const ERASE: ScrollJumpKey = ScrollJumpKey::Input(ScrollJumpInput::Erase);

    #[test]
    fn plain_characters_are_query_text_even_when_bound() {
        assert_eq!(direct(character('a')), text("a"));
        assert_eq!(direct(character('j')), text("j"));
        assert_eq!(direct(character(' ')), text(" "));
        assert_eq!(direct(character('中')), text("中"));
    }

    #[test]
    fn shifted_letters_are_uppercase_in_both_key_encodings() {
        assert_eq!(direct(character('A')), text("A"));
        assert_eq!(direct(character('a').with_shift_modifier()), text("A"));
        assert_eq!(direct(character('A').with_shift_modifier()), text("A"));
    }

    #[test]
    fn escape_ctrl_bracket_and_ctrl_c_cancel() {
        assert_eq!(direct(key(BareKey::Esc)), CANCEL);
        assert_eq!(direct(character('[').with_ctrl_modifier()), CANCEL);
        assert_eq!(direct(character('c').with_ctrl_modifier()), CANCEL);
    }

    #[test]
    fn backspace_erases_in_both_key_encodings() {
        assert_eq!(direct(key(BareKey::Backspace)), ERASE);
        let legacy = Keystroke::Direct(press(character('h').with_ctrl_modifier(), &[8]));
        assert_eq!(
            classify_scroll_jump_key(&keybinds(), &InputMode::Scroll, &legacy),
            ERASE
        );
    }

    #[test]
    fn keys_that_type_nothing_are_ignored_without_a_binding_combination() {
        assert_eq!(direct(key(BareKey::Enter)), ScrollJumpKey::Ignore);
        assert_eq!(direct(key(BareKey::Tab)), ScrollJumpKey::Ignore);
        assert_eq!(direct(key(BareKey::Down)), ScrollJumpKey::Ignore);
        assert_eq!(
            direct(character('n').with_ctrl_modifier()),
            ScrollJumpKey::Ignore
        );
    }

    #[test]
    fn alt_combinations_leave_the_jump_only_when_bound() {
        assert_eq!(
            direct(character('h').with_alt_modifier()),
            ScrollJumpKey::Shortcut
        );
        assert_eq!(
            direct(character('z').with_alt_modifier()),
            ScrollJumpKey::Ignore
        );
    }

    #[test]
    fn prefixed_keys_leave_the_jump_only_when_bound() {
        assert_eq!(prefixed(character('n')), ScrollJumpKey::Shortcut);
        assert_eq!(prefixed(character('H')), ScrollJumpKey::Shortcut);
        assert_eq!(prefixed(character('z')), ScrollJumpKey::Ignore);
        assert_eq!(prefixed(key(BareKey::Esc)), ScrollJumpKey::Ignore);
        assert_eq!(prefixed(KeyWithModifier::prefix()), ScrollJumpKey::Ignore);
        assert_eq!(
            prefixed(character('n').with_ctrl_modifier()),
            ScrollJumpKey::Ignore
        );
    }
}
