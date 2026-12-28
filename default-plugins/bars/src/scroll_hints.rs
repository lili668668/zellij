use zellij_tile::prelude::actions::Action;
use zellij_tile::prelude::*;

pub type KeyHint = (String, String, Vec<KeyWithModifier>);

type Keymap = [(KeyWithModifier, Vec<Action>)];

pub fn shown_selection(mode_info: &ModeInfo) -> Option<ScrollSelectionKind> {
    mode_info
        .scroll_selection
        .filter(|_| has_scroll_cursor(mode_info.mode))
}

pub fn jump_is_shown(mode_info: &ModeInfo) -> bool {
    mode_info.scroll_jump_active && has_scroll_cursor(mode_info.mode)
}

pub fn scroll_state_label(mode_info: &ModeInfo) -> Option<&'static str> {
    if jump_is_shown(mode_info) {
        return Some("JUMP");
    }
    shown_selection(mode_info).map(|kind| match kind {
        ScrollSelectionKind::Character => "VISUAL",
        ScrollSelectionKind::Line => "V-LINE",
    })
}

pub fn scroll_state_hints(mode_info: &ModeInfo) -> Option<Vec<KeyHint>> {
    if jump_is_shown(mode_info) {
        return Some(jump_hints());
    }
    shown_selection(mode_info).map(|_| selection_hints(&mode_info.get_mode_keybinds()))
}

pub fn jump_hints() -> Vec<KeyHint> {
    vec![key_hint(
        "Cancel",
        "Cancel",
        [KeyWithModifier::new(BareKey::Esc)],
    )]
}

pub fn cursor_hints(keymap: &Keymap) -> Vec<KeyHint> {
    vec![
        key_hint("Move cursor", "Move", cursor_keys(keymap)),
        key_hint("Select", "Select", selection_toggle_keys(keymap)),
        key_hint("Copy line", "Copy", yank_key(keymap)),
        key_hint("Jump", "Jump", jump_key(keymap)),
    ]
}

pub fn selection_hints(keymap: &Keymap) -> Vec<KeyHint> {
    vec![
        key_hint("Copy", "Copy", yank_key(keymap)),
        key_hint("Copy and exit", "Copy & exit", copy_and_exit_key(keymap)),
        key_hint("Cancel selection", "Cancel", cancel_key(keymap)),
    ]
}

pub fn line_yank_key<'a>(
    mode_info: &ModeInfo,
    keys: &'a [KeyWithModifier],
) -> Option<&'a KeyWithModifier> {
    if !has_scroll_cursor(mode_info.mode) || shown_selection(mode_info).is_some() {
        return None;
    }
    let [key] = keys else {
        return None;
    };
    mode_info
        .get_mode_keybinds()
        .iter()
        .any(|(bound_key, actions)| {
            bound_key == key && is_only(actions, &Action::YankScrollSelection)
        })
        .then_some(key)
}

pub fn pressed_twice_label(key: &KeyWithModifier, separator: &str) -> String {
    let label = key.pressed_label(" + ");
    if label.chars().count() == 1 {
        label.repeat(2)
    } else {
        format!("{}{}{}", label, separator, label)
    }
}

pub fn yank_key(keymap: &Keymap) -> Option<KeyWithModifier> {
    preferred_key(keymap, BareKey::Char('y'), |actions| {
        is_only(actions, &Action::YankScrollSelection)
    })
}

fn jump_key(keymap: &Keymap) -> Option<KeyWithModifier> {
    preferred_key(keymap, BareKey::Char('s'), |actions| {
        is_only(actions, &Action::StartScrollJump)
    })
}

fn has_scroll_cursor(mode: InputMode) -> bool {
    matches!(mode, InputMode::Scroll | InputMode::Search)
}

fn key_hint(long: &str, short: &str, keys: impl IntoIterator<Item = KeyWithModifier>) -> KeyHint {
    (
        long.to_owned(),
        short.to_owned(),
        keys.into_iter().collect(),
    )
}

fn is_only(actions: &[Action], action: &Action) -> bool {
    matches!(actions, [only] if only == action)
}

pub(crate) fn preferred_key(
    keymap: &Keymap,
    preferred: BareKey,
    is_bound_to: impl Fn(&[Action]) -> bool,
) -> Option<KeyWithModifier> {
    let mut keys: Vec<&KeyWithModifier> = keymap
        .iter()
        .filter(|(_, actions)| is_bound_to(actions))
        .map(|(key, _)| key)
        .collect();
    keys.sort();
    keys.iter()
        .find(|key| key.bare_key == preferred && key.key_modifiers.is_empty())
        .or_else(|| keys.first())
        .map(|key| (*key).clone())
}

fn cursor_keys(keymap: &Keymap) -> Vec<KeyWithModifier> {
    [
        (ScrollCursorMotion::Left, BareKey::Left),
        (ScrollCursorMotion::Down, BareKey::Down),
        (ScrollCursorMotion::Up, BareKey::Up),
        (ScrollCursorMotion::Right, BareKey::Right),
    ]
    .into_iter()
    .filter_map(|(motion, arrow)| {
        preferred_key(keymap, arrow, |actions| {
            is_only(actions, &Action::MoveScrollCursor { motion })
        })
    })
    .collect()
}

fn selection_toggle_keys(keymap: &Keymap) -> Vec<KeyWithModifier> {
    [
        (ScrollSelectionKind::Character, BareKey::Char('v')),
        (ScrollSelectionKind::Line, BareKey::Char('V')),
    ]
    .into_iter()
    .filter_map(|(kind, preferred)| {
        preferred_key(keymap, preferred, |actions| {
            is_only(actions, &Action::ToggleScrollSelection { kind })
        })
    })
    .collect()
}

fn copy_and_exit_key(keymap: &Keymap) -> Option<KeyWithModifier> {
    preferred_key(keymap, BareKey::Enter, |actions| {
        matches!(actions, [Action::Copy, Action::SwitchToMode { .. }])
    })
}

fn cancel_key(keymap: &Keymap) -> Option<KeyWithModifier> {
    preferred_key(keymap, BareKey::Esc, |actions| {
        is_only(actions, &Action::CancelScrollSelection)
    })
}
