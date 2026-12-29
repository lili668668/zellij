use crate::compact_bar::action_types::ActionType;
use crate::scroll_hints::{
    jump_hints, jump_is_shown, pressed_twice_label, selection_hints, shown_selection, yank_key,
};
use std::collections::HashSet;
use zellij_tile::prelude::actions::{Action, SearchOption};
use zellij_tile::prelude::*;

pub const PRESSED_KEY_SEPARATOR: &str = " + ";
pub const BACK_DESCRIPTION: &str = "Back";
const SHORTEST_TAB_RANGE: usize = 3;

type Binding = (KeyWithModifier, Vec<Action>);

fn base_mode(mode_info: &ModeInfo) -> InputMode {
    mode_info.base_mode.unwrap_or(InputMode::Normal)
}

pub fn is_ribbon_mode(mode_info: &ModeInfo, mode: InputMode) -> bool {
    mode == InputMode::Normal && base_mode(mode_info) == InputMode::Normal
}

fn sorted_keybinds(mode_info: &ModeInfo, mode: InputMode) -> Vec<Binding> {
    let mut bindings = mode_info.get_keybinds_for_mode(mode);
    bindings.sort_by(|(left, _), (right, _)| left.cmp(right));
    bindings
}

fn is_back(mode_info: &ModeInfo, mode: InputMode, actions: &[Action]) -> bool {
    let base = base_mode(mode_info);
    mode != base && matches!(actions, [Action::SwitchToMode { input_mode }] if *input_mode == base)
}

pub(crate) fn toggles_mode_hints(actions: &[Action]) -> bool {
    matches!(actions.first(), Some(Action::ToggleModeHints))
}

fn bracketed(text: &str, should_add_brackets_to_keys: bool) -> String {
    if should_add_brackets_to_keys {
        format!(
            "<{}>",
            text.split(PRESSED_KEY_SEPARATOR)
                .collect::<Vec<_>>()
                .join("> <")
        )
    } else {
        text.to_owned()
    }
}

fn tab_number(binding: &Binding) -> Option<u32> {
    let (key, actions) = binding;
    let BareKey::Char(character) = key.bare_key else {
        return None;
    };
    match actions.first() {
        Some(Action::GoToTab { index })
            if key.key_modifiers.is_empty() && character.to_digit(10) == Some(*index) =>
        {
            Some(*index)
        },
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TooltipKeyChunk {
    pub text: String,
    pub actions: Option<Vec<Action>>,
}

impl TooltipKeyChunk {
    pub fn plain(text: &str) -> Self {
        TooltipKeyChunk {
            text: text.to_owned(),
            actions: None,
        }
    }
    fn key(text: String, actions: Vec<Action>) -> Self {
        TooltipKeyChunk {
            text,
            actions: Some(actions),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TooltipEntry {
    pub chunks: Vec<TooltipKeyChunk>,
    pub description: String,
}

impl TooltipEntry {
    pub fn toggles_mode_hints(&self) -> bool {
        self.chunks
            .iter()
            .filter_map(|chunk| chunk.actions.as_deref())
            .any(toggles_mode_hints)
    }

    pub fn key_text(&self) -> String {
        self.chunks.iter().map(|c| c.text.as_str()).collect()
    }

    pub fn description_actions(&self) -> Option<Vec<Action>> {
        let mut actions = self.chunks.iter().filter_map(|c| c.actions.as_ref());
        let first = actions.next()?;
        if actions.all(|other| other == first) {
            Some(first.clone())
        } else {
            None
        }
    }

    pub fn chunk_ranges(&self) -> Vec<(usize, usize, &TooltipKeyChunk)> {
        let mut ranges = vec![];
        let mut start = 0;
        for chunk in &self.chunks {
            let end = start + chunk.text.chars().count();
            ranges.push((start, end, chunk));
            start = end;
        }
        ranges
    }

    pub fn column_ranges(&self) -> Vec<(usize, usize, &TooltipKeyChunk)> {
        let mut ranges = vec![];
        let mut start = 0;
        for chunk in &self.chunks {
            let end = start + zellij_tile::graphemes::display_width(&chunk.text);
            ranges.push((start, end, chunk));
            start = end;
        }
        ranges
    }
}

pub struct KeybindProcessor;

impl KeybindProcessor {
    fn action_type_order(mode: InputMode) -> Vec<ActionType> {
        let switch = ActionType::SwitchToMode;
        let other = |description: &str| ActionType::Other(description.to_owned());
        match mode {
            InputMode::Locked => vec![switch(InputMode::Normal)],
            InputMode::Normal => vec![
                switch(InputMode::Locked),
                switch(InputMode::Pane),
                switch(InputMode::Tab),
                switch(InputMode::Resize),
                switch(InputMode::Move),
                switch(InputMode::Scroll),
                switch(InputMode::Session),
                ActionType::Quit,
            ],
            InputMode::Pane => vec![
                ActionType::NewPaneWithoutDirection,
                ActionType::MoveFocus,
                ActionType::CloseFocus,
                switch(InputMode::RenamePane),
                ActionType::ToggleFocusFullscreen,
                ActionType::ToggleFloatingPanes,
                ActionType::TogglePaneEmbedOrFloating,
                ActionType::ToggleBars,
                ActionType::NewStackedPane,
                ActionType::ToggleStackListOrientation,
                ActionType::NewPaneWithDirection,
            ],
            InputMode::Tab => vec![
                ActionType::GoToAdjacentTab,
                ActionType::NewTab,
                ActionType::CloseTab,
                switch(InputMode::RenameTab),
                ActionType::ToggleActiveSyncTab,
                ActionType::BreakPane,
                ActionType::BreakPaneLeftOrRight,
                ActionType::ToggleTab,
            ],
            InputMode::Resize => vec![
                ActionType::ResizeAny,
                ActionType::ResizeIncrease,
                ActionType::ResizeDecrease,
            ],
            InputMode::Move => vec![ActionType::MovePaneWithDirection],
            InputMode::Scroll => vec![
                ActionType::MoveScrollCursor,
                ActionType::ToggleScrollSelection,
                ActionType::CopyLine,
                ActionType::JumpToText,
                switch(InputMode::EnterSearch),
                ActionType::Scroll,
                ActionType::HalfPageScroll,
                ActionType::PageScroll,
                ActionType::EditScrollback,
            ],
            InputMode::Search => vec![
                ActionType::MoveScrollCursor,
                ActionType::ToggleScrollSelection,
                ActionType::CopyLine,
                ActionType::JumpToText,
                switch(InputMode::EnterSearch),
                ActionType::Scroll,
                ActionType::PageScroll,
                ActionType::HalfPageScroll,
                ActionType::Search,
                other(ActionType::search_toggle_description(
                    &SearchOption::CaseSensitivity,
                )),
                other(ActionType::search_toggle_description(&SearchOption::Wrap)),
                other(ActionType::search_toggle_description(
                    &SearchOption::WholeWord,
                )),
            ],
            InputMode::Session => vec![
                ActionType::Inbox,
                ActionType::Detach,
                switch(InputMode::RenameSession),
                ActionType::SessionManager,
                ActionType::PluginManager,
                ActionType::Configuration,
                ActionType::About,
            ],
            InputMode::EnterSearch
            | InputMode::RenameTab
            | InputMode::RenamePane
            | InputMode::RenameSession
            | InputMode::Prompt
            | InputMode::Tmux => Vec::new(),
        }
    }

    fn group_by_action_type(bindings: Vec<Binding>) -> Vec<(ActionType, Vec<Binding>)> {
        let mut groups: Vec<(ActionType, Vec<Binding>)> = Vec::new();
        for binding in bindings {
            let action_type = match binding.1.first() {
                Some(Action::NoOp) | None => continue,
                Some(action) => ActionType::from_action(action),
            };
            match groups.iter_mut().find(|(other, _)| *other == action_type) {
                Some((_, grouped)) => grouped.push(binding),
                None => groups.push((action_type, vec![binding])),
            }
        }
        groups
    }

    fn find_predetermined_actions(mode_info: &ModeInfo, mode: InputMode) -> Vec<TooltipEntry> {
        let mut groups = Self::group_by_action_type(sorted_keybinds(mode_info, mode));
        Self::action_type_order(mode)
            .into_iter()
            .filter_map(|action_type| {
                let index = groups.iter().position(|(other, _)| *other == action_type)?;
                let (action_type, bindings) = groups.remove(index);
                Some(Self::entry_for(mode_info, mode, action_type, bindings))
            })
            .collect()
    }

    fn mode_bindings(mode_info: &ModeInfo, mode: InputMode) -> Vec<Binding> {
        let shared: Vec<Binding> = [base_mode(mode_info), InputMode::Normal]
            .into_iter()
            .filter(|other| *other != mode)
            .flat_map(|other| mode_info.get_keybinds_for_mode(other))
            .collect();
        sorted_keybinds(mode_info, mode)
            .into_iter()
            .filter(|binding| {
                is_back(mode_info, mode, &binding.1)
                    || toggles_mode_hints(&binding.1)
                    || !shared.contains(binding)
            })
            .collect()
    }

    fn keybinding_entries(
        mode_info: &ModeInfo,
        mode: InputMode,
        bindings: Vec<Binding>,
    ) -> Vec<TooltipEntry> {
        let (back, others): (Vec<Binding>, Vec<Binding>) = bindings
            .into_iter()
            .partition(|(_, actions)| is_back(mode_info, mode, actions));
        let order = Self::action_type_order(mode);
        let mut groups = Self::group_by_action_type(others);
        groups.sort_by_key(|(action_type, _)| {
            if *action_type == ActionType::ToggleModeHints {
                return usize::MAX;
            }
            order
                .iter()
                .position(|listed| listed == action_type)
                .unwrap_or(order.len())
        });
        let mut entries: Vec<TooltipEntry> = groups
            .into_iter()
            .map(|(action_type, bindings)| Self::entry_for(mode_info, mode, action_type, bindings))
            .collect();
        entries.extend(Self::back_entry(back));
        entries
    }

    fn entry_for(
        mode_info: &ModeInfo,
        mode: InputMode,
        action_type: ActionType,
        mut bindings: Vec<Binding>,
    ) -> TooltipEntry {
        bindings.sort_by_key(|(key, actions)| {
            (
                actions.first().map(ActionType::rank_within_type),
                key.clone(),
            )
        });
        let is_ribbon = is_ribbon_mode(mode_info, mode);
        let brackets = !is_ribbon;
        let is_selecting = mode == mode_info.mode && shown_selection(mode_info).is_some();
        let mut description = action_type.description(mode);
        let chunks = match action_type {
            ActionType::GoToTab => Self::tab_chunks(bindings),
            ActionType::MoveCursorByWord => Self::separate_chunks(
                &Self::labelled(&Self::word_motion_bindings(bindings)),
                brackets,
            ),
            ActionType::MoveCursorByLongWord
            | ActionType::MoveCursorWithinLine
            | ActionType::MoveCursorToScrollbackEnd
            | ActionType::MoveCursorWithinViewport => {
                Self::separate_chunks(&Self::labelled(&bindings), brackets)
            },
            ActionType::CopyLine if is_selecting => {
                description = "Copy".to_owned();
                Self::group_key_chunks(&Self::labelled(&bindings), brackets, false)
            },
            ActionType::CopyLine => {
                let mut keys = Self::pressed_twice(&bindings);
                if keys.is_empty() {
                    keys = Self::labelled(&bindings);
                }
                Self::group_key_chunks(&keys, brackets, false)
            },
            _ => {
                let is_switching_to_locked =
                    is_ribbon && action_type == ActionType::SwitchToMode(InputMode::Locked);
                Self::group_key_chunks(&Self::labelled(&bindings), brackets, is_switching_to_locked)
            },
        };
        TooltipEntry {
            chunks,
            description,
        }
    }

    fn word_motion_bindings(mut bindings: Vec<Binding>) -> Vec<Binding> {
        let alt = |bare_key| KeyWithModifier::new(bare_key).with_alt_modifier();
        let doubles = [
            (alt(BareKey::Char('b')), alt(BareKey::Left)),
            (alt(BareKey::Char('f')), alt(BareKey::Right)),
        ];
        let all_bindings = bindings.clone();
        bindings.retain(|(key, actions)| {
            !doubles.iter().any(|(letter, arrow)| {
                key == letter
                    && all_bindings
                        .iter()
                        .any(|(other, other_actions)| other == arrow && other_actions == actions)
            })
        });
        bindings.sort_by_key(|(key, _)| (!key.key_modifiers.is_empty()).then(|| key.clone()));
        bindings
    }

    fn labelled(bindings: &[Binding]) -> Vec<(String, Vec<Action>)> {
        bindings
            .iter()
            .map(|(key, actions)| match actions.first() {
                Some(Action::MoveScrollCursor {
                    motion: ScrollCursorMotion::ScrollbackTopOnDoublePress,
                }) => (
                    pressed_twice_label(key, PRESSED_KEY_SEPARATOR),
                    [actions.as_slice(), actions.as_slice()].concat(),
                ),
                _ => (key.pressed_label(PRESSED_KEY_SEPARATOR), actions.clone()),
            })
            .collect()
    }

    fn separate_chunks(
        keys: &[(String, Vec<Action>)],
        should_add_brackets_to_keys: bool,
    ) -> Vec<TooltipKeyChunk> {
        let mut chunks = Vec::new();
        for (index, (key, actions)) in keys.iter().enumerate() {
            if index > 0 {
                chunks.push(TooltipKeyChunk::plain("/"));
            }
            chunks.push(TooltipKeyChunk::key(
                bracketed(key, should_add_brackets_to_keys),
                actions.clone(),
            ));
        }
        chunks
    }

    fn tab_chunks(bindings: Vec<Binding>) -> Vec<TooltipKeyChunk> {
        let (mut numbered, others): (Vec<Binding>, Vec<Binding>) = bindings
            .into_iter()
            .partition(|binding| tab_number(binding).is_some());
        numbered.sort_by_key(tab_number);
        let mut groups: Vec<Vec<TooltipKeyChunk>> = Vec::new();
        let mut remaining = numbered.as_slice();
        while !remaining.is_empty() {
            let run_length = 1 + remaining
                .windows(2)
                .take_while(|pair| tab_number(&pair[1]) == tab_number(&pair[0]).map(|n| n + 1))
                .count();
            let (run, rest) = remaining.split_at(run_length);
            let keys = Self::labelled(run);
            match (keys.first(), keys.last()) {
                (Some((first, first_actions)), Some((last, last_actions)))
                    if run.len() >= SHORTEST_TAB_RANGE =>
                {
                    groups.push(vec![
                        TooltipKeyChunk::plain("<"),
                        TooltipKeyChunk::key(first.clone(), first_actions.clone()),
                        TooltipKeyChunk::plain("-"),
                        TooltipKeyChunk::key(last.clone(), last_actions.clone()),
                        TooltipKeyChunk::plain(">"),
                    ])
                },
                _ => groups.push(Self::separate_chunks(&keys, true)),
            }
            remaining = rest;
        }
        if !others.is_empty() {
            groups.push(Self::separate_chunks(&Self::labelled(&others), true));
        }
        groups.join(&TooltipKeyChunk::plain("/"))
    }

    fn back_entry(mut bindings: Vec<Binding>) -> Option<TooltipEntry> {
        if bindings.is_empty() {
            return None;
        }
        bindings.sort_by_key(|(key, _)| {
            let rank = match key.bare_key {
                BareKey::Enter if key.key_modifiers.is_empty() => 0,
                BareKey::Esc if key.key_modifiers.is_empty() => 1,
                _ => 2,
            };
            (rank, key.clone())
        });
        Some(TooltipEntry {
            chunks: Self::separate_chunks(&Self::labelled(&bindings), true),
            description: BACK_DESCRIPTION.to_owned(),
        })
    }

    fn pressed_twice(keybinds: &[Binding]) -> Vec<(String, Vec<Action>)> {
        yank_key(keybinds)
            .map(|key| {
                (
                    pressed_twice_label(&key, PRESSED_KEY_SEPARATOR),
                    vec![Action::YankScrollSelection; 2],
                )
            })
            .into_iter()
            .collect()
    }

    fn selection_entries(mode_info: &ModeInfo, mode: InputMode) -> Vec<TooltipEntry> {
        let keybinds = mode_info.get_keybinds_for_mode(mode);
        selection_hints(&keybinds)
            .into_iter()
            .filter_map(|(description, _, keys)| {
                let key = keys.first()?;
                let (_, actions) = keybinds.iter().find(|(bound_key, _)| bound_key == key)?;
                let chunks = Self::group_key_chunks(
                    &[(key.pressed_label(PRESSED_KEY_SEPARATOR), actions.clone())],
                    true,
                    false,
                );
                Some(TooltipEntry {
                    chunks,
                    description,
                })
            })
            .collect()
    }

    fn selection_mode_entries(mode_info: &ModeInfo, mode: InputMode) -> Vec<TooltipEntry> {
        let listed_keys: Vec<KeyWithModifier> =
            selection_hints(&mode_info.get_keybinds_for_mode(mode))
                .into_iter()
                .flat_map(|(_, _, keys)| keys)
                .collect();
        let remaining = Self::mode_bindings(mode_info, mode)
            .into_iter()
            .filter(|(key, _)| !listed_keys.contains(key))
            .collect();
        let mut entries = Self::selection_entries(mode_info, mode);
        entries.extend(Self::keybinding_entries(mode_info, mode, remaining));
        entries
    }

    fn jump_entries() -> Vec<TooltipEntry> {
        jump_hints()
            .into_iter()
            .map(|(description, _, keys)| {
                let chunks = keys
                    .iter()
                    .map(|key| {
                        TooltipKeyChunk::plain(&format!(
                            "<{}>",
                            key.pressed_label(PRESSED_KEY_SEPARATOR)
                        ))
                    })
                    .collect();
                TooltipEntry {
                    chunks,
                    description,
                }
            })
            .collect()
    }

    pub fn group_key_chunks(
        keys: &[(String, Vec<Action>)],
        should_add_brackets_to_keys: bool,
        is_switching_to_locked: bool,
    ) -> Vec<TooltipKeyChunk> {
        if keys.is_empty() {
            return Vec::new();
        }

        let filtered_keys: Vec<(String, Vec<Action>)> = if is_switching_to_locked {
            let non_esc_enter_keys: Vec<(String, Vec<Action>)> = keys
                .iter()
                .filter(|(k, _)| k.as_str() != "ESC" && k.as_str() != "ENTER")
                .cloned()
                .collect();

            if non_esc_enter_keys.is_empty() {
                keys.to_vec()
            } else {
                non_esc_enter_keys
            }
        } else {
            keys.to_vec()
        };

        if filtered_keys.len() == 1 {
            let (key, actions) = &filtered_keys[0];
            return vec![TooltipKeyChunk::key(
                bracketed(key, should_add_brackets_to_keys),
                actions.clone(),
            )];
        }

        let mut arrow_keys: Vec<(&'static str, Vec<Action>)> = Vec::new();
        let mut hjkl_lower: Vec<(&'static str, Vec<Action>)> = Vec::new();
        let mut hjkl_upper: Vec<(&'static str, Vec<Action>)> = Vec::new();
        let mut square_bracket_keys: Vec<(&'static str, Vec<Action>)> = Vec::new();
        let mut plus_minus_keys: Vec<(&'static str, Vec<Action>)> = Vec::new();
        let mut pgup_pgdown: Vec<(&'static str, Vec<Action>)> = Vec::new();
        let mut other_keys: Vec<TooltipKeyChunk> = Vec::new();

        for (key, actions) in &filtered_keys {
            let actions = actions.clone();
            match key.as_str() {
                "Left" | "←" => arrow_keys.push(("←", actions)),
                "Down" | "↓" => arrow_keys.push(("↓", actions)),
                "Up" | "↑" => arrow_keys.push(("↑", actions)),
                "Right" | "→" => arrow_keys.push(("→", actions)),
                "h" => hjkl_lower.push(("h", actions)),
                "j" => hjkl_lower.push(("j", actions)),
                "k" => hjkl_lower.push(("k", actions)),
                "l" => hjkl_lower.push(("l", actions)),
                "H" => hjkl_upper.push(("H", actions)),
                "J" => hjkl_upper.push(("J", actions)),
                "K" => hjkl_upper.push(("K", actions)),
                "L" => hjkl_upper.push(("L", actions)),
                "[" => square_bracket_keys.push(("[", actions)),
                "]" => square_bracket_keys.push(("]", actions)),
                "+" => plus_minus_keys.push(("+", actions)),
                "-" => plus_minus_keys.push(("-", actions)),
                "=" => plus_minus_keys.push(("=", actions)),
                "PgUp" => pgup_pgdown.push(("PgUp", actions)),
                "PgDn" => pgup_pgdown.push(("PgDn", actions)),
                _ => other_keys.push(TooltipKeyChunk::key(
                    bracketed(key, should_add_brackets_to_keys),
                    actions,
                )),
            }
        }

        let mut groups: Vec<Vec<TooltipKeyChunk>> = Vec::new();
        let mut add_group =
            |mut keys: Vec<(&'static str, Vec<Action>)>, order: &[&str], separator: &str| {
                if keys.is_empty() {
                    return;
                }
                Self::sort_by_order(&mut keys, order);
                if order.contains(&"+")
                    && keys.iter().any(|(k, _)| *k == "+")
                    && keys.iter().any(|(k, _)| *k == "=")
                {
                    keys.retain(|(k, _)| *k != "=");
                }
                let mut chunks = Vec::new();
                if should_add_brackets_to_keys {
                    chunks.push(TooltipKeyChunk::plain("<"));
                }
                for (index, (key, actions)) in keys.into_iter().enumerate() {
                    if index > 0 && !separator.is_empty() {
                        chunks.push(TooltipKeyChunk::plain(separator));
                    }
                    chunks.push(TooltipKeyChunk::key(key.to_owned(), actions));
                }
                if should_add_brackets_to_keys {
                    chunks.push(TooltipKeyChunk::plain(">"));
                }
                groups.push(chunks);
            };

        add_group(hjkl_lower, &["h", "j", "k", "l"], "");
        add_group(hjkl_upper, &["H", "J", "K", "L"], "");
        add_group(arrow_keys, &["←", "↓", "↑", "→"], "");
        add_group(square_bracket_keys, &["[", "]"], "");
        add_group(plus_minus_keys, &["+", "-"], "");
        add_group(pgup_pgdown, &["PgUp", "PgDn"], "|");

        if !other_keys.is_empty() {
            let mut chunks = Vec::new();
            for (index, chunk) in other_keys.into_iter().enumerate() {
                if index > 0 {
                    chunks.push(TooltipKeyChunk::plain("/"));
                }
                chunks.push(chunk);
            }
            groups.push(chunks);
        }

        let mut result = Vec::new();
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                result.push(TooltipKeyChunk::plain("/"));
            }
            result.extend(group);
        }
        result
    }

    fn sort_by_order(keys: &mut Vec<(&'static str, Vec<Action>)>, order: &[&str]) {
        let mut seen = HashSet::new();
        keys.retain(|(key, _)| seen.insert(*key));
        keys.sort_by_key(|(key, _)| {
            order
                .iter()
                .position(|candidate| candidate == key)
                .unwrap_or(usize::MAX)
        });
    }

    pub fn get_tooltip_entries(mode_info: &ModeInfo, mode: InputMode) -> Vec<TooltipEntry> {
        if jump_is_shown(mode_info) && mode == mode_info.mode {
            return Self::jump_entries();
        }
        if shown_selection(mode_info).is_some() && mode == mode_info.mode {
            return Self::selection_mode_entries(mode_info, mode);
        }
        match mode {
            InputMode::Prompt => Vec::new(),
            InputMode::Locked => Self::find_predetermined_actions(mode_info, mode),
            _ if is_ribbon_mode(mode_info, mode) => {
                Self::find_predetermined_actions(mode_info, mode)
            },
            _ => Self::keybinding_entries(mode_info, mode, Self::mode_bindings(mode_info, mode)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn focus(direction: Direction) -> Vec<Action> {
        vec![Action::MoveFocus { direction }]
    }

    fn texts(chunks: &[TooltipKeyChunk]) -> Vec<&str> {
        chunks.iter().map(|c| c.text.as_str()).collect()
    }

    fn bound(text: &str, actions: &[Action]) -> Binding {
        (text.parse().unwrap(), actions.to_vec())
    }

    fn switch(input_mode: InputMode) -> Action {
        Action::SwitchToMode { input_mode }
    }

    fn mode_info(mode: InputMode, keybinds: Vec<(InputMode, Vec<Binding>)>) -> ModeInfo {
        ModeInfo {
            mode,
            base_mode: Some(InputMode::Normal),
            keybinds,
            ..Default::default()
        }
    }

    fn listing(mode_info: &ModeInfo) -> Vec<String> {
        KeybindProcessor::get_tooltip_entries(mode_info, mode_info.mode)
            .iter()
            .map(|entry| format!("{} - {}", entry.key_text(), entry.description))
            .collect()
    }

    fn move_by(motion: ScrollCursorMotion) -> [Action; 1] {
        [Action::MoveScrollCursor { motion }]
    }

    fn word_keys(keys: &[(&str, ScrollCursorMotion)]) -> Vec<String> {
        let keys = keys
            .iter()
            .map(|(key, motion)| bound(key, &move_by(*motion)))
            .collect();
        listing(&mode_info(
            InputMode::Search,
            vec![(InputMode::Search, keys)],
        ))
    }

    #[test]
    fn alt_b_and_f_are_hidden_when_the_alt_arrows_move_the_same_way() {
        let next = ScrollCursorMotion::NextWordStart;
        let previous = ScrollCursorMotion::PreviousWordStart;
        assert_eq!(
            word_keys(&[
                ("Alt f", next),
                ("Alt b", previous),
                ("Alt Right", next),
                ("Alt Left", previous),
                ("e", ScrollCursorMotion::NextWordEnd),
                ("b", previous),
                ("w", next),
            ]),
            ["<w>/<b>/<e>/<Alt ←>/<Alt →> - Move by word"]
        );
    }

    #[test]
    fn alt_b_and_f_are_listed_when_the_alt_arrows_do_something_else() {
        let next = ScrollCursorMotion::NextWordStart;
        let previous = ScrollCursorMotion::PreviousWordStart;
        assert_eq!(
            word_keys(&[("Alt b", previous), ("Alt f", next)]),
            ["<Alt b>/<Alt f> - Move by word"]
        );
        assert_eq!(
            word_keys(&[("Alt b", previous), ("Alt f", next), ("Alt Left", previous)]),
            ["<Alt ←>/<Alt f> - Move by word"]
        );
        assert_eq!(
            word_keys(&[
                ("Alt b", previous),
                ("Alt f", next),
                ("Alt Left", next),
                ("Alt Right", previous),
            ]),
            ["<Alt ←>/<Alt →>/<Alt b>/<Alt f> - Move by word"]
        );
    }

    fn run(command: &str, args: &[&str]) -> Action {
        Action::Run {
            command: actions::RunCommandAction {
                command: command.into(),
                args: args.iter().map(|arg| arg.to_string()).collect(),
                ..Default::default()
            },
            near_current_pane: false,
            no_focus: false,
        }
    }

    #[test]
    fn keys_the_user_bound_are_listed_after_the_known_ones_in_key_order() {
        let keys = vec![
            bound("z", &[Action::TogglePaneFrames]),
            bound("b", &[run("/usr/bin/htop", &[])]),
            bound("x", &[Action::CloseFocus]),
            bound("a", &[run("git", &["log"])]),
        ];
        let pane = mode_info(InputMode::Pane, vec![(InputMode::Pane, keys)]);
        assert_eq!(
            listing(&pane),
            [
                "<x> - Close pane",
                "<a> - Run git log",
                "<b> - Run htop",
                "<z> - Toggle pane frames",
            ]
        );
    }

    #[test]
    fn shared_keys_are_left_out_rather_than_merged() {
        let new_pane = [Action::NewPane {
            direction: None,
            pane_name: None,
            start_suppressed: false,
        }];
        let shared = vec![
            bound("Alt n", &new_pane),
            bound("Alt f", &[Action::ToggleFloatingPanes]),
        ];
        let mut pane_keys = shared.clone();
        pane_keys.push(bound("n", &new_pane));
        let pane = mode_info(
            InputMode::Pane,
            vec![(InputMode::Normal, shared), (InputMode::Pane, pane_keys)],
        );
        assert_eq!(listing(&pane), ["<n> - New pane"]);
    }

    #[test]
    fn every_way_back_is_listed_last_with_enter_and_escape_first() {
        let back = [switch(InputMode::Normal)];
        let keys = vec![
            bound("Alt b", &back),
            bound("x", &[Action::CloseFocus]),
            bound("Esc", &back),
            bound("Enter", &back),
        ];
        let pane = mode_info(
            InputMode::Pane,
            vec![
                (InputMode::Normal, vec![bound("Alt b", &back)]),
                (InputMode::Pane, keys),
            ],
        );
        assert_eq!(
            listing(&pane),
            ["<x> - Close pane", "<ENTER>/<ESC>/<Alt b> - Back"]
        );
    }

    fn tab_keys(bindings: &[(&str, u32)]) -> Vec<String> {
        let keys = bindings
            .iter()
            .map(|(key, index)| bound(key, &[Action::GoToTab { index: *index }]))
            .collect();
        listing(&mode_info(InputMode::Tab, vec![(InputMode::Tab, keys)]))
    }

    #[test]
    fn consecutive_tab_numbers_become_a_range() {
        let digits: Vec<(String, u32)> = (1..=9).map(|n| (n.to_string(), n)).collect();
        let digits: Vec<(&str, u32)> = digits.iter().map(|(k, n)| (k.as_str(), *n)).collect();
        assert_eq!(tab_keys(&digits), ["<1-9> - Go to tab"]);

        let keys = digits
            .iter()
            .map(|(key, index)| bound(key, &[Action::GoToTab { index: *index }]))
            .collect();
        let tab = mode_info(InputMode::Tab, vec![(InputMode::Tab, keys)]);
        let entry = &KeybindProcessor::get_tooltip_entries(&tab, InputMode::Tab)[0];
        assert_eq!(texts(&entry.chunks), ["<", "1", "-", "9", ">"]);
        assert_eq!(
            entry.chunks[3].actions,
            Some(vec![Action::GoToTab { index: 9 }])
        );
        assert_eq!(entry.chunks[2].actions, None);
        assert_eq!(entry.description_actions(), None);
    }

    #[test]
    fn broken_or_custom_tab_numbers_are_listed_one_by_one() {
        assert_eq!(
            tab_keys(&[("1", 1), ("2", 2), ("4", 4)]),
            ["<1>/<2>/<4> - Go to tab"]
        );
        assert_eq!(
            tab_keys(&[("1", 5), ("2", 6), ("3", 7)]),
            ["<1>/<2>/<3> - Go to tab"]
        );
        assert_eq!(
            tab_keys(&[("1", 1), ("2", 2), ("3", 3), ("5", 5), ("a", 1)]),
            ["<1-3>/<5>/<a> - Go to tab"]
        );
    }

    #[test]
    fn the_hints_toggle_is_listed_right_before_the_way_back_even_when_shared() {
        let toggle = bound("?", &[Action::ToggleModeHints]);
        let frames = bound("z", &[Action::TogglePaneFrames]);
        let pane = mode_info(
            InputMode::Pane,
            vec![
                (InputMode::Normal, vec![toggle.clone()]),
                (
                    InputMode::Pane,
                    vec![
                        toggle.clone(),
                        frames.clone(),
                        bound("Esc", &[switch(InputMode::Normal)]),
                    ],
                ),
            ],
        );
        assert_eq!(
            listing(&pane),
            [
                "<z> - Toggle pane frames",
                "<?> - Show/hide hints",
                "<ESC> - Back",
            ]
        );
        let without_back = mode_info(
            InputMode::Pane,
            vec![(InputMode::Pane, vec![toggle, frames])],
        );
        assert_eq!(
            listing(&without_back),
            ["<z> - Toggle pane frames", "<?> - Show/hide hints"]
        );
    }

    #[test]
    fn a_selection_lists_its_own_keys_first_and_no_key_twice() {
        let keys = vec![
            bound("y", &[Action::YankScrollSelection]),
            bound("Esc", &[Action::CancelScrollSelection]),
            bound("Enter", &[Action::Copy, switch(InputMode::Normal)]),
            bound("d", &[Action::HalfPageScrollDown]),
            bound("?", &[Action::ToggleModeHints]),
            bound("Ctrl s", &[switch(InputMode::Normal)]),
        ];
        let mut scroll = mode_info(InputMode::Scroll, vec![(InputMode::Scroll, keys)]);
        scroll.scroll_selection = Some(ScrollSelectionKind::Character);
        assert_eq!(
            listing(&scroll),
            [
                "<y> - Copy",
                "<ENTER> - Copy and exit",
                "<ESC> - Cancel selection",
                "<d> - Scroll half Page",
                "<?> - Show/hide hints",
                "<Ctrl a> <s> - Back",
            ]
        );
        scroll.scroll_jump_active = true;
        assert_eq!(listing(&scroll), ["<ESC> - Cancel"]);
    }

    #[test]
    fn arrows_are_grouped_but_each_keeps_its_own_action() {
        let keys = vec![
            ("Right".to_owned(), focus(Direction::Right)),
            ("Left".to_owned(), focus(Direction::Left)),
            ("Up".to_owned(), focus(Direction::Up)),
            ("Down".to_owned(), focus(Direction::Down)),
            ("h".to_owned(), focus(Direction::Left)),
        ];
        let chunks = KeybindProcessor::group_key_chunks(&keys, true, false);
        assert_eq!(
            texts(&chunks),
            vec!["<", "h", ">", "/", "<", "←", "↓", "↑", "→", ">"]
        );
        assert_eq!(chunks[5].actions, Some(focus(Direction::Left)));
        assert_eq!(chunks[8].actions, Some(focus(Direction::Right)));
        assert_eq!(chunks[0].actions, None);
        let entry = TooltipEntry {
            chunks,
            description: "Move focus".to_owned(),
        };
        assert_eq!(entry.key_text(), "<h>/<←↓↑→>");
        assert_eq!(entry.description_actions(), None);
    }

    #[test]
    fn plus_minus_drop_equals_and_keep_separate_actions() {
        let increase = vec![Action::Resize {
            resize: Resize::Increase,
            direction: None,
        }];
        let decrease = vec![Action::Resize {
            resize: Resize::Decrease,
            direction: None,
        }];
        let keys = vec![
            ("=".to_owned(), increase.clone()),
            ("-".to_owned(), decrease.clone()),
            ("+".to_owned(), increase.clone()),
        ];
        let chunks = KeybindProcessor::group_key_chunks(&keys, true, false);
        assert_eq!(texts(&chunks), vec!["<", "+", "-", ">"]);
        assert_eq!(chunks[1].actions, Some(increase));
        assert_eq!(chunks[2].actions, Some(decrease));
    }

    #[test]
    fn a_single_key_is_one_clickable_chunk_and_its_description_is_clickable_too() {
        let lock = vec![Action::SwitchToMode {
            input_mode: InputMode::Locked,
        }];
        let keys = vec![
            ("Ctrl g".to_owned(), lock.clone()),
            ("ESC".to_owned(), lock.clone()),
        ];
        let chunks = KeybindProcessor::group_key_chunks(&keys, false, true);
        assert_eq!(texts(&chunks), vec!["Ctrl g"]);
        let entry = TooltipEntry {
            chunks,
            description: "Lock".to_owned(),
        };
        assert_eq!(entry.description_actions(), Some(lock));
        assert_eq!(entry.chunk_ranges()[0].0, 0);
        assert_eq!(entry.chunk_ranges()[0].1, 6);
    }

    #[test]
    fn page_keys_and_other_keys_use_their_separators() {
        let keys = vec![
            ("PgDn".to_owned(), vec![Action::PageScrollDown]),
            ("PgUp".to_owned(), vec![Action::PageScrollUp]),
            ("x".to_owned(), vec![Action::PageScrollDown]),
        ];
        let chunks = KeybindProcessor::group_key_chunks(&keys, true, false);
        let entry = TooltipEntry {
            chunks,
            description: "Scroll page".to_owned(),
        };
        assert_eq!(entry.key_text(), "<PgUp|PgDn>/<x>");
    }
}
