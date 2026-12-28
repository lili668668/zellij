mod compact_bar;
mod fixtures;
mod harness;
mod logic;
mod mode_hints;
mod prefix_key;
mod scroll_jump;
mod scroll_selection;
mod status_bar;
mod system_stats;
mod tab_bar;

pub fn position_char(position: usize) -> char {
    char::from_digit((position % 36) as u32, 36).unwrap()
}
