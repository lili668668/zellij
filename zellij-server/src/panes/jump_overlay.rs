use crate::output::{CharacterChunk, HighlightSelection};
use crate::panes::labeled_jump::JumpTarget;
use crate::panes::selection::Selection;
use crate::panes::terminal_character::{AnsiCode, TerminalCharacter};
use zellij_utils::data::{HighlightLayer, Style};
use zellij_utils::position::Position;

pub struct ChunkPlacement {
    pub line: usize,
    pub content_x: usize,
    pub content_y: usize,
}

pub fn draw_jump_overlay(
    chunk: &mut CharacterChunk,
    targets: &[JumpTarget],
    placement: ChunkPlacement,
    style: &Style,
) {
    let line = placement.line;
    let targets_on_line: Vec<&JumpTarget> = targets
        .iter()
        .filter(|target| (target.line..=target.end_line).contains(&line))
        .collect();
    draw_characters(chunk, &targets_on_line, line, placement.content_x);

    let row = chunk.y.saturating_sub(placement.content_y);
    let foreground: AnsiCode = style.colors.text_unselected.background.into();
    let labelled_here = targets_on_line
        .iter()
        .filter(|target| target.line == line && target.label.is_some());
    for target in labelled_here {
        chunk.add_selection_and_colors(
            highlight(
                row,
                (target.column, target.column + 1),
                style.colors.text_unselected.emphasis_0.into(),
                foreground,
                true,
            ),
            placement.content_x,
            placement.content_y,
        );
    }
    for target in &targets_on_line {
        let start = if target.line == line {
            target.column
        } else {
            0
        };
        let end = if target.end_line == line {
            target.end_column
        } else {
            u16::MAX as usize
        };
        chunk.add_selection_and_colors(
            highlight(
                row,
                (start, end),
                style.colors.text_unselected.emphasis_2.into(),
                foreground,
                false,
            ),
            placement.content_x,
            placement.content_y,
        );
    }
}

fn draw_characters(
    chunk: &mut CharacterChunk,
    targets_on_line: &[&JumpTarget],
    line: usize,
    content_x: usize,
) {
    let mut column = chunk.x.saturating_sub(content_x);
    let mut replaced_up_to_column = 0;
    let characters = std::mem::take(&mut chunk.terminal_characters);
    for mut character in characters {
        let width = character.width();
        if column < replaced_up_to_column {
            column += width;
            continue;
        }
        let is_matched = targets_on_line.iter().any(|target| {
            (target.line, target.column) <= (line, column)
                && (line, column) < (target.end_line, target.end_column)
        });
        character.styles.update(|styles| {
            if is_matched {
                styles.dim = Some(AnsiCode::Reset);
                styles.reverse = Some(AnsiCode::Reset);
                styles.hidden = Some(AnsiCode::Reset);
            } else {
                styles.dim = Some(AnsiCode::On);
            }
        });
        let labelled = targets_on_line.iter().find_map(|target| {
            let starts_here = target.line == line && target.column == column;
            target
                .label
                .filter(|_| starts_here)
                .map(|label| (label, target.first_unit_width))
        });
        match labelled {
            Some((label, unit_width)) => {
                chunk
                    .terminal_characters
                    .push(TerminalCharacter::new_singlewidth_styled(
                        label,
                        character.styles.clone(),
                    ));
                for _ in 1..unit_width {
                    chunk
                        .terminal_characters
                        .push(TerminalCharacter::new_singlewidth_styled(
                            ' ',
                            character.styles.clone(),
                        ));
                }
                replaced_up_to_column = column + unit_width;
            },
            None => chunk.terminal_characters.push(character),
        }
        column += width;
    }
}

fn highlight(
    row: usize,
    columns: (usize, usize),
    background: AnsiCode,
    foreground: AnsiCode,
    bold: bool,
) -> HighlightSelection {
    let position = |column: usize| Position::new(row as i32, column.min(u16::MAX as usize) as u16);
    let mut selection = Selection::default();
    selection.set_start_and_end_positions(position(columns.0), position(columns.1));
    HighlightSelection {
        selection,
        bg: Some(background),
        fg: Some(foreground),
        bold,
        italic: false,
        underline: false,
        layer: HighlightLayer::ActionFeedback,
    }
}
