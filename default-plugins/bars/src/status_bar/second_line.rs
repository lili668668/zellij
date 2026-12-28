use crate::click_actions::{actions_for_key, ClickRegion};
use crate::painting::Ink;
use crate::painting::{PaintStyle, Painted, PaintedLine};
use crate::scroll_hints::{cursor_hints, line_yank_key, scroll_state_hints};
use crate::status_bar::one_line_ui::single_action_key;
use crate::status_bar::unstyled_len;
use zellij_tile::graphemes::display_width;
use zellij_tile::prelude::actions::Action;
use zellij_tile::prelude::*;

use crate::status_bar::{
    action_key, action_key_group, bars_hint, fit_hint_lists, more_hint_key,
    style_key_pressed_twice, style_key_with_modifier,
    tip::{data::TIPS, TipFn},
    LinePart, MORE_MSG, TO_NORMAL,
};

fn full_length_shortcut(
    is_first_shortcut: bool,
    key: Vec<KeyWithModifier>,
    action: &str,
) -> LinePart {
    shortcut_with_key_bits(is_first_shortcut, style_key_with_modifier(&key), action)
}

fn shortcut_separator(is_first_shortcut: bool) -> &'static str {
    if is_first_shortcut {
        " "
    } else {
        " / "
    }
}

fn shortcut_with_key_bits(
    is_first_shortcut: bool,
    key_bits: Vec<Painted>,
    action: &str,
) -> LinePart {
    if key_bits.is_empty() {
        return LinePart::default();
    }

    let text_color = Ink::Base;

    let separator = shortcut_separator(is_first_shortcut);
    let mut bits: Vec<Painted> = vec![PaintStyle::new().fg(text_color).paint(separator)];
    bits.extend(key_bits);
    bits.push(
        PaintStyle::new()
            .fg(text_color)
            .bold()
            .paint(format!(" {}", action)),
    );
    let part = PaintedLine(&bits);

    LinePart {
        part: part.to_string(),
        len: unstyled_len(&part),
        ..Default::default()
    }
}

fn locked_interface_indication() -> LinePart {
    let locked_text = " -- INTERFACE LOCKED -- ";
    let locked_text_len = display_width(&locked_text);
    let text_color = Ink::Base;
    let locked_styled_text = PaintStyle::new().fg(text_color).bold().paint(locked_text);
    LinePart {
        part: locked_styled_text.to_string(),
        len: locked_text_len,
        ..Default::default()
    }
}

fn add_shortcut(
    help: &ModeInfo,
    linepart: &LinePart,
    text: &str,
    keys: Vec<KeyWithModifier>,
) -> LinePart {
    let is_first_shortcut = linepart.len == 0;
    let shortcut = match line_yank_key(help, &keys) {
        Some(key) => shortcut_with_key_bits(is_first_shortcut, style_key_pressed_twice(key), text),
        None => full_length_shortcut(is_first_shortcut, keys, text),
    };

    let mut new_linepart = LinePart::default();
    new_linepart.len += linepart.len + shortcut.len;
    new_linepart.part = format!("{}{}", linepart.part, shortcut);
    new_linepart
}

fn append_more_hint(help: &ModeInfo, linepart: &LinePart, key: &KeyWithModifier) -> LinePart {
    let start = linepart.len + display_width(shortcut_separator(linepart.len == 0));
    let mut new_linepart = add_shortcut(help, linepart, "More", vec![key.clone()]);
    if let Some(actions) = actions_for_key(&help.get_mode_keybinds(), key, &[]) {
        new_linepart.clicks = vec![ClickRegion::new(start, new_linepart.len, actions)];
    }
    new_linepart
}

fn full_shortcut_list_nonstandard_mode(help: &ModeInfo) -> LinePart {
    let mut line_part = LinePart::default();
    let keys_and_hints = get_keys_and_hints(help);

    for (long, _short, keys) in keys_and_hints.into_iter() {
        line_part = add_shortcut(help, &line_part, &long, keys.to_vec());
    }
    line_part
}

#[rustfmt::skip]
fn get_keys_and_hints(mi: &ModeInfo) -> Vec<(String, String, Vec<KeyWithModifier>)> {
    use Action as A;
    use InputMode as IM;
    use Direction as Dir;
    use actions::SearchDirection as SDir;
    use actions::SearchOption as SOpt;

    let mut old_keymap = mi.get_mode_keybinds();
    let s = |string: &str| string.to_string();

    let to_normal_keys = action_key(&old_keymap, &[TO_NORMAL]);
    let to_normal_key = if to_normal_keys.contains(&KeyWithModifier::new(BareKey::Enter)) {
        vec![KeyWithModifier::new(BareKey::Enter)]
    } else {
        to_normal_keys.into_iter().take(1).collect()
    };

    old_keymap.sort_unstable_by(|(keya, _), (keyb, _)| keya.partial_cmp(keyb).unwrap());

    let mut known_actions: Vec<Vec<Action>> = vec![];
    let mut km = vec![];
    for (key, acvec) in old_keymap {
        if known_actions.contains(&acvec) {
            continue;
        } else {
            known_actions.push(acvec.to_vec());
            km.push((key, acvec));
        }
    }

    if let Some(hints) = scroll_state_hints(mi) {
        hints
    } else if mi.mode == IM::Pane { vec![
        (s("New"), s("New"), action_key(&km, &[A::NewPane{direction: None, pane_name: None, start_suppressed: false}, TO_NORMAL])),
        (s("Change Focus"), s("Move"),
            action_key_group(&km, &[&[A::MoveFocus{direction: Dir::Left}], &[A::MoveFocus{direction: Dir::Down}],
                &[A::MoveFocus{direction: Dir::Up}], &[A::MoveFocus{direction: Dir::Right}]])),
        (s("Close"), s("Close"), action_key(&km, &[A::CloseFocus, TO_NORMAL])),
        (s("Rename"), s("Rename"),
            action_key(&km, &[A::SwitchToMode{input_mode: IM::RenamePane}, A::PaneNameInput{input: vec![0]}])),
        (s("Toggle Fullscreen"), s("Fullscreen"), action_key(&km, &[A::ToggleFocusFullscreen, TO_NORMAL])),
        (s("Toggle Floating"), s("Floating"),
            action_key(&km, &[A::ToggleFloatingPanes, TO_NORMAL])),
        (s("Toggle Embed"), s("Embed"), action_key(&km, &[A::TogglePaneEmbedOrFloating, TO_NORMAL])),
        (s("Stack titles in a row/column"), s("Stack titles"), action_key(&km, &[A::ToggleStackListOrientation, TO_NORMAL])),
        (s("Mute"), s("Mute"), action_key(&km, &[A::MutePane, TO_NORMAL])),
        (s("Ignore output"), s("Ignore"), action_key(&km, &[A::IgnorePaneOutput, TO_NORMAL])),
        (s("Watch"), s("Watch"), action_key(&km, &[A::WatchPane, TO_NORMAL])),
        (s(bars_hint(mi).0), s(bars_hint(mi).1), action_key(&km, &[A::ToggleBars{bars: vec![]}, TO_NORMAL])),
        (s("Select pane"), s("Select"), to_normal_key),
    ]} else if mi.mode == IM::Tab {
        let old_keymap = mi.get_mode_keybinds();
        let focus_keys_full: Vec<KeyWithModifier> = action_key_group(&old_keymap,
            &[&[A::GoToPreviousTab], &[A::GoToNextTab]]);
        let focus_keys = if focus_keys_full.contains(&KeyWithModifier::new(BareKey::Left))
            && focus_keys_full.contains(&KeyWithModifier::new(BareKey::Right)) {
            vec![KeyWithModifier::new(BareKey::Left), KeyWithModifier::new(BareKey::Right)]
        } else {
            action_key_group(&km, &[&[A::GoToPreviousTab], &[A::GoToNextTab]])
        };

        vec![
        (s("New"), s("New"), action_key(&km, &[A::NewTab{
            tiled_layout: None,
            floating_layouts: vec![],
            swap_tiled_layouts: None,
            swap_floating_layouts: None,
            tab_name: None,
            should_change_focus_to_new_tab: true,
            cwd: None,
            initial_panes: None,
            first_pane_unblock_condition: None,
        }, TO_NORMAL])),
        (s("Change focus"), s("Move"), focus_keys),
        (s("Close"), s("Close"), action_key(&km, &[A::CloseTab, TO_NORMAL])),
        (s("Rename"), s("Rename"),
            action_key(&km, &[A::SwitchToMode{input_mode: IM::RenameTab}, A::TabNameInput{input: vec![0]}])),
        (s("Sync"), s("Sync"), action_key(&km, &[A::ToggleActiveSyncTab, TO_NORMAL])),
        (s("Break pane to new tab"), s("Break out"), action_key(&km, &[A::BreakPane, TO_NORMAL])),
        (s("Break pane left/right"), s("Break"), action_key_group(&km, &[
            &[Action::BreakPaneLeft, TO_NORMAL],
            &[Action::BreakPaneRight, TO_NORMAL],
        ])),
        (s("Toggle"), s("Toggle"), action_key(&km, &[A::ToggleTab])),
        (s("Layout"), s("Layout"), action_key_group(&km, &[
            &[A::NextSwapLayout],
            &[A::PreviousSwapLayout],
        ])),
        (s("Select pane"), s("Select"), to_normal_key),
    ]} else if mi.mode == IM::Resize { vec![
        (s("Increase/Decrease size"), s("Increase/Decrease"),
            action_key_group(&km, &[
                &[A::Resize{resize: Resize::Increase, direction: None}],
                &[A::Resize{resize: Resize::Decrease, direction: None}]
            ])),
        (s("Increase to"), s("Increase"), action_key_group(&km, &[
            &[A::Resize{resize: Resize::Increase, direction: Some(Dir::Left)}],
            &[A::Resize{resize: Resize::Increase, direction: Some(Dir::Down)}],
            &[A::Resize{resize: Resize::Increase, direction: Some(Dir::Up)}],
            &[A::Resize{resize: Resize::Increase, direction: Some(Dir::Right)}]
            ])),
        (s("Decrease from"), s("Decrease"), action_key_group(&km, &[
            &[A::Resize{resize: Resize::Decrease, direction: Some(Dir::Left)}],
            &[A::Resize{resize: Resize::Decrease, direction: Some(Dir::Down)}],
            &[A::Resize{resize: Resize::Decrease, direction: Some(Dir::Up)}],
            &[A::Resize{resize: Resize::Decrease, direction: Some(Dir::Right)}]
            ])),
        (s("Select pane"), s("Select"), to_normal_key),
    ]} else if mi.mode == IM::Move { vec![
        (s("Switch Location"), s("Move"), action_key_group(&km, &[
            &[Action::MovePane{direction: Some(Dir::Left)}], &[Action::MovePane{direction: Some(Dir::Down)}],
            &[Action::MovePane{direction: Some(Dir::Up)}], &[Action::MovePane{direction: Some(Dir::Right)}]])),
    ]} else if mi.mode == IM::Scroll {
        let mut hints = cursor_hints(&mi.get_mode_keybinds());
        hints.extend(vec![
        (s("Enter search term"), s("Search"),
            action_key(&km, &[A::SwitchToMode{input_mode: IM::EnterSearch}, A::SearchInput{input: vec![0]}])),
        (s("Scroll"), s("Scroll"),
            action_key_group(&km, &[&[Action::ScrollDown], &[Action::ScrollUp]])),
        (s("Scroll page"), s("Scroll"),
            action_key_group(&km, &[&[Action::PageScrollDown], &[Action::PageScrollUp]])),
        (s("Scroll half page"), s("Scroll"),
            action_key_group(&km, &[&[Action::HalfPageScrollDown], &[Action::HalfPageScrollUp]])),
        (s("Edit scrollback in default editor"), s("Edit"),
            single_action_key(&km, &[Action::EditScrollback { ansi: false }])),
        ]);
        hints
    } else if mi.mode == IM::EnterSearch { vec![
        (s("When done"), s("Done"), action_key(&km, &[A::SwitchToMode{input_mode: IM::Search}])),
        (s("Cancel"), s("Cancel"),
            action_key(&km, &[A::SearchInput{input: vec![27]}, A::SwitchToMode{input_mode: IM::Scroll}])),
    ]} else if mi.mode == IM::Search {
        let mut hints = cursor_hints(&mi.get_mode_keybinds());
        hints.extend(vec![
        (s("Enter Search term"), s("Search"),
            action_key(&km, &[A::SwitchToMode{input_mode: IM::EnterSearch}, A::SearchInput{input: vec![0]}])),
        (s("Scroll"), s("Scroll"),
            action_key_group(&km, &[&[Action::ScrollDown], &[Action::ScrollUp]])),
        (s("Scroll page"), s("Scroll"),
            action_key_group(&km, &[&[Action::PageScrollDown], &[Action::PageScrollUp]])),
        (s("Scroll half page"), s("Scroll"),
            action_key_group(&km, &[&[Action::HalfPageScrollDown], &[Action::HalfPageScrollUp]])),
        (s("Search down"), s("Down"), action_key(&km, &[A::Search{direction: SDir::Down}])),
        (s("Search up"), s("Up"), action_key(&km, &[A::Search{direction: SDir::Up}])),
        (s("Case sensitive"), s("Case"),
            action_key(&km, &[A::SearchToggleOption{option: SOpt::CaseSensitivity}])),
        (s("Wrap"), s("Wrap"),
            action_key(&km, &[A::SearchToggleOption{option: SOpt::Wrap}])),
        (s("Whole words"), s("Whole"),
            action_key(&km, &[A::SearchToggleOption{option: SOpt::WholeWord}])),
        ]);
        hints
    } else if mi.mode == IM::Session { vec![
        (s("Next item"), s("Next"), action_key(&km, &[A::GoToNextAttention, TO_NORMAL])),
        (s("Inbox"), s("Inbox"), action_key(&km, &[A::ToggleSessionCard, TO_NORMAL])),
        (s("Detach"), s("Detach"), action_key(&km, &[Action::Detach])),
        (s("Rename"), s("Rename"),
            action_key(&km, &[A::SwitchToMode{input_mode: IM::RenameSession}, A::SessionNameInput{input: vec![0]}])),
        (s("Session Manager"), s("Manager"), action_key(&km, &[A::LaunchOrFocusPlugin{plugin: Default::default(), should_float: true, move_to_focused_tab: true, should_open_in_place: false, close_replaced_pane: false, skip_cache: false, tab_id: None}, TO_NORMAL])),
        (s("Select pane"), s("Select"), to_normal_key),
    ]} else if mi.mode == IM::Tmux { vec![
        (s("Move focus"), s("Move"), action_key_group(&km, &[
            &[A::MoveFocus{direction: Dir::Left}], &[A::MoveFocus{direction: Dir::Down}],
            &[A::MoveFocus{direction: Dir::Up}], &[A::MoveFocus{direction: Dir::Right}]])),
        (s("Split down"), s("Down"), action_key(&km, &[A::NewPane{direction: Some(Dir::Down), pane_name: None, start_suppressed: false}, TO_NORMAL])),
        (s("Split right"), s("Right"), action_key(&km, &[A::NewPane{direction: Some(Dir::Right), pane_name: None, start_suppressed: false}, TO_NORMAL])),
        (s("Fullscreen"), s("Fullscreen"), action_key(&km, &[A::ToggleFocusFullscreen, TO_NORMAL])),
        (s("New tab"), s("New"), action_key(&km, &[A::NewTab{
            tiled_layout: None,
            floating_layouts: vec![],
            swap_tiled_layouts: None,
            swap_floating_layouts: None,
            tab_name: None,
            should_change_focus_to_new_tab: true,
            cwd: None,
            initial_panes: None,
            first_pane_unblock_condition: None,
        }, TO_NORMAL])),
        (s("Rename tab"), s("Rename"),
            action_key(&km, &[A::SwitchToMode{input_mode: IM::RenameTab}, A::TabNameInput{input: vec![0]}])),
        (s("Previous Tab"), s("Previous"), action_key(&km, &[A::GoToPreviousTab, TO_NORMAL])),
        (s("Next Tab"), s("Next"), action_key(&km, &[A::GoToNextTab, TO_NORMAL])),
        (s("Select pane"), s("Select"), to_normal_key),
    ]} else if matches!(mi.mode, IM::RenamePane | IM::RenameTab | IM::RenameSession) { vec![
        (s("When done"), s("Done"), to_normal_key),
        (s("Select pane"), s("Select"), action_key_group(&km, &[
            &[A::MoveFocus{direction: Dir::Left}], &[A::MoveFocus{direction: Dir::Down}],
            &[A::MoveFocus{direction: Dir::Up}], &[A::MoveFocus{direction: Dir::Right}]])),
    ]} else { vec![] }
}

fn full_shortcut_list(help: &ModeInfo, tip: TipFn) -> LinePart {
    match help.mode {
        InputMode::Normal => tip(help),
        InputMode::Locked => locked_interface_indication(),
        _ => full_shortcut_list_nonstandard_mode(help),
    }
}

fn shortened_shortcut_list_nonstandard_mode(help: &ModeInfo) -> LinePart {
    let mut line_part = LinePart::default();
    let keys_and_hints = get_keys_and_hints(help);

    for (_, short, keys) in keys_and_hints.into_iter() {
        line_part = add_shortcut(help, &line_part, &short, keys.to_vec());
    }
    line_part
}

fn shortened_shortcut_list(help: &ModeInfo, tip: TipFn) -> LinePart {
    match help.mode {
        InputMode::Normal => tip(help),
        InputMode::Locked => locked_interface_indication(),
        _ => shortened_shortcut_list_nonstandard_mode(help),
    }
}

fn best_effort_shortcut_list_nonstandard_mode(
    help: &ModeInfo,
    max_len: usize,
    truncation_mark: bool,
) -> LinePart {
    let mark_len = if truncation_mark {
        display_width(&MORE_MSG)
    } else {
        0
    };
    let mut line_part = LinePart::default();
    let keys_and_hints = get_keys_and_hints(help);

    for (_, short, keys) in keys_and_hints.into_iter() {
        let new_line_part = add_shortcut(help, &line_part, &short, keys.to_vec());
        if new_line_part.len + mark_len > max_len {
            if truncation_mark && line_part.len + mark_len <= max_len {
                line_part.part = format!(
                    "{}{}",
                    line_part.part,
                    PaintedLine(&[PaintStyle::new().paint(MORE_MSG)])
                );
                line_part.len += mark_len;
            }
            break;
        }
        line_part = new_line_part;
    }
    line_part
}

fn best_effort_shortcut_list(
    help: &ModeInfo,
    tip: TipFn,
    max_len: usize,
    truncation_mark: bool,
) -> LinePart {
    match help.mode {
        InputMode::Normal => {
            let line_part = tip(help);
            if line_part.len <= max_len {
                line_part
            } else {
                LinePart::default()
            }
        },
        InputMode::Locked => {
            let line_part = locked_interface_indication();
            if line_part.len <= max_len {
                line_part
            } else {
                LinePart::default()
            }
        },
        _ => best_effort_shortcut_list_nonstandard_mode(help, max_len, truncation_mark),
    }
}

pub fn keybinds(help: &ModeInfo, tip_name: &str, max_width: usize) -> LinePart {
    let tip_body = TIPS
        .get(tip_name)
        .unwrap_or_else(|| TIPS.get("quicknav").unwrap());

    let append_more =
        more_hint_key(help).map(|key| move |list: &LinePart| append_more_hint(help, list, &key));
    fit_hint_lists(
        max_width,
        append_more,
        || full_shortcut_list(help, tip_body.full),
        || shortened_shortcut_list(help, tip_body.medium),
        |width, truncation_mark| {
            best_effort_shortcut_list(help, tip_body.short, width, truncation_mark)
        },
    )
}

pub fn descended_into_nested_session_hint(help: &ModeInfo, max_len: usize) -> LinePart {
    nested_session_status_hint(help, "Ascend: ", &help.nested_ascend_keys, max_len)
}

pub fn ascended_to_host_session_hint(help: &ModeInfo, max_len: usize) -> LinePart {
    nested_session_status_hint(help, "Descend: ", &help.nested_descend_keys, max_len)
}

fn nested_session_status_hint(
    _help: &ModeInfo,
    label: &str,
    keys: &[KeyWithModifier],
    max_len: usize,
) -> LinePart {
    let text_color = Ink::Base;
    let styled_label = PaintStyle::new()
        .dimmed()
        .italic()
        .paint(format!(" {}", label));
    let mut key_bits: Vec<Painted> = vec![];
    if keys.is_empty() {
        key_bits.push(PaintStyle::new().dimmed().italic().paint("<unbound>"));
    } else {
        let pressed = keys.iter().flat_map(KeyWithModifier::pressed_sequence);
        for (i, key) in pressed.enumerate() {
            if i > 0 {
                key_bits.push(PaintStyle::new().fg(text_color).paint(" + "));
            }
            if key.is_prefix() {
                key_bits.push(PaintStyle::new().fg(text_color).paint("<"));
                key_bits.push(
                    PaintStyle::new()
                        .fg(Ink::Emphasis(2))
                        .bold()
                        .paint(key.to_string()),
                );
                key_bits.push(PaintStyle::new().fg(text_color).paint(">"));
            } else {
                key_bits.extend(style_key_with_modifier(std::slice::from_ref(&key)));
            }
        }
    }
    let mut bits: Vec<Painted> = vec![styled_label];
    bits.extend(key_bits.clone());
    let part = PaintedLine(&bits);
    let len = unstyled_len(&part);
    if len <= max_len {
        return LinePart {
            part: part.to_string(),
            len,
            ..Default::default()
        };
    }
    let part = PaintedLine(&key_bits);
    let len = unstyled_len(&part);
    if len <= max_len {
        LinePart {
            part: part.to_string(),
            len,
            ..Default::default()
        }
    } else {
        LinePart::default()
    }
}

pub fn text_copied_hint(copy_destination: CopyDestination) -> LinePart {
    let hint = match copy_destination {
        CopyDestination::Command => "Text piped to external command",
        #[cfg(not(target_os = "macos"))]
        CopyDestination::Primary => "Text copied to system primary selection",
        #[cfg(target_os = "macos")]
        CopyDestination::Primary => "Text copied to system clipboard",
        CopyDestination::System => "Text copied to system clipboard",
    };
    LinePart {
        part: serialize_text(&Text::from(hint).color_range(2, ..).opaque()),
        len: display_width(hint),
        ..Default::default()
    }
}

pub fn system_clipboard_error() -> LinePart {
    let hint = " Error using the system clipboard.";
    let red_color = Ink::Emphasis(3);
    LinePart {
        part: PaintStyle::new()
            .fg(red_color)
            .bold()
            .paint(hint)
            .to_string(),
        len: display_width(hint),
        ..Default::default()
    }
}

pub fn fullscreen_panes_to_hide(panes_to_hide: usize) -> LinePart {
    let text_color = Ink::Base;
    let green_color = Ink::Emphasis(2);
    let orange_color = Ink::Emphasis(0);
    let shortcut_left_separator = PaintStyle::new().fg(text_color).bold().paint(" (");
    let shortcut_right_separator = PaintStyle::new().fg(text_color).bold().paint("): ");
    let fullscreen = "FULLSCREEN";
    let puls = "+ ";
    let panes = panes_to_hide.to_string();
    let hide = " hidden panes";
    let len = display_width(&fullscreen)
        + display_width(&puls)
        + display_width(&panes)
        + display_width(&hide)
        + 5;
    LinePart {
        part: format!(
            "{}{}{}{}{}{}",
            shortcut_left_separator,
            PaintStyle::new().fg(orange_color).bold().paint(fullscreen),
            shortcut_right_separator,
            PaintStyle::new().fg(text_color).bold().paint(puls),
            PaintStyle::new().fg(green_color).bold().paint(panes),
            PaintStyle::new().fg(text_color).bold().paint(hide)
        ),
        len,
        ..Default::default()
    }
}

pub fn floating_panes_are_visible(mode_info: &ModeInfo) -> LinePart {
    let km = &mode_info.get_mode_keybinds();
    let white_color = Ink::Base;
    let green_color = Ink::Emphasis(2);
    let orange_color = Ink::Emphasis(0);
    let shortcut_left_separator = PaintStyle::new().fg(white_color).bold().paint(" (");
    let shortcut_right_separator = PaintStyle::new().fg(white_color).bold().paint("): ");
    let floating_panes = "FLOATING PANES VISIBLE";
    let press = "Press ";
    let pane_mode = action_key(
        km,
        &[Action::SwitchToMode {
            input_mode: InputMode::Pane,
        }],
    )
    .first()
    .unwrap_or(&KeyWithModifier::new(BareKey::Char('?')))
    .pressed_label(", ");
    let plus = ", ";
    let p_left_separator = "<";
    let p = action_key(
        &mode_info.get_keybinds_for_mode(InputMode::Pane),
        &[Action::ToggleFloatingPanes, TO_NORMAL],
    )
    .first()
    .unwrap_or(&KeyWithModifier::new(BareKey::Char('?')))
    .pressed_label(", ");
    let p_right_separator = "> ";
    let to_hide = "to hide.";

    let len = display_width(&floating_panes)
        + display_width(&press)
        + display_width(&pane_mode)
        + display_width(&plus)
        + display_width(&p_left_separator)
        + display_width(&p)
        + display_width(&p_right_separator)
        + display_width(&to_hide)
        + 5;
    LinePart {
        part: format!(
            "{}{}{}{}{}{}{}{}{}{}",
            shortcut_left_separator,
            PaintStyle::new()
                .fg(orange_color)
                .bold()
                .paint(floating_panes),
            shortcut_right_separator,
            PaintStyle::new().fg(white_color).bold().paint(press),
            PaintStyle::new().fg(green_color).bold().paint(pane_mode),
            PaintStyle::new().fg(white_color).bold().paint(plus),
            PaintStyle::new()
                .fg(white_color)
                .bold()
                .paint(p_left_separator),
            PaintStyle::new().fg(green_color).bold().paint(p),
            PaintStyle::new()
                .fg(white_color)
                .bold()
                .paint(p_right_separator),
            PaintStyle::new().fg(white_color).bold().paint(to_hide),
        ),
        len,
        ..Default::default()
    }
}

pub fn locked_fullscreen_panes_to_hide(panes_to_hide: usize) -> LinePart {
    let text_color = Ink::Base;
    let green_color = Ink::Emphasis(2);
    let orange_color = Ink::Emphasis(0);
    let locked_text = " -- INTERFACE LOCKED -- ";
    let shortcut_left_separator = PaintStyle::new().fg(text_color).bold().paint(" (");
    let shortcut_right_separator = PaintStyle::new().fg(text_color).bold().paint("): ");
    let fullscreen = "FULLSCREEN";
    let puls = "+ ";
    let panes = panes_to_hide.to_string();
    let hide = " hidden panes";
    let len = display_width(&locked_text)
        + display_width(&fullscreen)
        + display_width(&puls)
        + display_width(&panes)
        + display_width(&hide)
        + 5;
    LinePart {
        part: format!(
            "{}{}{}{}{}{}{}",
            PaintStyle::new().fg(text_color).bold().paint(locked_text),
            shortcut_left_separator,
            PaintStyle::new().fg(orange_color).bold().paint(fullscreen),
            shortcut_right_separator,
            PaintStyle::new().fg(text_color).bold().paint(puls),
            PaintStyle::new().fg(green_color).bold().paint(panes),
            PaintStyle::new().fg(text_color).bold().paint(hide)
        ),
        len,
        ..Default::default()
    }
}

pub fn locked_floating_panes_are_visible() -> LinePart {
    let white_color = Ink::Base;
    let orange_color = Ink::Emphasis(0);
    let shortcut_left_separator = PaintStyle::new().fg(white_color).bold().paint(" (");
    let shortcut_right_separator = PaintStyle::new().fg(white_color).bold().paint(")");
    let locked_text = " -- INTERFACE LOCKED -- ";
    let floating_panes = "FLOATING PANES VISIBLE";

    let len = display_width(&locked_text) + display_width(&floating_panes);
    LinePart {
        part: format!(
            "{}{}{}{}",
            PaintStyle::new().fg(white_color).bold().paint(locked_text),
            shortcut_left_separator,
            PaintStyle::new()
                .fg(orange_color)
                .bold()
                .paint(floating_panes),
            shortcut_right_separator,
        ),
        len,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain_text(line_part: LinePart) -> String {
        crate::painting::visible_text(&line_part.to_string())
    }

    #[test]
    fn full_length_shortcut_with_key() {
        let keyvec = vec![KeyWithModifier::new(BareKey::Char('a'))];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " / <a> Foobar");
    }

    #[test]
    fn full_length_shortcut_with_key_first_element() {
        let keyvec = vec![KeyWithModifier::new(BareKey::Char('a'))];

        let ret = full_length_shortcut(true, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " <a> Foobar");
    }

    #[test]
    fn full_length_shortcut_without_key() {
        let keyvec = vec![];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, "");
    }

    #[test]
    fn full_length_shortcut_with_key_unprintable_1() {
        let keyvec = vec![KeyWithModifier::new(BareKey::Enter)];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " / <ENTER> Foobar");
    }

    #[test]
    fn full_length_shortcut_with_key_unprintable_2() {
        let keyvec = vec![KeyWithModifier::new(BareKey::Backspace)];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " / <BACKSPACE> Foobar");
    }

    #[test]
    fn full_length_shortcut_with_ctrl_key() {
        let keyvec = vec![KeyWithModifier::new(BareKey::Char('a')).with_ctrl_modifier()];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " / Ctrl a + <a> Foobar");
    }

    #[test]
    fn full_length_shortcut_with_alt_key() {
        let keyvec = vec![KeyWithModifier::new(BareKey::Char('a')).with_alt_modifier()];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " / Alt + <a> Foobar");
    }

    #[test]
    fn full_length_shortcut_with_homogenous_key_group() {
        let keyvec = vec![
            KeyWithModifier::new(BareKey::Char('a')),
            KeyWithModifier::new(BareKey::Char('b')),
            KeyWithModifier::new(BareKey::Char('c')),
        ];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " / <a|b|c> Foobar");
    }

    #[test]
    fn full_length_shortcut_with_heterogenous_key_group() {
        let keyvec = vec![
            KeyWithModifier::new(BareKey::Char('a')),
            KeyWithModifier::new(BareKey::Char('b')).with_ctrl_modifier(),
            KeyWithModifier::new(BareKey::Enter),
        ];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " / <a|Ctrl a, b|ENTER> Foobar");
    }

    #[test]
    fn full_length_shortcut_with_key_group_shared_ctrl_modifier() {
        let keyvec = vec![
            KeyWithModifier::new(BareKey::Char('a')).with_ctrl_modifier(),
            KeyWithModifier::new(BareKey::Char('b')).with_ctrl_modifier(),
            KeyWithModifier::new(BareKey::Char('c')).with_ctrl_modifier(),
        ];

        let ret = full_length_shortcut(false, keyvec, "Foobar");
        let ret = plain_text(ret);

        assert_eq!(ret, " / Ctrl a + <a|b|c> Foobar");
    }

    #[test]
    fn keybinds_wide() {
        let mode_info = ModeInfo {
            mode: InputMode::Pane,
            keybinds: vec![(
                InputMode::Pane,
                vec![
                    (
                        KeyWithModifier::new(BareKey::Left),
                        vec![Action::MoveFocus {
                            direction: Direction::Left,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Down),
                        vec![Action::MoveFocus {
                            direction: Direction::Down,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Up),
                        vec![Action::MoveFocus {
                            direction: Direction::Up,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Right),
                        vec![Action::MoveFocus {
                            direction: Direction::Right,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char('n')),
                        vec![
                            Action::NewPane {
                                direction: None,
                                pane_name: None,
                                start_suppressed: false,
                            },
                            TO_NORMAL,
                        ],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char('x')),
                        vec![Action::CloseFocus, TO_NORMAL],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char('f')),
                        vec![Action::ToggleFocusFullscreen, TO_NORMAL],
                    ),
                ],
            )],
            ..ModeInfo::default()
        };

        let ret = keybinds(&mode_info, "quicknav", 500);
        let ret = plain_text(ret);

        assert_eq!(
            ret,
            " <n> New / <←↓↑→> Change Focus / <x> Close / <f> Toggle Fullscreen",
        );
    }

    #[test]
    fn keybinds_tight_width() {
        let mode_info = ModeInfo {
            mode: InputMode::Pane,
            keybinds: vec![(
                InputMode::Pane,
                vec![
                    (
                        KeyWithModifier::new(BareKey::Left),
                        vec![Action::MoveFocus {
                            direction: Direction::Left,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Down),
                        vec![Action::MoveFocus {
                            direction: Direction::Down,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Up),
                        vec![Action::MoveFocus {
                            direction: Direction::Up,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Right),
                        vec![Action::MoveFocus {
                            direction: Direction::Right,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char('n')),
                        vec![
                            Action::NewPane {
                                direction: None,
                                pane_name: None,
                                start_suppressed: false,
                            },
                            TO_NORMAL,
                        ],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char('x')),
                        vec![Action::CloseFocus, TO_NORMAL],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char('f')),
                        vec![Action::ToggleFocusFullscreen, TO_NORMAL],
                    ),
                ],
            )],
            ..ModeInfo::default()
        };

        let ret = keybinds(&mode_info, "quicknav", 35);
        let ret = plain_text(ret);

        assert_eq!(ret, " <n> New / <←↓↑→> Move ... ");
    }

    #[test]
    fn keybinds_wide_weird_keys() {
        let mode_info = ModeInfo {
            mode: InputMode::Pane,
            keybinds: vec![(
                InputMode::Pane,
                vec![
                    (
                        KeyWithModifier::new(BareKey::Char('a')).with_ctrl_modifier(),
                        vec![Action::MoveFocus {
                            direction: Direction::Left,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Enter).with_ctrl_modifier(),
                        vec![Action::MoveFocus {
                            direction: Direction::Down,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char('1')).with_ctrl_modifier(),
                        vec![Action::MoveFocus {
                            direction: Direction::Up,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Char(' ')).with_ctrl_modifier(),
                        vec![Action::MoveFocus {
                            direction: Direction::Right,
                        }],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Backspace),
                        vec![
                            Action::NewPane {
                                direction: None,
                                pane_name: None,
                                start_suppressed: false,
                            },
                            TO_NORMAL,
                        ],
                    ),
                    (
                        KeyWithModifier::new(BareKey::Esc),
                        vec![Action::CloseFocus, TO_NORMAL],
                    ),
                    (
                        KeyWithModifier::new(BareKey::End),
                        vec![Action::ToggleFocusFullscreen, TO_NORMAL],
                    ),
                ],
            )],
            ..ModeInfo::default()
        };

        let ret = keybinds(&mode_info, "quicknav", 500);
        let ret = plain_text(ret);

        assert_eq!(ret, " <BACKSPACE> New / Ctrl a + <a|ENTER|1|SPACE> Change Focus / <ESC> Close / <END> Toggle Fullscreen");
    }
}
