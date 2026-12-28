use super::{
    find_targets, JumpCharacter, JumpRow, JumpTarget, LabeledJump, VisibleArea, LABEL_ALPHABET,
};
use unicode_width::UnicodeWidthChar;

fn row(line: usize, continues_previous_row: bool, text: &str) -> JumpRow {
    let mut characters: Vec<JumpCharacter> = vec![];
    let mut column = 0;
    for character in text.chars() {
        let width = character.width().unwrap_or(0);
        match characters.last().copied() {
            Some(previous) if width == 0 => characters.push(JumpCharacter {
                character,
                starts_unit: false,
                ..previous
            }),
            _ => {
                characters.push(JumpCharacter {
                    character,
                    column,
                    width,
                    starts_unit: true,
                });
                column += width;
            },
        }
    }
    JumpRow {
        line,
        continues_previous_row,
        characters,
    }
}

fn rows(lines: &[&str]) -> Vec<JumpRow> {
    lines
        .iter()
        .enumerate()
        .map(|(line, text)| row(line, false, text))
        .collect()
}

fn area(lines: usize) -> VisibleArea {
    VisibleArea {
        lines: 0..lines,
        columns: usize::MAX,
    }
}

fn find(lines: &[&str], query: &str, cursor: (usize, usize)) -> Vec<JumpTarget> {
    find_targets(&rows(lines), &area(lines.len()), query, cursor, &[])
}

fn labels(targets: &[JumpTarget]) -> Vec<(usize, usize, Option<char>)> {
    targets
        .iter()
        .map(|target| (target.line, target.column, target.label))
        .collect()
}

fn used_labels(targets: &[JumpTarget]) -> Vec<char> {
    targets.iter().filter_map(|target| target.label).collect()
}

const NOWHERE: (usize, usize) = (usize::MAX, usize::MAX);

#[test]
fn empty_query_has_no_targets() {
    assert!(find(&["alpha beta"], "", (0, 0)).is_empty());
}

#[test]
fn one_character_is_enough_to_label_matches() {
    let targets = find(&["x.x"], "x", NOWHERE);

    assert_eq!(targets.len(), 2);
    assert!(targets.iter().all(|target| target.label.is_some()));
}

#[test]
fn matching_is_case_sensitive_and_accepts_spaces_and_wide_text() {
    assert_eq!(find(&["Foo foo"], "Foo", NOWHERE).len(), 1);
    assert_eq!(find(&["a b a b"], "a b", NOWHERE).len(), 2);
    assert_eq!(
        labels(&find(&["中文 中文"], "文", (0, 0))),
        vec![(0, 2, Some('a')), (0, 7, Some('s'))]
    );
}

#[test]
fn matches_nearest_the_cursor_are_labeled_first() {
    let targets = find(&["ab  ab", "ab ab   ab", "ab"], "ab", (1, 4));

    assert_eq!(
        labels(&targets),
        vec![
            (0, 0, Some('g')),
            (0, 4, Some('f')),
            (1, 0, Some('s')),
            (1, 3, Some('a')),
            (1, 8, Some('d')),
            (2, 0, Some('h')),
        ]
    );
}

#[test]
fn equal_distances_are_broken_by_position() {
    assert_eq!(
        labels(&find(&["x", "--", "x"], "x", (1, 0))),
        vec![(0, 0, Some('a')), (2, 0, Some('s'))]
    );
}

#[test]
fn a_letter_that_continues_a_match_is_not_a_label() {
    let targets = find(&["xa xs xd x."], "x", NOWHERE);
    let used = used_labels(&targets);

    assert!(!used.contains(&'a') && !used.contains(&'s') && !used.contains(&'d'));
    assert_eq!(used.len(), 4);
}

#[test]
fn excluding_a_lowercase_letter_keeps_its_uppercase_label() {
    let line = format!("qa {}", "q ".repeat(LABEL_ALPHABET.len()));
    let used = used_labels(&find(&[&line], "q", NOWHERE));

    assert!(!used.contains(&'a'));
    assert!(used.contains(&'A'));
}

#[test]
fn overlapping_occurrences_exclude_letters_without_becoming_targets() {
    let targets = find(&["aaab aa aa aa"], "aa", NOWHERE);
    let used = used_labels(&targets);

    assert_eq!(
        targets
            .iter()
            .map(|target| target.column)
            .collect::<Vec<_>>(),
        vec![0, 5, 8, 11]
    );
    assert!(!used.contains(&'a'), "{used:?}");
    assert!(!used.contains(&'b'), "{used:?}");
}

#[test]
fn the_match_at_the_cursor_gets_no_label() {
    assert_eq!(
        labels(&find(&["ab ab"], "ab", (0, 0))),
        vec![(0, 0, None), (0, 3, Some('a'))]
    );
}

#[test]
fn a_match_that_starts_with_a_zero_width_character_gets_no_label() {
    assert_eq!(
        labels(&find(&["e\u{301}"], "\u{301}", NOWHERE)),
        vec![(0, 0, None)]
    );
}

#[test]
fn uppercase_labels_follow_when_lowercase_run_out_and_the_rest_stay_bare() {
    let line = ".".repeat(LABEL_ALPHABET.len() * 2 + 3);
    let targets = find(&[&line], ".", NOWHERE);

    let mut used = used_labels(&targets);
    assert_eq!(used.len(), LABEL_ALPHABET.len() * 2);
    assert_eq!(targets.len() - used.len(), 3);
    used.sort_unstable();
    used.dedup();
    assert_eq!(used.len(), LABEL_ALPHABET.len() * 2);
}

#[test]
fn lowercase_labels_are_used_before_uppercase() {
    let line = ".".repeat(LABEL_ALPHABET.len() + 1);
    let targets = find(&[&line], ".", (0, 100));

    assert_eq!(targets[0].label, Some('A'));
    assert!(targets[1..]
        .iter()
        .all(|target| target.label.is_some_and(|label| label.is_ascii_lowercase())));
}

#[test]
fn a_surviving_match_keeps_its_letter() {
    let lines = ["fa fo fo"];
    let first = find(&lines, "f", NOWHERE);
    let narrowed = find_targets(&rows(&lines), &area(1), "fo", (0, 8), &first);

    assert_eq!(narrowed.len(), 2);
    assert_eq!(narrowed[0].label, first[1].label);
    assert_eq!(narrowed[1].label, first[2].label);
}

#[test]
fn a_surviving_match_gets_a_new_letter_when_its_own_continues_the_query() {
    let previous = [JumpTarget {
        label: Some('a'),
        line: 0,
        column: 0,
        first_unit_width: 1,
        end_line: 0,
        end_column: 1,
    }];
    let targets = find_targets(&rows(&["xya"]), &area(1), "xy", NOWHERE, &previous);

    assert_eq!(targets[0].label, Some('s'));
}

#[test]
fn letters_survive_a_typo_that_matches_nothing() {
    let rows = rows(&["fa fo fo"]);
    let mut jump = LabeledJump::default();
    jump.push_text("fo");
    jump.refresh(&rows, &area(1), (0, 0));
    let first = labels(jump.targets());

    jump.push_text("!");
    jump.refresh(&rows, &area(1), (0, 0));
    assert!(jump.has_no_matches());

    assert!(jump.pop_character());
    jump.refresh(&rows, &area(1), (0, 0));
    assert_eq!(labels(jump.targets()), first);
}

#[test]
fn an_emptied_query_forgets_the_letters_and_popping_it_again_reports_nothing_left() {
    let rows = rows(&["ab"]);
    let mut jump = LabeledJump::default();
    jump.push_text("a");
    jump.refresh(&rows, &area(1), NOWHERE);

    assert!(jump.pop_character());
    jump.refresh(&rows, &area(1), NOWHERE);
    assert!(jump.targets().is_empty());
    assert!(!jump.has_no_matches());
    assert!(!jump.pop_character());
}

#[test]
fn a_match_may_run_across_wrapped_rows_and_past_the_visible_ones() {
    let rows = vec![
        row(0, false, "abc"),
        row(1, true, "def"),
        row(2, true, "ghi"),
    ];

    let targets = find_targets(&rows, &area(1), "bcdefg", NOWHERE, &[]);

    assert_eq!(targets.len(), 1);
    assert_eq!(
        (targets[0].line, targets[0].column, targets[0].end_line),
        (0, 1, 2)
    );
    assert_eq!(targets[0].end_column, 1);
    assert!(find_targets(&rows, &area(1), "def", NOWHERE, &[]).is_empty());
}

#[test]
fn a_match_does_not_run_across_rows_that_were_not_wrapped() {
    assert!(find(&["abc", "def"], "cd", NOWHERE).is_empty());
}

#[test]
fn a_character_that_follows_a_match_across_a_wrap_is_not_a_label() {
    let rows = vec![row(0, false, "q q"), row(1, true, "a q")];

    let targets = find_targets(&rows, &area(2), "q", NOWHERE, &[]);

    assert_eq!(targets.len(), 3);
    assert!(!used_labels(&targets).contains(&'a'));
}

#[test]
fn matches_starting_right_of_the_visible_columns_are_left_out() {
    let visible = VisibleArea {
        lines: 0..1,
        columns: 3,
    };

    let targets = find_targets(&rows(&["x..x"]), &visible, "x", NOWHERE, &[]);

    assert_eq!(labels(&targets), vec![(0, 0, Some('a'))]);
}
