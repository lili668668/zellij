use std::collections::{BTreeMap, BTreeSet};

use zellij_tile::prelude::*;

use crate::painting::{plain_width, Ink, PaintStyle, Painted, PaintedLine};
use crate::status_bar::LinePart;

pub const REFRESH_SECONDS: f64 = 5.0;
pub const ROUND_EXPIRY_MS: u64 = 15_000;
pub const ITEM_CONTEXT_KEY: &str = "bars_system_stats_item";
pub const ROUND_CONTEXT_KEY: &str = "bars_system_stats_round";
const MAX_DISK_CHARS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Cpu,
    Memory,
    Disk,
    Battery,
}

impl Item {
    pub const ALL: [Item; 4] = [Item::Cpu, Item::Memory, Item::Disk, Item::Battery];

    pub fn name(self) -> &'static str {
        match self {
            Item::Cpu => "cpu",
            Item::Memory => "memory",
            Item::Disk => "disk",
            Item::Battery => "battery",
        }
    }

    fn named(name: &str) -> Option<Item> {
        Item::ALL.into_iter().find(|item| item.name() == name)
    }

    fn command_line(self, directory: &str) -> Vec<String> {
        let script = |name: &str| vec![format!("{}/{}", directory.trim_end_matches('/'), name)];
        match self {
            Item::Cpu => script("cpu_idle"),
            Item::Memory => script("mem_free"),
            Item::Disk => script("disk_free"),
            Item::Battery => vec!["pmset".to_owned(), "-g".to_owned(), "batt".to_owned()],
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Battery {
    #[default]
    Unknown,
    Absent,
    Present {
        percent: u8,
        on_ac: bool,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub cpu: Option<u8>,
    pub memory: Option<u8>,
    pub disk: Option<String>,
    pub battery: Battery,
}

impl Stats {
    fn record(&mut self, item: Item, stdout: Option<&[u8]>) {
        match item {
            Item::Cpu => self.cpu = stdout.and_then(parse_percent),
            Item::Memory => self.memory = stdout.and_then(parse_percent),
            Item::Disk => self.disk = stdout.and_then(parse_disk),
            Item::Battery => self.battery = stdout.map(parse_battery).unwrap_or_default(),
        }
    }
}

fn first_line(stdout: &[u8]) -> Option<&str> {
    let line = stdout.split(|byte| *byte == b'\n').next()?;
    let line = std::str::from_utf8(line).ok()?.trim();
    let printable = line.chars().all(|c| c.is_ascii_graphic() || c == ' ');
    (!line.is_empty() && printable).then_some(line)
}

fn percent_from(text: &str) -> Option<u8> {
    text.parse::<u8>().ok().filter(|percent| *percent <= 100)
}

fn parse_percent(stdout: &[u8]) -> Option<u8> {
    first_line(stdout).and_then(percent_from)
}

fn parse_disk(stdout: &[u8]) -> Option<String> {
    first_line(stdout)
        .filter(|line| line.len() <= MAX_DISK_CHARS)
        .map(str::to_owned)
}

fn parse_battery(stdout: &[u8]) -> Battery {
    let text = String::from_utf8_lossy(stdout);
    let mut lines = text.lines();
    let source = lines.next().unwrap_or_default();
    let on_ac = if source.contains("'AC Power'") {
        true
    } else if source.contains("'Battery Power'") {
        false
    } else {
        return Battery::Unknown;
    };
    let Some(battery) = lines.find(|line| line.contains("InternalBattery")) else {
        return Battery::Absent;
    };
    battery
        .split(';')
        .next()
        .and_then(|charge| charge.split_whitespace().last())
        .and_then(|charge| charge.strip_suffix('%'))
        .and_then(percent_from)
        .map(|percent| Battery::Present { percent, on_ac })
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatsCommand {
    pub command_line: Vec<String>,
    pub context: BTreeMap<String, String>,
}

#[derive(Debug)]
struct Round {
    number: u64,
    started_ms: u64,
    waiting: BTreeSet<Item>,
}

/// The readings every status bar slot shows, and the one timer chain that refreshes them
/// while a slot wants them and a client is there to see them.
#[derive(Debug, Default)]
pub struct SystemStats {
    stats: Stats,
    directory: Option<String>,
    clients: BTreeSet<ClientId>,
    polling: bool,
    round: Option<Round>,
    rounds_started: u64,
    timer_armed: bool,
    timer_request: Option<f64>,
    commands: Vec<StatsCommand>,
}

impl SystemStats {
    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    pub fn set_directory(&mut self, directory: Option<String>, now_ms: u64) {
        self.directory = directory;
        self.resume_or_pause(now_ms);
    }

    pub fn client_connected(&mut self, client_id: ClientId, now_ms: u64) {
        self.clients.insert(client_id);
        self.resume_or_pause(now_ms);
    }

    pub fn client_disconnected(&mut self, client_id: ClientId, now_ms: u64) {
        self.clients.remove(&client_id);
        self.resume_or_pause(now_ms);
    }

    /// Returns whether a reading changed, which here means one was given up on.
    pub fn timer_fired(&mut self, now_ms: u64) -> bool {
        self.timer_armed = false;
        if !self.polling {
            return false;
        }
        let changed = self.start_round(now_ms);
        self.arm_timer();
        changed
    }

    /// Returns whether a reading changed.
    pub fn command_finished(
        &mut self,
        exit_code: Option<i32>,
        stdout: &[u8],
        context: &BTreeMap<String, String>,
    ) -> bool {
        let item = context
            .get(ITEM_CONTEXT_KEY)
            .and_then(|name| Item::named(name));
        let number = context
            .get(ROUND_CONTEXT_KEY)
            .and_then(|number| number.parse::<u64>().ok());
        let (Some(item), Some(number), Some(round)) = (item, number, self.round.as_mut()) else {
            return false;
        };
        if round.number != number || !round.waiting.remove(&item) {
            return false;
        }
        if round.waiting.is_empty() {
            self.round = None;
        }
        let before = self.stats.clone();
        self.stats
            .record(item, (exit_code == Some(0)).then_some(stdout));
        before != self.stats
    }

    pub fn take_commands(&mut self) -> Vec<StatsCommand> {
        std::mem::take(&mut self.commands)
    }

    pub fn take_timer_request(&mut self) -> Option<f64> {
        self.timer_request.take()
    }

    fn resume_or_pause(&mut self, now_ms: u64) {
        let was_polling = self.polling;
        self.polling = self.directory.is_some() && !self.clients.is_empty();
        if self.polling && !was_polling {
            self.start_round(now_ms);
            self.arm_timer();
        }
    }

    fn arm_timer(&mut self) {
        if !self.timer_armed {
            self.timer_armed = true;
            self.timer_request = Some(REFRESH_SECONDS);
        }
    }

    fn start_round(&mut self, now_ms: u64) -> bool {
        let Some(directory) = self.directory.as_deref() else {
            return false;
        };
        let before = self.stats.clone();
        if let Some(round) = self.round.as_ref() {
            if now_ms.saturating_sub(round.started_ms) < ROUND_EXPIRY_MS {
                return false;
            }
            for item in &round.waiting {
                self.stats.record(*item, None);
            }
        }
        self.rounds_started += 1;
        let number = self.rounds_started;
        for item in Item::ALL {
            let context = BTreeMap::from([
                (ITEM_CONTEXT_KEY.to_owned(), item.name().to_owned()),
                (ROUND_CONTEXT_KEY.to_owned(), number.to_string()),
            ]);
            self.commands.push(StatsCommand {
                command_line: item.command_line(directory),
                context,
            });
        }
        self.round = Some(Round {
            number,
            started_ms: now_ms,
            waiting: Item::ALL.into_iter().collect(),
        });
        before != self.stats
    }

    #[cfg(test)]
    pub fn pending_round(&self) -> Option<u64> {
        self.round.as_ref().map(|round| round.number)
    }
}

fn segments(stats: &Stats, locked: bool) -> Vec<Vec<Painted<'static>>> {
    let label = PaintStyle::new().fg(Ink::Base);
    let value = label.bold();
    let segment = |name: &str, reading: String| {
        vec![label.paint(format!(" {}: ", name)), value.paint(reading)]
    };
    let unknown = || "--".to_owned();
    let percent = |reading: Option<u8>| {
        reading
            .map(|percent| format!("{}%", percent))
            .unwrap_or_else(unknown)
    };

    let mut segments = vec![];
    if locked {
        segments.push(vec![PaintStyle::new()
            .fg(Ink::Emphasis(0))
            .bold()
            .paint(" LOCK")]);
    }
    segments.push(segment("c", percent(stats.cpu)));
    segments.push(segment("m", percent(stats.memory)));
    segments.push(segment("d", stats.disk.clone().unwrap_or_else(unknown)));
    match stats.battery {
        Battery::Unknown => segments.push(segment("b", unknown())),
        Battery::Present { percent, on_ac } => segments.push(segment(
            "b",
            format!("{}% {}", percent, if on_ac { "AC" } else { "BAT" }),
        )),
        Battery::Absent => {},
    }
    segments
}

pub fn stats_line(stats: &Stats, locked: bool, max_len: usize) -> LinePart {
    let mut shown: Vec<Painted> = vec![];
    let mut len = 0;
    for segment in segments(stats, locked) {
        let width = plain_width(&PaintedLine(&segment));
        if len + width > max_len {
            break;
        }
        len += width;
        shown.extend(segment);
    }
    LinePart {
        part: PaintedLine(&shown).opaque(),
        len,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PMSET_AC: &str = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=22610019)\t100%; charged; 0:00 remaining present: true\n";
    const PMSET_BATTERY: &str = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=22610019)\t87%; discharging; 4:10 remaining present: true\n";

    fn polling_at(now_ms: u64) -> SystemStats {
        let mut stats = SystemStats::default();
        stats.client_connected(1, now_ms);
        stats.set_directory(Some("/scripts/".to_owned()), now_ms);
        stats
    }

    fn reply(stats: &mut SystemStats, command: &StatsCommand, stdout: &str) -> bool {
        stats.command_finished(Some(0), stdout.as_bytes(), &command.context)
    }

    #[test]
    fn percentages_are_whole_numbers_from_the_first_line() {
        assert_eq!(parse_percent(b"91\n"), Some(91));
        assert_eq!(parse_percent(b" 0 \r\nmore\n"), Some(0));
        for bad in ["", "\n", "101\n", "-1\n", "91.5\n", "91%\n", "\u{1b}[31m91"] {
            assert_eq!(parse_percent(bad.as_bytes()), None, "{:?}", bad);
        }
    }

    #[test]
    fn the_free_disk_space_is_kept_as_written_unless_it_could_break_the_line() {
        assert_eq!(parse_disk(b"102G\nrest\n").as_deref(), Some("102G"));
        for bad in [
            "",
            "10\u{7}G",
            "10\tG",
            "\u{1b}[2J",
            "1234567890123",
            "１０G",
        ] {
            assert_eq!(parse_disk(bad.as_bytes()), None, "{:?}", bad);
        }
    }

    #[test]
    fn pmset_output_names_the_charge_and_the_power_source() {
        assert_eq!(
            parse_battery(PMSET_AC.as_bytes()),
            Battery::Present {
                percent: 100,
                on_ac: true
            }
        );
        assert_eq!(
            parse_battery(PMSET_BATTERY.as_bytes()),
            Battery::Present {
                percent: 87,
                on_ac: false
            }
        );
        assert_eq!(
            parse_battery(b"Now drawing from 'AC Power'\n"),
            Battery::Absent
        );
        for bad in [
            "",
            "garbage\n",
            "Now drawing from 'AC Power'\n -InternalBattery-0\tunknown\n",
        ] {
            assert_eq!(parse_battery(bad.as_bytes()), Battery::Unknown, "{:?}", bad);
        }
    }

    #[test]
    fn a_round_runs_the_three_scripts_and_pmset() {
        let mut stats = polling_at(0);
        let commands: Vec<Vec<String>> = stats
            .take_commands()
            .into_iter()
            .map(|command| command.command_line)
            .collect();
        assert_eq!(
            commands,
            vec![
                vec!["/scripts/cpu_idle".to_owned()],
                vec!["/scripts/mem_free".to_owned()],
                vec!["/scripts/disk_free".to_owned()],
                vec!["pmset".to_owned(), "-g".to_owned(), "batt".to_owned()],
            ]
        );
        assert_eq!(stats.take_timer_request(), Some(REFRESH_SECONDS));
    }

    #[test]
    fn nothing_runs_without_both_a_directory_and_a_client() {
        let mut stats = SystemStats::default();
        stats.set_directory(Some("/scripts".to_owned()), 0);
        assert!(stats.take_commands().is_empty());
        assert_eq!(stats.take_timer_request(), None);
        let mut stats = SystemStats::default();
        stats.client_connected(1, 0);
        assert!(stats.take_commands().is_empty());
        assert_eq!(stats.take_timer_request(), None);
    }

    #[test]
    fn attaching_and_adding_slots_again_starts_no_second_timer() {
        let mut stats = polling_at(0);
        stats.take_commands();
        stats.take_timer_request();
        stats.client_connected(1, 10);
        stats.client_connected(2, 20);
        stats.set_directory(Some("/scripts".to_owned()), 30);
        assert!(stats.take_commands().is_empty());
        assert_eq!(stats.take_timer_request(), None);
    }

    #[test]
    fn a_new_round_waits_for_every_result_of_the_last() {
        let mut stats = polling_at(0);
        let commands = stats.take_commands();
        stats.take_timer_request();
        for command in &commands[..3] {
            reply(&mut stats, command, "50");
        }
        stats.timer_fired(5_000);
        assert!(stats.take_commands().is_empty());
        assert_eq!(stats.take_timer_request(), Some(REFRESH_SECONDS));
        reply(&mut stats, &commands[3], PMSET_AC);
        stats.timer_fired(10_000);
        assert_eq!(stats.take_commands().len(), 4);
    }

    #[test]
    fn a_lost_result_expires_and_its_late_arrival_is_ignored() {
        let mut stats = polling_at(0);
        let first = stats.take_commands();
        assert!(reply(&mut stats, &first[0], "91"));
        assert!(reply(&mut stats, &first[1], "78"));
        stats.timer_fired(5_000);
        stats.take_commands();
        stats.timer_fired(10_000);
        assert!(stats.take_commands().is_empty());
        stats.timer_fired(15_000);
        let second = stats.take_commands();
        assert_eq!(second.len(), 4);
        assert!(!reply(&mut stats, &first[2], "102G"));
        assert_eq!(stats.stats().disk, None);
        assert!(reply(&mut stats, &second[2], "99G"));
        assert_eq!(stats.stats().disk.as_deref(), Some("99G"));
        for command in [&second[0], &second[1], &second[3]] {
            reply(&mut stats, command, "");
        }
        assert_eq!(stats.pending_round(), None);
    }

    #[test]
    fn a_reading_given_up_on_is_no_longer_shown() {
        let mut stats = polling_at(0);
        let first = stats.take_commands();
        for command in &first {
            reply(&mut stats, command, "50");
        }
        stats.timer_fired(5_000);
        stats.take_commands();
        assert!(stats.timer_fired(20_000));
        assert_eq!(stats.stats(), &Stats::default());
    }

    #[test]
    fn only_a_changed_reading_asks_for_a_redraw() {
        let mut stats = polling_at(0);
        let first = stats.take_commands();
        assert!(reply(&mut stats, &first[0], "91"));
        assert!(!reply(&mut stats, &first[0], "12"), "answered already");
        for command in &first[1..] {
            reply(&mut stats, command, "");
        }
        stats.timer_fired(5_000);
        let second = stats.take_commands();
        assert!(!reply(&mut stats, &second[0], "91"));
        assert!(!reply(&mut stats, &second[1], ""));
    }

    #[test]
    fn a_failed_command_leaves_its_reading_unknown() {
        let mut stats = polling_at(0);
        let first = stats.take_commands();
        assert!(reply(&mut stats, &first[0], "91"));
        for command in &first[1..] {
            reply(&mut stats, command, "");
        }
        stats.timer_fired(5_000);
        let second = stats.take_commands();
        assert!(stats.command_finished(Some(2), b"91", &second[0].context));
        assert_eq!(stats.stats().cpu, None);
    }

    #[test]
    fn detaching_stops_the_timer_and_attaching_polls_at_once() {
        let mut stats = polling_at(0);
        for command in stats.take_commands() {
            reply(&mut stats, &command, "50");
        }
        stats.take_timer_request();
        stats.client_disconnected(1, 1_000);
        stats.timer_fired(5_000);
        assert!(stats.take_commands().is_empty());
        assert_eq!(stats.take_timer_request(), None);
        stats.client_connected(2, 60_000);
        assert_eq!(stats.take_commands().len(), 4);
        assert_eq!(stats.take_timer_request(), Some(REFRESH_SECONDS));
    }

    #[test]
    fn attaching_again_before_the_timer_fires_keeps_the_one_timer() {
        let mut stats = polling_at(0);
        for command in stats.take_commands() {
            reply(&mut stats, &command, "50");
        }
        stats.take_timer_request();
        stats.client_disconnected(1, 1_000);
        stats.client_connected(2, 2_000);
        assert_eq!(stats.take_commands().len(), 4);
        assert_eq!(stats.take_timer_request(), None);
    }

    #[test]
    fn no_width_is_overrun_and_items_go_whole_from_the_right() {
        let stats = Stats {
            cpu: Some(91),
            memory: Some(78),
            disk: Some("102G".to_owned()),
            battery: Battery::Present {
                percent: 100,
                on_ac: true,
            },
        };
        let whole = [" LOCK", " c: 91%", " m: 78%", " d: 102G", " b: 100% AC"];
        let boundaries: Vec<usize> = whole
            .iter()
            .scan(0, |len, segment| {
                *len += segment.len();
                Some(*len)
            })
            .collect();
        for max_len in 0..60 {
            let line = stats_line(&stats, true, max_len);
            let expected = boundaries
                .iter()
                .rev()
                .find(|boundary| **boundary <= max_len)
                .copied()
                .unwrap_or(0);
            assert_eq!(line.len, expected, "width {}", max_len);
        }
    }
}
