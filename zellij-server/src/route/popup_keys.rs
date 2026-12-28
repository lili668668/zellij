use super::prefix_keys::{KeyDelivery, Keystroke, PressedKey};
use zellij_utils::data::{BareKey, InputMode, KeyWithModifier, ScrollCursorMotion};
use zellij_utils::input::actions::Action;
use zellij_utils::input::keybinds::Keybinds;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupScroll {
    Up(usize),
    Down(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PopupActionRule {
    ToPopup,
    ScrollPopup(PopupScroll),
    ClosePopup,
    Underneath,
    Ignore,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PopupKeyAction {
    Route(Action),
    KeyToPopup {
        key: KeyWithModifier,
        raw_bytes: Vec<u8>,
        is_kitty_keyboard_protocol: bool,
    },
    Deliver(KeyDelivery),
    ScrollPopup(PopupScroll),
    ClosePopup,
}

const POPUP_HALF_PAGE_LINES: usize = 5;
const POPUP_PAGE_LINES: usize = 10;
const POPUP_EDGE_LINES: usize = 1000;

fn is_text_entry_mode(input_mode: &InputMode) -> bool {
    matches!(
        input_mode,
        InputMode::RenamePane
            | InputMode::RenameTab
            | InputMode::RenameSession
            | InputMode::EnterSearch
    )
}

pub(crate) fn popup_action_rule(action: &Action) -> PopupActionRule {
    use PopupActionRule::*;
    match action {
        Action::Write { .. } | Action::WriteChars { .. } => ToPopup,
        Action::ScrollUp | Action::ScrollUpAt { .. } => ScrollPopup(PopupScroll::Up(1)),
        Action::ScrollDown | Action::ScrollDownAt { .. } => ScrollPopup(PopupScroll::Down(1)),
        Action::HalfPageScrollUp => ScrollPopup(PopupScroll::Up(POPUP_HALF_PAGE_LINES)),
        Action::HalfPageScrollDown => ScrollPopup(PopupScroll::Down(POPUP_HALF_PAGE_LINES)),
        Action::PageScrollUp => ScrollPopup(PopupScroll::Up(POPUP_PAGE_LINES)),
        Action::PageScrollDown => ScrollPopup(PopupScroll::Down(POPUP_PAGE_LINES)),
        Action::ScrollToTop => ScrollPopup(PopupScroll::Up(POPUP_EDGE_LINES)),
        Action::ScrollToBottom => ScrollPopup(PopupScroll::Down(POPUP_EDGE_LINES)),
        Action::CloseFocus => ClosePopup,
        Action::MoveScrollCursor {
            motion: ScrollCursorMotion::Up,
        } => ScrollPopup(PopupScroll::Up(1)),
        Action::MoveScrollCursor {
            motion: ScrollCursorMotion::Down,
        } => ScrollPopup(PopupScroll::Down(1)),
        Action::SearchInput { .. }
        | Action::Search { .. }
        | Action::SearchToggleOption { .. }
        | Action::EditScrollback { .. }
        | Action::ScrollToPreviousPrompt
        | Action::ScrollToNextPrompt
        | Action::SelectCommandAtScrollPosition
        | Action::CopyLastCommandOutput
        | Action::MoveScrollCursor { .. }
        | Action::ToggleScrollSelection { .. }
        | Action::YankScrollSelection
        | Action::StartScrollJump
        | Action::ClearScreen
        | Action::Copy
        | Action::Paste { pane_id: None, .. }
        | Action::DumpScreen { pane_id: None, .. }
        | Action::ToggleFocusFullscreen
        | Action::ToggleFocusNoUiFullscreen
        | Action::TogglePaneEmbedOrFloating
        | Action::TogglePanePinned
        | Action::ToggleMirrorResize
        | Action::Resize { .. }
        | Action::MovePane { .. }
        | Action::MovePaneBackwards
        | Action::MoveTab { .. }
        | Action::BreakPane
        | Action::BreakPaneRight
        | Action::BreakPaneLeft
        | Action::PaneNameInput { .. }
        | Action::UndoRenamePane
        | Action::TabNameInput { .. }
        | Action::UndoRenameTab
        | Action::SessionNameInput { .. }
        | Action::UndoRenameSession
        | Action::TogglePaneInGroup
        | Action::ToggleGroupMarking => Ignore,
        Action::SwitchToMode { input_mode } | Action::SwitchModeForAllClients { input_mode }
            if is_text_entry_mode(input_mode) =>
        {
            Ignore
        },
        Action::SkipConfirm { action } => popup_action_rule(action),
        _ => Underneath,
    }
}

fn key_to_popup(
    key: &KeyWithModifier,
    raw_bytes: Vec<u8>,
    is_kitty_keyboard_protocol: bool,
) -> PopupKeyAction {
    PopupKeyAction::KeyToPopup {
        key: key.clone(),
        raw_bytes,
        is_kitty_keyboard_protocol,
    }
}

fn always_reaches_popup(key: &KeyWithModifier) -> bool {
    key.has_no_modifiers() && matches!(key.bare_key, BareKey::Esc | BareKey::Enter)
}

pub(crate) fn key_actions_with_popup_open(
    actions: Vec<Action>,
    key: &KeyWithModifier,
    raw_bytes: Vec<u8>,
    is_kitty_keyboard_protocol: bool,
) -> Vec<PopupKeyAction> {
    let mut key_sent_to_popup = false;
    actions
        .into_iter()
        .filter_map(|action| match popup_action_rule(&action) {
            PopupActionRule::ToPopup => {
                if key_sent_to_popup {
                    None
                } else {
                    key_sent_to_popup = true;
                    Some(key_to_popup(
                        key,
                        raw_bytes.clone(),
                        is_kitty_keyboard_protocol,
                    ))
                }
            },
            PopupActionRule::Underneath => Some(PopupKeyAction::Route(action)),
            PopupActionRule::ScrollPopup(scroll) => Some(PopupKeyAction::ScrollPopup(scroll)),
            PopupActionRule::ClosePopup => Some(PopupKeyAction::ClosePopup),
            PopupActionRule::Ignore => None,
        })
        .collect()
}

pub(crate) fn actions_for_key(
    keybinds: &Keybinds,
    current_mode: &InputMode,
    default_mode: InputMode,
    key: &KeyWithModifier,
    raw_bytes: Vec<u8>,
    is_kitty_keyboard_protocol: bool,
) -> Vec<Action> {
    keybinds.get_actions_for_key_in_mode_or_default_action(
        current_mode,
        key,
        raw_bytes,
        default_mode,
        is_kitty_keyboard_protocol,
    )
}

pub(crate) fn key_dispatch(
    keybinds: &Keybinds,
    current_mode: &InputMode,
    default_mode: InputMode,
    keystroke: &Keystroke,
    in_key_passthrough: bool,
    has_focused_popup: bool,
    popup_takes_all_keys: bool,
) -> Vec<PopupKeyAction> {
    let dispatch = Dispatch {
        keybinds,
        current_mode,
        default_mode,
        has_focused_popup,
        popup_takes_all_keys: has_focused_popup && (in_key_passthrough || popup_takes_all_keys),
    };
    match keystroke {
        Keystroke::Direct(pressed) if in_key_passthrough && !has_focused_popup => {
            vec![PopupKeyAction::Route(pressed.write_action())]
        },
        Keystroke::Direct(pressed) => dispatch.direct(pressed),
        Keystroke::Prefixed { prefix, pressed } => dispatch.prefixed(prefix, pressed),
    }
}

struct Dispatch<'a> {
    keybinds: &'a Keybinds,
    current_mode: &'a InputMode,
    default_mode: InputMode,
    has_focused_popup: bool,
    popup_takes_all_keys: bool,
}

impl<'a> Dispatch<'a> {
    fn direct(&self, pressed: &PressedKey) -> Vec<PopupKeyAction> {
        let PressedKey {
            key,
            raw_bytes,
            is_kitty_keyboard_protocol,
        } = pressed;
        if self.has_focused_popup && always_reaches_popup(key) {
            return vec![key_to_popup(
                key,
                raw_bytes.clone(),
                *is_kitty_keyboard_protocol,
            )];
        }
        if pressed.holds_ctrl() {
            return self.direct_ctrl(pressed);
        }
        if self.popup_takes_all_keys {
            return vec![key_to_popup(
                key,
                raw_bytes.clone(),
                *is_kitty_keyboard_protocol,
            )];
        }
        let actions = actions_for_key(
            self.keybinds,
            self.current_mode,
            self.default_mode,
            key,
            raw_bytes.clone(),
            *is_kitty_keyboard_protocol,
        );
        self.route(actions, pressed)
    }

    fn direct_ctrl(&self, pressed: &PressedKey) -> Vec<PopupKeyAction> {
        let delivery = PopupKeyAction::Deliver(KeyDelivery {
            terminal: vec![PressedKey {
                key: pressed.binding_key(),
                ..pressed.clone()
            }],
            plugin: None,
        });
        if self.popup_takes_all_keys {
            return vec![delivery];
        }
        match self.default_action(pressed) {
            Action::Write { .. } => vec![delivery],
            text_input if pressed.raw_bytes == [8] => self.route(vec![text_input], pressed),
            _ => self.route(vec![Action::NoOp], pressed),
        }
    }

    fn prefixed(&self, prefix: &PressedKey, pressed: &PressedKey) -> Vec<PopupKeyAction> {
        if pressed.key.is_prefix() {
            return self.literal_prefix(pressed);
        }
        let locked = *self.current_mode == InputMode::Locked;
        let both_presses = || {
            if locked {
                vec![prefix.clone(), pressed.clone()]
            } else {
                vec![]
            }
        };
        if pressed.key.is_key_without_modifier(BareKey::Esc) {
            return if locked {
                vec![PopupKeyAction::Deliver(KeyDelivery {
                    terminal: both_presses(),
                    plugin: None,
                })]
            } else {
                vec![]
            };
        }
        let translated = (!pressed.holds_ctrl()).then(|| pressed.with_prefix_applied());
        let delivery = PopupKeyAction::Deliver(KeyDelivery {
            terminal: both_presses(),
            plugin: translated.clone(),
        });
        if self.popup_takes_all_keys {
            return vec![delivery];
        }
        if let Some(translated) = translated {
            if let Some(actions) = self
                .keybinds
                .get_actions_for_key_in_mode(self.current_mode, &translated.key)
            {
                return self.route(actions.clone(), &translated);
            }
        }
        match self.default_action(pressed) {
            Action::Write { .. } => vec![delivery],
            _ => self.route(vec![Action::NoOp], pressed),
        }
    }

    fn literal_prefix(&self, pressed: &PressedKey) -> Vec<PopupKeyAction> {
        if self.popup_takes_all_keys {
            return vec![key_to_popup(
                &pressed.key,
                pressed.raw_bytes.clone(),
                pressed.is_kitty_keyboard_protocol,
            )];
        }
        let action = match self.default_action(pressed) {
            write @ Action::Write { .. } => write,
            _ => Action::NoOp,
        };
        self.route(vec![action], pressed)
    }

    fn default_action(&self, pressed: &PressedKey) -> Action {
        self.keybinds.default_action_for_mode(
            self.current_mode,
            Some(&pressed.key),
            pressed.raw_bytes.clone(),
            self.default_mode,
            pressed.is_kitty_keyboard_protocol,
        )
    }

    fn route(&self, actions: Vec<Action>, pressed: &PressedKey) -> Vec<PopupKeyAction> {
        if self.has_focused_popup {
            key_actions_with_popup_open(
                actions,
                &pressed.key,
                pressed.raw_bytes.clone(),
                pressed.is_kitty_keyboard_protocol,
            )
        } else {
            actions.into_iter().map(PopupKeyAction::Route).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::prefix_keys::advance_prefix;
    use std::collections::HashMap;

    fn press(key: KeyWithModifier) -> PressedKey {
        PressedKey {
            key,
            raw_bytes: vec![],
            is_kitty_keyboard_protocol: false,
        }
    }

    fn press_bytes(key: KeyWithModifier, raw_bytes: &[u8]) -> PressedKey {
        PressedKey {
            raw_bytes: raw_bytes.to_vec(),
            ..press(key)
        }
    }

    fn translated(key: KeyWithModifier) -> PressedKey {
        press(key).with_prefix_applied()
    }

    fn prefix() -> PressedKey {
        press_bytes(KeyWithModifier::prefix(), &[1])
    }

    fn direct(key: KeyWithModifier) -> Keystroke {
        Keystroke::Direct(press(key))
    }

    fn prefixed(key: KeyWithModifier) -> Keystroke {
        prefixed_press(press(key))
    }

    fn prefixed_press(pressed: PressedKey) -> Keystroke {
        Keystroke::Prefixed {
            prefix: prefix(),
            pressed,
        }
    }

    fn deliver(terminal: Vec<PressedKey>, plugin: Option<PressedKey>) -> PopupKeyAction {
        PopupKeyAction::Deliver(KeyDelivery { terminal, plugin })
    }

    fn key(c: char) -> KeyWithModifier {
        KeyWithModifier::new(BareKey::Char(c))
    }

    fn ctrl(c: char) -> KeyWithModifier {
        KeyWithModifier::new(BareKey::Char(c)).with_ctrl_modifier()
    }

    fn switch_to(input_mode: InputMode) -> Action {
        Action::SwitchToMode { input_mode }
    }

    fn keybinds() -> Keybinds {
        let mut normal = HashMap::new();
        normal.insert(ctrl('g'), vec![switch_to(InputMode::Locked)]);
        normal.insert(ctrl('p'), vec![switch_to(InputMode::Pane)]);
        normal.insert(ctrl('d'), vec![Action::Detach]);
        let mut locked = HashMap::new();
        locked.insert(ctrl('g'), vec![switch_to(InputMode::Normal)]);
        let mut pane = HashMap::new();
        pane.insert(
            key('f'),
            vec![Action::ToggleFocusFullscreen, switch_to(InputMode::Normal)],
        );
        pane.insert(
            key('x'),
            vec![Action::CloseFocus, switch_to(InputMode::Normal)],
        );
        pane.insert(
            key('c'),
            vec![
                switch_to(InputMode::RenamePane),
                Action::PaneNameInput { input: vec![0] },
            ],
        );
        pane.insert(
            key('h'),
            vec![Action::MoveFocus {
                direction: zellij_utils::data::Direction::Left,
            }],
        );
        let mut map = HashMap::new();
        map.insert(InputMode::Normal, normal);
        map.insert(InputMode::Locked, locked);
        map.insert(InputMode::Pane, pane);
        Keybinds(map)
    }

    fn dispatch(mode: InputMode, keystroke: Keystroke) -> Vec<PopupKeyAction> {
        key_dispatch(
            &keybinds(),
            &mode,
            InputMode::Normal,
            &keystroke,
            false,
            true,
            false,
        )
    }

    fn dispatch_without_popup(mode: InputMode, keystroke: Keystroke) -> Vec<PopupKeyAction> {
        key_dispatch(
            &keybinds(),
            &mode,
            InputMode::Normal,
            &keystroke,
            false,
            false,
            false,
        )
    }

    fn write(key: KeyWithModifier) -> PopupKeyAction {
        PopupKeyAction::Route(Action::Write {
            key_with_modifier: Some(key),
            bytes: vec![],
            is_kitty_keyboard_protocol: false,
        })
    }

    fn to_popup(key: KeyWithModifier) -> PopupKeyAction {
        pressed_to_popup(press(key))
    }

    fn pressed_to_popup(pressed: PressedKey) -> PopupKeyAction {
        PopupKeyAction::KeyToPopup {
            key: pressed.key,
            raw_bytes: pressed.raw_bytes,
            is_kitty_keyboard_protocol: pressed.is_kitty_keyboard_protocol,
        }
    }

    fn keybinds_with_esc_and_enter_bound() -> Keybinds {
        let esc = KeyWithModifier::new(BareKey::Esc);
        let enter = KeyWithModifier::new(BareKey::Enter);
        let alt_enter = KeyWithModifier::new(BareKey::Enter).with_alt_modifier();
        let mut keybinds = keybinds();
        let normal = keybinds.0.get_mut(&InputMode::Normal).unwrap();
        normal.insert(esc.clone(), vec![switch_to(InputMode::Locked)]);
        normal.insert(enter.clone(), vec![switch_to(InputMode::Locked)]);
        normal.insert(alt_enter, vec![Action::Detach]);
        let pane = keybinds.0.get_mut(&InputMode::Pane).unwrap();
        pane.insert(esc, vec![switch_to(InputMode::Normal)]);
        pane.insert(enter, vec![switch_to(InputMode::Normal)]);
        keybinds
    }

    fn dispatch_with(
        keybinds: &Keybinds,
        mode: InputMode,
        keystroke: Keystroke,
        has_focused_popup: bool,
    ) -> Vec<PopupKeyAction> {
        key_dispatch(
            keybinds,
            &mode,
            InputMode::Normal,
            &keystroke,
            false,
            has_focused_popup,
            false,
        )
    }

    #[test]
    fn bare_esc_and_enter_always_reach_the_popup_even_when_bound() {
        let keybinds = keybinds_with_esc_and_enter_bound();
        let esc = KeyWithModifier::new(BareKey::Esc);
        let enter = KeyWithModifier::new(BareKey::Enter);
        for mode in [InputMode::Normal, InputMode::Pane] {
            assert_eq!(
                dispatch_with(&keybinds, mode, direct(esc.clone()), true),
                vec![to_popup(esc.clone())],
                "{:?}",
                mode
            );
            assert_eq!(
                dispatch_with(&keybinds, mode, direct(enter.clone()), true),
                vec![to_popup(enter.clone())],
                "{:?}",
                mode
            );
        }
    }

    #[test]
    fn modified_enter_and_other_bound_keys_keep_their_binding_while_a_popup_is_open() {
        let keybinds = keybinds_with_esc_and_enter_bound();
        let alt_enter = KeyWithModifier::new(BareKey::Enter).with_alt_modifier();
        assert_eq!(
            dispatch_with(&keybinds, InputMode::Normal, direct(alt_enter), true),
            vec![PopupKeyAction::Route(Action::Detach)]
        );
        assert_eq!(
            dispatch_with(&keybinds, InputMode::Normal, prefixed(key('p')), true),
            vec![PopupKeyAction::Route(switch_to(InputMode::Pane))]
        );
    }

    #[test]
    fn bound_esc_and_enter_run_their_action_without_a_popup() {
        let keybinds = keybinds_with_esc_and_enter_bound();
        let esc = KeyWithModifier::new(BareKey::Esc);
        let enter = KeyWithModifier::new(BareKey::Enter);
        assert_eq!(
            dispatch_with(&keybinds, InputMode::Pane, direct(esc), false),
            vec![PopupKeyAction::Route(switch_to(InputMode::Normal))]
        );
        assert_eq!(
            dispatch_with(&keybinds, InputMode::Normal, direct(enter), false),
            vec![PopupKeyAction::Route(switch_to(InputMode::Locked))]
        );
    }

    #[test]
    fn a_key_bound_to_several_writes_reaches_the_popup_once() {
        let mut keybinds = keybinds();
        keybinds.0.get_mut(&InputMode::Normal).unwrap().insert(
            ctrl('w'),
            vec![
                Action::WriteChars { chars: "a".into() },
                Action::WriteChars { chars: "b".into() },
            ],
        );
        assert_eq!(
            dispatch_with(&keybinds, InputMode::Normal, prefixed(key('w')), true),
            vec![pressed_to_popup(translated(key('w')))]
        );
    }

    #[test]
    fn bound_keys_run_their_action_while_a_popup_is_open() {
        assert_eq!(
            dispatch(InputMode::Normal, prefixed(key('g'))),
            vec![PopupKeyAction::Route(switch_to(InputMode::Locked))]
        );
        assert_eq!(
            dispatch(InputMode::Normal, prefixed(key('d'))),
            vec![PopupKeyAction::Route(Action::Detach)]
        );
        assert_eq!(
            dispatch(InputMode::Pane, direct(key('h'))),
            vec![PopupKeyAction::Route(Action::MoveFocus {
                direction: zellij_utils::data::Direction::Left
            })]
        );
    }

    #[test]
    fn unbound_keys_in_the_base_mode_reach_the_popup() {
        assert_eq!(
            dispatch(InputMode::Normal, direct(key('a'))),
            vec![to_popup(key('a'))]
        );
        let esc = KeyWithModifier::new(BareKey::Esc);
        assert_eq!(
            dispatch(InputMode::Normal, direct(esc.clone())),
            vec![to_popup(esc)]
        );
    }

    #[test]
    fn locked_mode_sends_every_key_but_the_unlock_key_to_the_popup() {
        assert_eq!(
            dispatch(InputMode::Locked, prefixed(key('p'))),
            vec![deliver(
                vec![prefix(), press(key('p'))],
                Some(translated(key('p')))
            )]
        );
        assert_eq!(
            dispatch(InputMode::Locked, direct(key('x'))),
            vec![to_popup(key('x'))]
        );
        assert_eq!(
            dispatch(InputMode::Locked, prefixed(key('g'))),
            vec![PopupKeyAction::Route(switch_to(InputMode::Normal))]
        );
    }

    #[test]
    fn unbound_keys_in_a_non_base_mode_do_not_reach_the_popup() {
        assert_eq!(
            dispatch(InputMode::Pane, direct(key('q'))),
            vec![PopupKeyAction::Route(Action::NoOp)]
        );
    }

    #[test]
    fn close_pane_closes_the_popup_and_pane_only_actions_are_dropped() {
        assert_eq!(
            dispatch(InputMode::Pane, direct(key('x'))),
            vec![
                PopupKeyAction::ClosePopup,
                PopupKeyAction::Route(switch_to(InputMode::Normal))
            ]
        );
        assert_eq!(
            dispatch(InputMode::Pane, direct(key('f'))),
            vec![PopupKeyAction::Route(switch_to(InputMode::Normal))]
        );
        assert_eq!(dispatch(InputMode::Pane, direct(key('c'))), vec![]);
    }

    fn dispatch_to_popup_taking_all_keys(
        mode: InputMode,
        keystroke: Keystroke,
    ) -> Vec<PopupKeyAction> {
        key_dispatch(
            &keybinds(),
            &mode,
            InputMode::Normal,
            &keystroke,
            false,
            true,
            true,
        )
    }

    fn dispatch_in_passthrough(
        keystroke: Keystroke,
        has_focused_popup: bool,
    ) -> Vec<PopupKeyAction> {
        key_dispatch(
            &keybinds(),
            &InputMode::Normal,
            InputMode::Normal,
            &keystroke,
            true,
            has_focused_popup,
            false,
        )
    }

    #[test]
    fn a_popup_that_takes_all_keys_gets_bound_keys_in_every_mode() {
        let down = KeyWithModifier::new(BareKey::Down);
        for mode in [InputMode::Normal, InputMode::Pane, InputMode::Locked] {
            for key in [key('h'), down.clone()] {
                assert_eq!(
                    dispatch_to_popup_taking_all_keys(mode, direct(key.clone())),
                    vec![to_popup(key.clone())],
                    "{:?} {:?}",
                    mode,
                    key
                );
            }
            for c in ['p', 'g', 'z'] {
                let terminal = if mode == InputMode::Locked {
                    vec![prefix(), press(key(c))]
                } else {
                    vec![]
                };
                assert_eq!(
                    dispatch_to_popup_taking_all_keys(mode, prefixed(key(c))),
                    vec![deliver(terminal, Some(translated(key(c))))],
                    "{:?} {:?}",
                    mode,
                    c
                );
                assert_eq!(
                    dispatch_to_popup_taking_all_keys(mode, direct(ctrl(c))),
                    vec![deliver(vec![press(ctrl(c))], None)],
                    "{:?} {:?}",
                    mode,
                    c
                );
            }
            assert_eq!(
                dispatch_to_popup_taking_all_keys(mode, prefixed_press(prefix())),
                vec![pressed_to_popup(prefix())],
                "{:?}",
                mode
            );
        }
    }

    #[test]
    fn key_passthrough_without_a_popup_writes_every_key_as_it_is() {
        for key in [KeyWithModifier::prefix(), ctrl('g'), ctrl('p'), key('g')] {
            assert_eq!(
                dispatch_in_passthrough(direct(key.clone()), false),
                vec![write(key)]
            );
        }
    }

    #[test]
    fn a_client_in_key_passthrough_never_becomes_pending() {
        let mut pending = HashMap::new();
        for pressed in [prefix(), press(key('p')), prefix(), prefix()] {
            assert_eq!(
                advance_prefix(&mut pending, 1, pressed.clone(), true),
                (Some(Keystroke::Direct(pressed)), None)
            );
            assert!(pending.is_empty());
        }
    }

    #[test]
    fn passthrough_starting_while_pending_drops_the_prefix() {
        let mut pending = HashMap::new();
        assert_eq!(
            advance_prefix(&mut pending, 1, prefix(), false),
            (None, Some(true))
        );
        assert_eq!(
            advance_prefix(&mut pending, 1, press(key('p')), true),
            (Some(direct(key('p'))), Some(false))
        );
        assert!(pending.is_empty());
    }

    #[test]
    fn a_popup_focused_during_key_passthrough_follows_the_popup_rules() {
        assert_eq!(
            dispatch_in_passthrough(direct(ctrl('g')), true),
            vec![deliver(vec![press(ctrl('g'))], None)]
        );
        assert_eq!(
            dispatch_in_passthrough(prefixed(key('g')), true),
            vec![deliver(vec![], Some(translated(key('g'))))]
        );
        assert_eq!(
            dispatch_in_passthrough(direct(key('g')), true),
            vec![to_popup(key('g'))]
        );
        assert_eq!(
            dispatch_in_passthrough(prefixed_press(prefix()), true),
            vec![pressed_to_popup(prefix())]
        );
    }

    #[test]
    fn the_prefix_is_held_until_the_next_press_of_the_same_client() {
        let mut pending = HashMap::new();
        assert_eq!(
            advance_prefix(&mut pending, 1, prefix(), false),
            (None, Some(true))
        );
        assert_eq!(
            advance_prefix(&mut pending, 2, press(key('p')), false),
            (Some(direct(key('p'))), None)
        );
        assert_eq!(
            advance_prefix(&mut pending, 1, press(key('p')), false),
            (Some(prefixed(key('p'))), Some(false))
        );
        assert_eq!(
            advance_prefix(&mut pending, 1, press(key('p')), false),
            (Some(direct(key('p'))), None)
        );
    }

    #[test]
    fn only_ctrl_a_alone_is_the_prefix() {
        for key in [
            key('a'),
            ctrl('b'),
            ctrl('A'),
            ctrl('a').with_alt_modifier(),
            ctrl('a').with_shift_modifier(),
        ] {
            let mut pending = HashMap::new();
            assert_eq!(
                advance_prefix(&mut pending, 1, press(key.clone()), false),
                (Some(direct(key)), None)
            );
        }
    }

    #[test]
    fn the_prefix_twice_writes_one_ctrl_a_in_the_base_and_locked_modes() {
        for mode in [InputMode::Normal, InputMode::Locked] {
            assert_eq!(
                dispatch_without_popup(mode, prefixed_press(prefix())),
                vec![PopupKeyAction::Route(prefix().write_action())],
                "{:?}",
                mode
            );
            assert_eq!(
                dispatch(mode, prefixed_press(prefix())),
                vec![pressed_to_popup(prefix())],
                "{:?}",
                mode
            );
        }
    }

    #[test]
    fn the_prefix_twice_writes_nothing_in_other_modes() {
        for mode in [
            InputMode::Pane,
            InputMode::Tab,
            InputMode::Scroll,
            InputMode::RenameTab,
            InputMode::RenamePane,
            InputMode::RenameSession,
            InputMode::EnterSearch,
        ] {
            assert_eq!(
                dispatch_without_popup(mode, prefixed_press(prefix())),
                vec![PopupKeyAction::Route(Action::NoOp)],
                "{:?}",
                mode
            );
        }
    }

    #[test]
    fn a_ctrl_binding_is_run_by_the_key_without_ctrl_after_the_prefix() {
        let mut keybinds = keybinds();
        let normal = keybinds.0.get_mut(&InputMode::Normal).unwrap();
        let shift_i = ctrl('i').with_shift_modifier();
        let alt_x = ctrl('x').with_alt_modifier();
        normal.insert(shift_i, vec![Action::Detach]);
        normal.insert(alt_x, vec![Action::Quit]);
        normal.insert(ctrl('a'), vec![Action::ToggleTab]);
        let run = |pressed: KeyWithModifier| {
            dispatch_with(&keybinds, InputMode::Normal, prefixed(pressed), false)
        };
        for shifted in [key('I'), key('i').with_shift_modifier()] {
            assert_eq!(run(shifted), vec![PopupKeyAction::Route(Action::Detach)]);
        }
        assert_eq!(
            run(key('x').with_alt_modifier()),
            vec![PopupKeyAction::Route(Action::Quit)]
        );
        assert_eq!(
            run(key('a')),
            vec![PopupKeyAction::Route(Action::ToggleTab)]
        );
    }

    #[test]
    fn an_unbound_key_after_the_prefix_reaches_plugins_with_ctrl_and_no_terminal() {
        assert_eq!(
            dispatch_without_popup(InputMode::Normal, prefixed(key('z'))),
            vec![deliver(vec![], Some(translated(key('z'))))]
        );
        assert_eq!(translated(key('z')).key, ctrl('z'));
        assert_eq!(translated(key('z')).raw_bytes, vec![26]);
    }

    #[test]
    fn locked_mode_sends_both_presses_to_a_terminal_when_the_key_is_unbound() {
        let pressed = PressedKey {
            raw_bytes: b"\x1b[122u".to_vec(),
            is_kitty_keyboard_protocol: true,
            ..press(key('z'))
        };
        assert_eq!(
            dispatch_without_popup(InputMode::Locked, prefixed_press(pressed.clone())),
            vec![deliver(vec![prefix(), pressed], Some(translated(key('z'))))]
        );
    }

    #[test]
    fn unbound_keys_after_the_prefix_do_nothing_in_other_modes() {
        for mode in [
            InputMode::Pane,
            InputMode::Tab,
            InputMode::RenameTab,
            InputMode::RenamePane,
            InputMode::RenameSession,
            InputMode::EnterSearch,
        ] {
            for pressed in [key('z'), ctrl('p')] {
                assert_eq!(
                    dispatch_without_popup(mode, prefixed(pressed)),
                    vec![PopupKeyAction::Route(Action::NoOp)],
                    "{:?}",
                    mode
                );
            }
        }
    }

    #[test]
    fn esc_after_the_prefix_only_cancels_it() {
        let keybinds = keybinds_with_esc_and_enter_bound();
        let esc = KeyWithModifier::new(BareKey::Esc);
        for mode in [InputMode::Normal, InputMode::Pane, InputMode::EnterSearch] {
            for has_focused_popup in [false, true] {
                assert_eq!(
                    dispatch_with(&keybinds, mode, prefixed(esc.clone()), has_focused_popup),
                    vec![],
                    "{:?}",
                    mode
                );
            }
        }
        assert_eq!(
            dispatch_with(&keybinds, InputMode::Locked, prefixed(esc.clone()), false),
            vec![deliver(vec![prefix(), press(esc)], None)]
        );
    }

    #[test]
    fn a_ctrl_key_after_the_prefix_is_not_the_binding() {
        assert_eq!(
            dispatch_without_popup(InputMode::Normal, prefixed(ctrl('p'))),
            vec![deliver(vec![], None)]
        );
        assert_eq!(
            dispatch_without_popup(InputMode::Locked, prefixed(ctrl('g'))),
            vec![deliver(vec![prefix(), press(ctrl('g'))], None)]
        );
        assert_eq!(
            dispatch(InputMode::Normal, prefixed(ctrl('p'))),
            vec![deliver(vec![], None)]
        );
    }

    #[test]
    fn a_ctrl_key_without_the_prefix_never_runs_a_binding() {
        for (mode, c) in [
            (InputMode::Normal, 'g'),
            (InputMode::Normal, 'p'),
            (InputMode::Normal, 'd'),
            (InputMode::Locked, 'g'),
        ] {
            assert_eq!(
                dispatch_without_popup(mode, direct(ctrl(c))),
                vec![deliver(vec![press(ctrl(c))], None)],
                "{:?} {}",
                mode,
                c
            );
        }
    }

    #[test]
    fn a_ctrl_key_without_the_prefix_does_nothing_in_other_modes() {
        let mut keybinds = keybinds();
        keybinds
            .0
            .get_mut(&InputMode::Pane)
            .unwrap()
            .insert(ctrl('c'), vec![switch_to(InputMode::Normal)]);
        for mode in [
            InputMode::Pane,
            InputMode::Tab,
            InputMode::RenameTab,
            InputMode::RenamePane,
            InputMode::RenameSession,
            InputMode::EnterSearch,
        ] {
            assert_eq!(
                dispatch_with(&keybinds, mode, direct(ctrl('c')), false),
                vec![PopupKeyAction::Route(Action::NoOp)],
                "{:?}",
                mode
            );
        }
    }

    #[test]
    fn the_backspace_byte_still_deletes_in_text_input_modes() {
        let backspace = press_bytes(ctrl('h'), &[8]);
        for (mode, action) in [
            (
                InputMode::RenameTab,
                Action::TabNameInput { input: vec![8] },
            ),
            (
                InputMode::RenamePane,
                Action::PaneNameInput { input: vec![8] },
            ),
            (
                InputMode::RenameSession,
                Action::SessionNameInput { input: vec![8] },
            ),
            (
                InputMode::EnterSearch,
                Action::SearchInput { input: vec![8] },
            ),
        ] {
            assert_eq!(
                dispatch_without_popup(mode, Keystroke::Direct(backspace.clone())),
                vec![PopupKeyAction::Route(action)]
            );
        }
    }

    #[test]
    fn a_line_feed_is_ctrl_j_and_needs_the_prefix_to_run_its_binding() {
        let mut keybinds = keybinds();
        keybinds
            .0
            .get_mut(&InputMode::Normal)
            .unwrap()
            .insert(ctrl('j'), vec![Action::Detach]);
        let line_feed = press_bytes(KeyWithModifier::new(BareKey::Enter), &[10]);
        assert_eq!(
            dispatch_with(
                &keybinds,
                InputMode::Normal,
                Keystroke::Direct(line_feed.clone()),
                false
            ),
            vec![deliver(vec![press_bytes(ctrl('j'), &[10])], None)]
        );
        assert_eq!(
            dispatch_with(
                &keybinds,
                InputMode::Normal,
                prefixed_press(press_bytes(key('j'), b"j")),
                false
            ),
            vec![PopupKeyAction::Route(Action::Detach)]
        );
        assert_eq!(
            dispatch_with(
                &keybinds,
                InputMode::Normal,
                Keystroke::Direct(line_feed),
                true
            ),
            vec![to_popup_with_bytes(BareKey::Enter, &[10])]
        );
    }

    fn to_popup_with_bytes(bare_key: BareKey, raw_bytes: &[u8]) -> PopupKeyAction {
        pressed_to_popup(press_bytes(KeyWithModifier::new(bare_key), raw_bytes))
    }

    #[test]
    fn without_a_popup_every_action_is_routed_as_is() {
        assert_eq!(
            dispatch_without_popup(InputMode::Pane, direct(key('f'))),
            vec![
                PopupKeyAction::Route(Action::ToggleFocusFullscreen),
                PopupKeyAction::Route(switch_to(InputMode::Normal))
            ]
        );
    }

    #[test]
    fn action_rules_while_a_popup_is_open() {
        use PopupActionRule::*;
        let cases = vec![
            (Action::WriteChars { chars: "a".into() }, ToPopup),
            (Action::ScrollUp, ScrollPopup(PopupScroll::Up(1))),
            (
                Action::PageScrollDown,
                ScrollPopup(PopupScroll::Down(POPUP_PAGE_LINES)),
            ),
            (Action::SearchInput { input: vec![1] }, Ignore),
            (
                Action::MoveScrollCursor {
                    motion: ScrollCursorMotion::Up,
                },
                ScrollPopup(PopupScroll::Up(1)),
            ),
            (
                Action::MoveScrollCursor {
                    motion: ScrollCursorMotion::Down,
                },
                ScrollPopup(PopupScroll::Down(1)),
            ),
            (
                Action::MoveScrollCursor {
                    motion: ScrollCursorMotion::Left,
                },
                Ignore,
            ),
            (
                Action::ToggleScrollSelection {
                    kind: zellij_utils::data::ScrollSelectionKind::Line,
                },
                Ignore,
            ),
            (Action::YankScrollSelection, Ignore),
            (Action::CancelScrollSelection, Underneath),
            (Action::CloseFocus, ClosePopup),
            (Action::GoToNextTab, Underneath),
            (
                Action::NewPane {
                    direction: None,
                    pane_name: None,
                    start_suppressed: false,
                },
                Underneath,
            ),
            (Action::Detach, Underneath),
            (Action::Quit, Underneath),
            (Action::FocusNextPane, Underneath),
            (switch_to(InputMode::Pane), Underneath),
            (switch_to(InputMode::RenameTab), Ignore),
            (switch_to(InputMode::RenameSession), Ignore),
            (switch_to(InputMode::EnterSearch), Ignore),
            (Action::ToggleFocusFullscreen, Ignore),
            (Action::TogglePaneEmbedOrFloating, Ignore),
            (Action::TogglePanePinned, Ignore),
            (Action::ToggleMirrorResize, Ignore),
            (
                Action::Resize {
                    resize: zellij_utils::data::Resize::Increase,
                    direction: None,
                },
                Ignore,
            ),
            (Action::MovePane { direction: None }, Ignore),
            (Action::TogglePaneInGroup, Ignore),
            (Action::TabNameInput { input: vec![0] }, Ignore),
            (Action::SessionNameInput { input: vec![0] }, Ignore),
            (Action::UndoRenameSession, Ignore),
            (
                Action::SkipConfirm {
                    action: Box::new(Action::CloseFocus),
                },
                ClosePopup,
            ),
        ];
        for (action, rule) in cases {
            assert_eq!(popup_action_rule(&action), rule, "{:?}", action);
        }
    }
}
