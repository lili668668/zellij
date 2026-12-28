use zellij_tile::graphemes::display_width;
use zellij_tile::prelude::actions::{Action, SearchOption};
use zellij_tile::prelude::*;

const LONGEST_COMMAND_LABEL: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ActionType {
    MoveFocus,
    MovePaneWithDirection,
    MovePaneWithoutDirection,
    ResizeIncrease,
    ResizeDecrease,
    ResizeAny,
    Search,
    NewPaneWithDirection,
    NewPaneWithoutDirection,
    BreakPaneLeftOrRight,
    GoToAdjacentTab,
    Scroll,
    PageScroll,
    HalfPageScroll,
    SessionManager,
    Configuration,
    PluginManager,
    About,
    SwitchToMode(InputMode),
    TogglePaneEmbedOrFloating,
    ToggleFocusFullscreen,
    ToggleFloatingPanes,
    CloseFocus,
    CloseTab,
    ToggleActiveSyncTab,
    ToggleTab,
    BreakPane,
    EditScrollback,
    NewTab,
    Detach,
    Inbox,
    Quit,
    NewStackedPane,
    ToggleStackListOrientation,
    ToggleBars,
    ShowBars,
    MoveScrollCursor,
    ToggleScrollSelection,
    CopyLine,
    JumpToText,
    GoToTab,
    SwapLayout,
    ScrollToPrompt,
    GoToAdjacentSession,
    MoveCursorByWord,
    MoveCursorByLongWord,
    MoveCursorWithinLine,
    MoveCursorToScrollbackEnd,
    MoveCursorWithinViewport,
    ToggleModeHints,
    Other(String),
}

impl ActionType {
    pub fn description(&self, mode: InputMode) -> String {
        match self {
            ActionType::MoveFocus => "Move focus".to_string(),
            ActionType::MovePaneWithDirection => "Move pane".to_string(),
            ActionType::MovePaneWithoutDirection => "Move pane forwards".to_string(),
            ActionType::ResizeIncrease => "Increase size in direction".to_string(),
            ActionType::ResizeDecrease => "Decrease size in direction".to_string(),
            ActionType::ResizeAny => "Increase or decrease size".to_string(),
            ActionType::Search => "Search".to_string(),
            ActionType::NewPaneWithDirection => "Split right/down".to_string(),
            ActionType::NewPaneWithoutDirection => "New pane".to_string(),
            ActionType::BreakPaneLeftOrRight => "Break pane to adjacent tab".to_string(),
            ActionType::GoToAdjacentTab => "Move tab focus".to_string(),
            ActionType::Scroll => "Scroll".to_string(),
            ActionType::PageScroll => "Scroll page".to_string(),
            ActionType::HalfPageScroll => "Scroll half Page".to_string(),
            ActionType::SessionManager => "Session manager".to_string(),
            ActionType::PluginManager => "Plugin manager".to_string(),
            ActionType::Configuration => "Settings".to_string(),
            ActionType::About => "About Zellij".to_string(),
            ActionType::SwitchToMode(input_mode) if input_mode == &InputMode::RenamePane => {
                "Rename pane".to_string()
            },
            ActionType::SwitchToMode(input_mode) if input_mode == &InputMode::RenameTab => {
                "Rename tab".to_string()
            },
            ActionType::SwitchToMode(input_mode) if input_mode == &InputMode::RenameSession => {
                "Rename session".to_string()
            },
            ActionType::SwitchToMode(input_mode) if input_mode == &InputMode::EnterSearch => {
                "Search".to_string()
            },
            ActionType::SwitchToMode(input_mode) if input_mode == &InputMode::Locked => {
                "Lock".to_string()
            },
            ActionType::SwitchToMode(input_mode) if input_mode == &InputMode::Normal => {
                if mode == InputMode::Locked {
                    "Unlock".to_string()
                } else {
                    "Normal mode".to_string()
                }
            },
            ActionType::SwitchToMode(InputMode::Scroll) if mode == InputMode::EnterSearch => {
                "Cancel".to_string()
            },
            ActionType::SwitchToMode(input_mode) => format!("{:?}", input_mode),
            ActionType::TogglePaneEmbedOrFloating => "Float or embed".to_string(),
            ActionType::NewStackedPane => "New stacked pane".to_string(),
            ActionType::ToggleFocusFullscreen => "Toggle fullscreen".to_string(),
            ActionType::ToggleFloatingPanes => "Show/hide floating panes".to_string(),
            ActionType::CloseFocus => "Close pane".to_string(),
            ActionType::CloseTab => "Close tab".to_string(),
            ActionType::ToggleActiveSyncTab => "Sync panes in tab".to_string(),
            ActionType::ToggleTab => "Circle tab focus".to_string(),
            ActionType::BreakPane => "Break pane to new tab".to_string(),
            ActionType::EditScrollback => "Open pane scrollback in editor".to_string(),
            ActionType::NewTab => "New tab".to_string(),
            ActionType::Detach => "Detach".to_string(),
            ActionType::Inbox => "Inbox".to_string(),
            ActionType::Quit => "Quit".to_string(),
            ActionType::ToggleStackListOrientation => {
                "Show stack titles in a row/column".to_string()
            },
            ActionType::ToggleBars => "Show/hide bars".to_string(),
            ActionType::ToggleModeHints => "Show/hide hints".to_string(),
            ActionType::ShowBars => "Show bars".to_string(),
            ActionType::MoveScrollCursor => "Move cursor".to_string(),
            ActionType::ToggleScrollSelection => "Select".to_string(),
            ActionType::CopyLine => "Copy line".to_string(),
            ActionType::JumpToText => "Jump".to_string(),
            ActionType::GoToTab => "Go to tab".to_string(),
            ActionType::SwapLayout => "Cycle swap layout".to_string(),
            ActionType::ScrollToPrompt => "Jump to prompt".to_string(),
            ActionType::GoToAdjacentSession => "Move session focus".to_string(),
            ActionType::MoveCursorByWord => "Move by word".to_string(),
            ActionType::MoveCursorByLongWord => "Move by long word".to_string(),
            ActionType::MoveCursorWithinLine => "Line start/end".to_string(),
            ActionType::MoveCursorToScrollbackEnd => "Scrollback top/bottom".to_string(),
            ActionType::MoveCursorWithinViewport => "Screen top/middle/bottom".to_string(),
            ActionType::Other(description) => description.clone(),
        }
    }

    pub fn search_toggle_description(option: &SearchOption) -> &'static str {
        match option {
            SearchOption::CaseSensitivity => "Toggle case sensitivity",
            SearchOption::Wrap => "Toggle wrap",
            SearchOption::WholeWord => "Toggle whole word",
        }
    }

    pub fn rank_within_type(action: &Action) -> usize {
        match action {
            Action::MoveScrollCursor { motion } => match motion {
                ScrollCursorMotion::NextWordStart
                | ScrollCursorMotion::NextLongWordStart
                | ScrollCursorMotion::LineStart
                | ScrollCursorMotion::ScrollbackTop
                | ScrollCursorMotion::ScrollbackTopOnDoublePress
                | ScrollCursorMotion::ViewportTop => 0,
                ScrollCursorMotion::PreviousWordStart
                | ScrollCursorMotion::PreviousLongWordStart
                | ScrollCursorMotion::FirstNonBlank
                | ScrollCursorMotion::ScrollbackBottom
                | ScrollCursorMotion::ViewportMiddle => 1,
                ScrollCursorMotion::NextWordEnd
                | ScrollCursorMotion::NextLongWordEnd
                | ScrollCursorMotion::LineEnd
                | ScrollCursorMotion::ViewportBottom => 2,
                ScrollCursorMotion::Left
                | ScrollCursorMotion::Down
                | ScrollCursorMotion::Up
                | ScrollCursorMotion::Right => 0,
            },
            Action::ToggleScrollSelection {
                kind: ScrollSelectionKind::Line,
            } => 1,
            _ => 0,
        }
    }

    pub fn from_action(action: &Action) -> Self {
        if let Some(description) = command_description(action) {
            return ActionType::Other(description);
        }
        match action {
            Action::MoveFocus { .. } => ActionType::MoveFocus,
            Action::MovePane { direction: Some(_) } => ActionType::MovePaneWithDirection,
            Action::MovePane { direction: None } => ActionType::MovePaneWithoutDirection,
            Action::Resize {
                resize: Resize::Increase,
                direction: Some(_),
            } => ActionType::ResizeIncrease,
            Action::Resize {
                resize: Resize::Decrease,
                direction: Some(_),
            } => ActionType::ResizeDecrease,
            Action::Resize {
                resize: _,
                direction: None,
            } => ActionType::ResizeAny,
            Action::Search { .. } => ActionType::Search,
            Action::NewPane {
                direction: Some(_), ..
            } => ActionType::NewPaneWithDirection,
            Action::NewPane {
                direction: None, ..
            } => ActionType::NewPaneWithoutDirection,
            Action::NewStackedPane { .. } => ActionType::NewStackedPane,
            Action::BreakPaneLeft | Action::BreakPaneRight => ActionType::BreakPaneLeftOrRight,
            Action::GoToPreviousTab | Action::GoToNextTab => ActionType::GoToAdjacentTab,
            Action::ScrollUp | Action::ScrollDown => ActionType::Scroll,
            Action::PageScrollUp | Action::PageScrollDown => ActionType::PageScroll,
            Action::HalfPageScrollUp | Action::HalfPageScrollDown => ActionType::HalfPageScroll,
            Action::SwitchToMode { input_mode } => ActionType::SwitchToMode(*input_mode),
            Action::TogglePaneEmbedOrFloating => ActionType::TogglePaneEmbedOrFloating,
            Action::ToggleFocusFullscreen => ActionType::ToggleFocusFullscreen,
            Action::ToggleFloatingPanes => ActionType::ToggleFloatingPanes,
            Action::CloseFocus => ActionType::CloseFocus,
            Action::CloseTab => ActionType::CloseTab,
            Action::ToggleActiveSyncTab => ActionType::ToggleActiveSyncTab,
            Action::ToggleTab => ActionType::ToggleTab,
            Action::BreakPane => ActionType::BreakPane,
            Action::EditScrollback { .. } => ActionType::EditScrollback,
            Action::Detach => ActionType::Detach,
            Action::ToggleSessionCard => ActionType::Inbox,
            Action::Quit => ActionType::Quit,
            Action::ToggleStackListOrientation => ActionType::ToggleStackListOrientation,
            Action::ToggleBars { .. } => ActionType::ToggleBars,
            Action::ToggleModeHints => ActionType::ToggleModeHints,
            Action::ShowBars => ActionType::ShowBars,
            Action::MoveScrollCursor {
                motion:
                    ScrollCursorMotion::Left
                    | ScrollCursorMotion::Down
                    | ScrollCursorMotion::Up
                    | ScrollCursorMotion::Right,
            } => ActionType::MoveScrollCursor,
            Action::MoveScrollCursor {
                motion:
                    ScrollCursorMotion::NextWordStart
                    | ScrollCursorMotion::PreviousWordStart
                    | ScrollCursorMotion::NextWordEnd,
            } => ActionType::MoveCursorByWord,
            Action::MoveScrollCursor {
                motion:
                    ScrollCursorMotion::NextLongWordStart
                    | ScrollCursorMotion::PreviousLongWordStart
                    | ScrollCursorMotion::NextLongWordEnd,
            } => ActionType::MoveCursorByLongWord,
            Action::MoveScrollCursor {
                motion:
                    ScrollCursorMotion::LineStart
                    | ScrollCursorMotion::FirstNonBlank
                    | ScrollCursorMotion::LineEnd,
            } => ActionType::MoveCursorWithinLine,
            Action::MoveScrollCursor {
                motion:
                    ScrollCursorMotion::ScrollbackTop
                    | ScrollCursorMotion::ScrollbackTopOnDoublePress
                    | ScrollCursorMotion::ScrollbackBottom,
            } => ActionType::MoveCursorToScrollbackEnd,
            Action::MoveScrollCursor {
                motion:
                    ScrollCursorMotion::ViewportTop
                    | ScrollCursorMotion::ViewportMiddle
                    | ScrollCursorMotion::ViewportBottom,
            } => ActionType::MoveCursorWithinViewport,
            Action::GoToTab { .. } => ActionType::GoToTab,
            Action::PreviousSwapLayout | Action::NextSwapLayout => ActionType::SwapLayout,
            Action::ScrollToPreviousPrompt | Action::ScrollToNextPrompt => {
                ActionType::ScrollToPrompt
            },
            Action::GoToPreviousSession | Action::GoToNextSession => {
                ActionType::GoToAdjacentSession
            },
            Action::ToggleScrollSelection { .. } => ActionType::ToggleScrollSelection,
            Action::YankScrollSelection => ActionType::CopyLine,
            Action::StartScrollJump => ActionType::JumpToText,
            action if action.launches_plugin("session-manager") => ActionType::SessionManager,
            action if action.launches_plugin("configuration") => ActionType::Configuration,
            action if action.launches_plugin("plugin-manager") => ActionType::PluginManager,
            action if action.launches_plugin("zellij:about") => ActionType::About,
            action if matches!(action, Action::NewTab { .. }) => ActionType::NewTab,
            _ => ActionType::Other(other_description(action)),
        }
    }
}

fn command_description(action: &Action) -> Option<String> {
    let command = match action {
        Action::Run { command, .. }
        | Action::RunInBackground { command }
        | Action::NewTiledPane {
            command: Some(command),
            ..
        }
        | Action::NewFloatingPane {
            command: Some(command),
            ..
        }
        | Action::NewInPlacePane {
            command: Some(command),
            ..
        }
        | Action::NewStackedPane {
            command: Some(command),
            ..
        }
        | Action::NewBlockingPane {
            command: Some(command),
            ..
        } => command,
        _ => return None,
    };
    let mut words = vec![command.command.file_name()?.to_string_lossy().into_owned()];
    words.extend(command.args.iter().cloned());
    Some(format!("Run {}", shortened(&words.join(" "))))
}

pub fn clipped(text: &str, max_width: usize) -> String {
    let mut text = text.to_owned();
    if display_width(&text) > max_width {
        while !text.is_empty() && display_width(&text) >= max_width {
            text.pop();
        }
        if max_width > 0 {
            text.push('…');
        }
    }
    text
}

fn shortened(text: &str) -> String {
    let printable: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clipped(&printable, LONGEST_COMMAND_LABEL)
}

fn plugin_name(location: &str) -> String {
    let name = location
        .rsplit(['/', ':'])
        .find(|segment| !segment.is_empty())
        .unwrap_or(location);
    shortened(name.trim_end_matches(".wasm"))
}

fn other_description(action: &Action) -> String {
    match action {
        Action::LaunchOrFocusPlugin { plugin, .. }
        | Action::LaunchPlugin { plugin, .. }
        | Action::NewTiledPluginPane { plugin, .. }
        | Action::NewFloatingPluginPane { plugin, .. }
        | Action::NewInPlacePluginPane { plugin, .. } => {
            format!("Open {}", plugin_name(&plugin.location_string()))
        },
        Action::StartOrReloadPlugin { plugin } => {
            format!("Reload {}", plugin_name(&plugin.location_string()))
        },
        Action::KeybindPipe { plugin, name, .. } => match plugin.as_ref().or(name.as_ref()) {
            Some(target) => format!("Message {}", plugin_name(target)),
            None => "Message plugin".to_string(),
        },
        Action::Write { bytes, .. } => match bytes.as_slice() {
            [byte @ 1..=26] => format!("Send Ctrl {}", char::from(b'a' + byte - 1)),
            _ => "Write to pane".to_string(),
        },
        Action::SearchToggleOption { option } => {
            ActionType::search_toggle_description(option).to_string()
        },
        Action::UndoRenameTab | Action::UndoRenamePane | Action::UndoRenameSession => {
            "Cancel rename".to_string()
        },
        Action::CancelScrollSelection => "Cancel or exit".to_string(),
        Action::SelectCommandAtScrollPosition => "Select command".to_string(),
        Action::ToggleFocusNoUiFullscreen => "Toggle fullscreen without UI".to_string(),
        Action::TogglePanePinned => "Pin/unpin pane".to_string(),
        Action::ToggleHostFullscreen => "Toggle fullscreen".to_string(),
        Action::ToggleSession => "Last session".to_string(),
        _ => spaced_variant_name(action),
    }
}

fn spaced_variant_name(action: &Action) -> String {
    let debug = format!("{:?}", action);
    let variant = debug
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or_default();
    let mut name = String::new();
    for c in variant.chars() {
        if c.is_ascii_uppercase() && !name.is_empty() {
            name.push(' ');
            name.push(c.to_ascii_lowercase());
        } else {
            name.push(c);
        }
    }
    name
}
