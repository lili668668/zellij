use std::collections::{HashMap, HashSet};
use std::ops::Range;

pub const LABEL_ALPHABET: &str = "asdfghjklqwertyuiopzxcvbnm";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JumpTarget {
    pub label: Option<char>,
    pub line: usize,
    pub column: usize,
    pub first_unit_width: usize,
    pub end_line: usize,
    pub end_column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JumpCharacter {
    pub character: char,
    pub column: usize,
    pub width: usize,
    pub starts_unit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JumpRow {
    pub line: usize,
    pub continues_previous_row: bool,
    pub characters: Vec<JumpCharacter>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleArea {
    pub lines: Range<usize>,
    pub columns: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabeledJump {
    query: String,
    targets: Vec<JumpTarget>,
    assigned: Vec<JumpTarget>,
}

impl LabeledJump {
    pub fn query(&self) -> &str {
        &self.query
    }
    pub fn query_length(&self) -> usize {
        self.query.chars().count()
    }
    pub fn targets(&self) -> &[JumpTarget] {
        &self.targets
    }
    pub fn has_no_matches(&self) -> bool {
        !self.query.is_empty() && self.targets.is_empty()
    }
    pub fn target_for_label(&self, label: char) -> Option<JumpTarget> {
        self.targets
            .iter()
            .find(|target| target.label == Some(label))
            .copied()
    }
    pub fn push_text(&mut self, text: &str) {
        self.query.push_str(text);
    }
    pub fn pop_character(&mut self) -> bool {
        self.query.pop().is_some()
    }
    pub fn forget_labels(&mut self) {
        self.targets.clear();
        self.assigned.clear();
    }
    pub fn refresh(&mut self, rows: &[JumpRow], area: &VisibleArea, cursor: (usize, usize)) {
        self.targets = find_targets(rows, area, &self.query, cursor, &self.assigned);
        if self.query.is_empty() {
            self.assigned.clear();
        } else if !self.targets.is_empty() {
            self.assigned = self.targets.clone();
        }
    }
}

pub fn find_targets(
    rows: &[JumpRow],
    area: &VisibleArea,
    query: &str,
    cursor: (usize, usize),
    previous: &[JumpTarget],
) -> Vec<JumpTarget> {
    let needle: Vec<char> = query.chars().collect();
    let length = needle.len();
    if length == 0 {
        return Vec::new();
    }

    let mut targets = Vec::new();
    let mut unlabelable = HashSet::new();
    let mut continuations = HashSet::new();

    for logical_line in rows.chunk_by(|_, next| next.continues_previous_row) {
        let characters: Vec<(usize, JumpCharacter)> = logical_line
            .iter()
            .flat_map(|row| {
                row.characters
                    .iter()
                    .map(|character| (row.line, *character))
            })
            .collect();
        let mut taken_until = 0;
        for (index, window) in characters.windows(length).enumerate() {
            let (line, first) = window[0];
            if !area.lines.contains(&line) || first.column >= area.columns {
                continue;
            }
            let matches = window
                .iter()
                .map(|(_, character)| character.character)
                .eq(needle.iter().copied());
            if !matches {
                continue;
            }
            if let Some((_, next)) = characters.get(index + length) {
                continuations.insert(next.character);
            }
            if index < taken_until {
                continue;
            }
            taken_until = index + length;
            let (end_line, last) = window[length - 1];
            if !first.starts_unit || (line, first.column) == cursor {
                unlabelable.insert(targets.len());
            }
            targets.push(JumpTarget {
                label: None,
                line,
                column: first.column,
                first_unit_width: first.width,
                end_line,
                end_column: last.column + last.width,
            });
        }
    }

    assign_labels(&mut targets, cursor, previous, &continuations, &unlabelable);
    targets
}

fn assign_labels(
    targets: &mut [JumpTarget],
    cursor: (usize, usize),
    previous: &[JumpTarget],
    continuations: &HashSet<char>,
    unlabelable: &HashSet<usize>,
) {
    let previous: HashMap<(usize, usize), char> = previous
        .iter()
        .filter_map(|target| Some(((target.line, target.column), target.label?)))
        .collect();
    let mut used = HashSet::new();
    let mut unassigned = Vec::new();

    for (index, target) in targets.iter_mut().enumerate() {
        if unlabelable.contains(&index) {
            continue;
        }
        match previous.get(&(target.line, target.column)) {
            Some(&label) if !continuations.contains(&label) => {
                target.label = Some(label);
                used.insert(label);
            },
            _ => unassigned.push(index),
        }
    }

    unassigned.sort_by_key(|&index| {
        let target = &targets[index];
        (
            target.line.abs_diff(cursor.0),
            target.column.abs_diff(cursor.1),
            target.line,
            target.column,
        )
    });

    let labels = LABEL_ALPHABET
        .chars()
        .chain(
            LABEL_ALPHABET
                .chars()
                .map(|label| label.to_ascii_uppercase()),
        )
        .filter(|label| !continuations.contains(label) && !used.contains(label));
    for (index, label) in unassigned.into_iter().zip(labels) {
        targets[index].label = Some(label);
    }
}

#[cfg(test)]
#[path = "./unit/labeled_jump_tests.rs"]
mod labeled_jump_tests;
