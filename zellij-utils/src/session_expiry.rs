use crate::cli::{CliArgs, Command, Sessions, TerminalArgs};
use crate::consts::{
    app_dir_in, is_app_socket_name, is_ipc_socket, ZELLIJ_CACHE_DIR, ZELLIJ_SESSION_INFO_CACHE_DIR,
    ZELLIJ_SOCK_DIR,
};
use crate::input::options::Options;
use crate::session_index::{dead_session_ids_in, default_index_path, SessionIndex};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const UNUSED_EXPIRY: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub fn delete_expired_sessions(kept_session: Option<&str>) {
    let now = SystemTime::now();
    delete_expired_session_info_in(
        &ZELLIJ_SOCK_DIR,
        &ZELLIJ_SESSION_INFO_CACHE_DIR,
        &default_index_path(),
        kept_session,
        now,
    );
    delete_expired_plugin_data_in(&ZELLIJ_SOCK_DIR, &ZELLIJ_CACHE_DIR, now);
}

pub fn session_kept_for_client(opts: &CliArgs, config_options: &Options) -> Option<String> {
    if let Some(Command::Sessions(Sessions::Attach { args, .. })) = &opts.command {
        args.session_name.clone()
    } else if opts.session.is_some() {
        None
    } else {
        configured_session_to_attach(config_options)
    }
}

pub fn session_kept_for_terminal(args: &TerminalArgs, config_options: &Options) -> Option<String> {
    args.attach
        .session_name
        .clone()
        .or_else(|| configured_session_to_attach(config_options))
}

fn configured_session_to_attach(config_options: &Options) -> Option<String> {
    config_options
        .session_name
        .clone()
        .filter(|_| config_options.attach_to_session == Some(true))
}

fn delete_expired_session_info_in(
    sock_dir: &Path,
    session_info_dir: &Path,
    index_path: &Path,
    kept_session: Option<&str>,
    now: SystemTime,
) {
    let live_sessions_unknown =
        matches!(fs::read_dir(sock_dir), Err(e) if e.kind() != io::ErrorKind::NotFound);
    if live_sessions_unknown || fs::read_dir(session_info_dir).is_err() {
        return;
    }
    let mut expired: Vec<String> = dead_session_ids_in(sock_dir, session_info_dir)
        .into_iter()
        .filter(|id| is_unused_tree(&session_info_dir.join(id), now))
        .collect();
    if expired.is_empty() {
        return;
    }
    let Ok(index) = SessionIndex::open(
        index_path,
        sock_dir.to_path_buf(),
        session_info_dir.to_path_buf(),
    ) else {
        return;
    };
    if let Some(name) = kept_session {
        let Ok(id) = index.session_id(name) else {
            return;
        };
        let kept_id = id.unwrap_or_else(|| name.to_owned());
        expired.retain(|id| *id != kept_id);
    }
    expired.retain(|id| is_unused_in_index(&index, id, now));
    if expired.is_empty() || index.delete_by_ids(&expired).is_err() {
        return;
    }
    for id in &expired {
        let _ = fs::remove_dir_all(session_info_dir.join(id));
    }
}

fn delete_expired_plugin_data_in(sock_dir: &Path, cache_dir: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    let unused: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().map_or(false, |t| t.is_dir()))
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .map_or(false, is_plugin_data_name)
        })
        .map(|entry| entry.path())
        .filter(|path| is_unused_tree(path, now))
        .collect();
    if unused.is_empty() {
        return;
    }
    let Ok(oldest_session_start) = oldest_session_socket_time(sock_dir) else {
        return;
    };
    for path in unused {
        let may_be_in_use = oldest_session_start.map_or(false, |session_start| {
            fs::symlink_metadata(&path)
                .and_then(|metadata| metadata.created())
                .map_or(true, |created| created >= session_start)
        });
        if !may_be_in_use {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn is_plugin_data_name(name: &str) -> bool {
    Uuid::parse_str(name).map_or(false, |uuid| uuid.hyphenated().to_string() == name)
}

fn is_unused(last_used: SystemTime, now: SystemTime) -> bool {
    now.duration_since(last_used)
        .map_or(false, |age| age > UNUSED_EXPIRY)
}

fn is_unused_tree(root: &Path, now: SystemTime) -> bool {
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            return false;
        };
        if !metadata
            .modified()
            .map_or(false, |modified| is_unused(modified, now))
        {
            return false;
        }
        if metadata.is_dir() {
            let Ok(entries) = fs::read_dir(&path) else {
                return false;
            };
            for entry in entries {
                let Ok(entry) = entry else {
                    return false;
                };
                pending.push(entry.path());
            }
        }
    }
    true
}

fn is_unused_in_index(index: &SessionIndex, id: &str, now: SystemTime) -> bool {
    let row = index
        .session_name(id)
        .and_then(|name| name.map(|name| index.get(&name)).transpose());
    match row {
        Ok(row) => row.flatten().map_or(true, |row| {
            UNIX_EPOCH
                .checked_add(Duration::from_secs(row.last_used_at))
                .map_or(false, |last_used| is_unused(last_used, now))
        }),
        Err(_) => false,
    }
}

fn oldest_session_socket_time(sock_dir: &Path) -> io::Result<Option<SystemTime>> {
    let mut oldest: Option<SystemTime> = None;
    for (dir, app_sessions_only) in [
        (sock_dir.to_path_buf(), false),
        (app_dir_in(sock_dir), true),
    ] {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            if app_sessions_only && !entry.file_name().to_str().map_or(false, is_app_socket_name) {
                continue;
            }
            if !is_ipc_socket(&entry.file_type()?) {
                continue;
            }
            let metadata = entry.metadata()?;
            let started = metadata.created().or_else(|_| metadata.modified())?;
            oldest = Some(oldest.map_or(started, |oldest| oldest.min(started)));
        }
    }
    Ok(oldest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::AttachArgs;
    use crate::setup::Setup;
    use std::fs::File;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    const PLUGIN_DATA: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

    fn days_from_now(days: u32) -> SystemTime {
        SystemTime::now() + DAY * days
    }

    fn secs(time: SystemTime) -> u64 {
        time.duration_since(UNIX_EPOCH).unwrap().as_secs()
    }

    fn set_modified(path: &Path, time: SystemTime) {
        File::open(path).unwrap().set_modified(time).unwrap();
    }

    struct Fixture {
        root: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let fixture = Fixture {
                root: tempfile::tempdir().unwrap(),
            };
            fs::create_dir_all(fixture.sock_dir()).unwrap();
            fs::create_dir_all(fixture.session_info_dir()).unwrap();
            fixture
        }
        fn sock_dir(&self) -> PathBuf {
            self.root.path().join("sock")
        }
        fn cache_dir(&self) -> PathBuf {
            self.root.path().join("cache")
        }
        fn session_info_dir(&self) -> PathBuf {
            self.cache_dir().join("session_info")
        }
        fn index_path(&self) -> PathBuf {
            self.root.path().join("index.sqlite")
        }
        fn index(&self) -> SessionIndex {
            SessionIndex::open(&self.index_path(), self.sock_dir(), self.session_info_dir())
                .unwrap()
        }
        fn session_folder(&self, id: &str) -> PathBuf {
            self.session_info_dir().join(id)
        }
        fn add_session(&self, id: &str) {
            fs::create_dir_all(self.session_folder(id)).unwrap();
            fs::write(self.session_folder(id).join("session-layout.kdl"), b"").unwrap();
        }
        fn add_plugin_data(&self, name: &str) -> PathBuf {
            let folder = self.cache_dir().join(name);
            fs::create_dir_all(folder.join("zellij:plugin").join("0-1")).unwrap();
            fs::write(folder.join("zellij:plugin").join("0-1").join("state"), b"").unwrap();
            folder
        }
        fn clean_sessions(&self, kept_session: Option<&str>, now: SystemTime) {
            delete_expired_session_info_in(
                &self.sock_dir(),
                &self.session_info_dir(),
                &self.index_path(),
                kept_session,
                now,
            );
        }
        fn clean_plugin_data(&self, now: SystemTime) {
            delete_expired_plugin_data_in(&self.sock_dir(), &self.cache_dir(), now);
        }
    }

    #[test]
    fn an_expired_dead_session_loses_its_folder_and_index_row() {
        let fixture = Fixture::new();
        let index = fixture.index();
        fixture.add_session("old");
        index.ensure_row("old", 1).unwrap();
        fixture.clean_sessions(None, days_from_now(8));
        assert!(!fixture.session_folder("old").exists());
        assert!(index.get("old").unwrap().is_none());
    }

    #[test]
    fn a_session_unused_for_exactly_seven_days_is_kept() {
        let fixture = Fixture::new();
        fixture.add_session("old");
        let folder = fixture.session_folder("old");
        let ended = SystemTime::now();
        set_modified(&folder.join("session-layout.kdl"), ended);
        set_modified(&folder, ended);
        fixture.clean_sessions(None, ended + UNUSED_EXPIRY);
        assert!(folder.exists());
        fixture.clean_sessions(None, ended + UNUSED_EXPIRY + Duration::from_secs(1));
        assert!(!folder.exists());
    }

    #[test]
    fn a_time_in_the_future_keeps_a_session() {
        let fixture = Fixture::new();
        fixture.add_session("old");
        fixture.clean_sessions(None, UNIX_EPOCH + DAY);
        assert!(fixture.session_folder("old").exists());
    }

    #[test]
    fn a_recent_index_use_keeps_a_session_with_old_files() {
        let fixture = Fixture::new();
        let index = fixture.index();
        fixture.add_session("old");
        index.ensure_row("old", 1).unwrap();
        index.touch("old", secs(days_from_now(7))).unwrap();
        fixture.clean_sessions(None, days_from_now(8));
        assert!(fixture.session_folder("old").exists());
        assert!(index.get("old").unwrap().is_some());
    }

    #[test]
    fn a_session_that_just_ended_is_kept_whatever_its_files_and_index_say() {
        let fixture = Fixture::new();
        let index = fixture.index();
        fixture.add_session("ended");
        index.ensure_row("ended", 1).unwrap();
        set_modified(
            &fixture.session_folder("ended").join("session-layout.kdl"),
            SystemTime::now() - DAY * 30,
        );
        fixture.clean_sessions(None, days_from_now(1));
        assert!(fixture.session_folder("ended").exists());
        assert!(index.get("ended").unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_session_with_a_socket_is_kept() {
        let fixture = Fixture::new();
        let index = fixture.index();
        fixture.add_session("live");
        index.ensure_row("live", 1).unwrap();
        let _socket =
            std::os::unix::net::UnixListener::bind(fixture.sock_dir().join("live")).unwrap();
        fixture.clean_sessions(None, days_from_now(8));
        assert!(fixture.session_folder("live").exists());
        assert!(index.get("live").unwrap().is_some());
    }

    #[test]
    fn the_named_session_is_kept_by_its_exact_name() {
        let fixture = Fixture::new();
        let index = fixture.index();
        let kept = index.register("work", 1).unwrap();
        let prefixed = index.register("workshop", 1).unwrap();
        fixture.add_session(&kept);
        fixture.add_session(&prefixed);
        fixture.add_session("legacy");
        fixture.clean_sessions(Some("work"), days_from_now(8));
        assert!(fixture.session_folder(&kept).exists());
        assert!(index.get("work").unwrap().is_some());
        assert!(!fixture.session_folder(&prefixed).exists());
        assert!(index.get("workshop").unwrap().is_none());
        assert!(!fixture.session_folder("legacy").exists());
    }

    #[test]
    fn a_named_session_unknown_to_the_index_is_kept_by_its_id() {
        let fixture = Fixture::new();
        fixture.add_session("legacy");
        fixture.add_session("other");
        fixture.clean_sessions(Some("legacy"), days_from_now(8));
        assert!(fixture.session_folder("legacy").exists());
        assert!(!fixture.session_folder("other").exists());
    }

    #[test]
    fn no_session_is_deleted_when_the_index_cannot_be_opened() {
        let fixture = Fixture::new();
        fixture.add_session("old");
        fs::write(fixture.index_path(), b"not a database".repeat(100)).unwrap();
        fixture.clean_sessions(None, days_from_now(8));
        assert!(fixture.session_folder("old").exists());
    }

    #[test]
    fn the_index_is_not_opened_when_no_files_are_old_enough() {
        let fixture = Fixture::new();
        fixture.add_session("new");
        fixture.clean_sessions(None, days_from_now(1));
        assert!(!fixture.index_path().exists());
    }

    #[test]
    fn expired_plugin_data_is_deleted_when_no_session_is_running() {
        let fixture = Fixture::new();
        let folder = fixture.add_plugin_data(PLUGIN_DATA);
        fixture.clean_plugin_data(days_from_now(6));
        assert!(folder.exists());
        fs::remove_dir(fixture.sock_dir()).unwrap();
        fixture.clean_plugin_data(days_from_now(8));
        assert!(!folder.exists());
    }

    #[test]
    fn plugin_data_with_a_recently_changed_file_is_kept() {
        let fixture = Fixture::new();
        let folder = fixture.add_plugin_data(PLUGIN_DATA);
        set_modified(
            &folder.join("zellij:plugin").join("0-1").join("state"),
            days_from_now(7),
        );
        fixture.clean_plugin_data(days_from_now(8));
        assert!(folder.exists());
    }

    #[test]
    fn only_folders_named_like_plugin_data_are_deleted() {
        let fixture = Fixture::new();
        let others: Vec<PathBuf> = [
            "0.47.0",
            "zellij:bars",
            "contract_version_1",
            "0f8fad5bd9cb469fa16570867728950e",
            "0F8FAD5B-D9CB-469F-A165-70867728950E",
        ]
        .iter()
        .map(|name| fixture.add_plugin_data(name))
        .collect();
        let file = fixture
            .cache_dir()
            .join("7c9e6679-7425-40de-944b-e07fc1f90ae7");
        fs::write(&file, b"").unwrap();
        fixture.clean_plugin_data(days_from_now(8));
        for folder in others {
            assert!(folder.exists(), "{:?}", folder);
        }
        assert!(file.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_named_like_plugin_data_is_not_followed() {
        let fixture = Fixture::new();
        let target = fixture.add_plugin_data("target");
        let link = fixture.cache_dir().join(PLUGIN_DATA);
        std::os::unix::fs::symlink(&target, &link).unwrap();
        fixture.clean_plugin_data(days_from_now(8));
        assert!(fs::symlink_metadata(&link).is_ok());
        assert!(target.join("zellij:plugin").exists());
    }

    #[cfg(unix)]
    #[test]
    fn plugin_data_is_kept_only_if_a_running_session_could_be_using_it() {
        for socket in ["live", ".hidden", ".desk/.zj-panel"] {
            let fixture = Fixture::new();
            let older = fixture.add_plugin_data(PLUGIN_DATA);
            std::thread::sleep(Duration::from_millis(50));
            fs::create_dir_all(app_dir_in(&fixture.sock_dir())).unwrap();
            let _socket =
                std::os::unix::net::UnixListener::bind(fixture.sock_dir().join(socket)).unwrap();
            std::thread::sleep(Duration::from_millis(50));
            let newer = fixture.add_plugin_data("7c9e6679-7425-40de-944b-e07fc1f90ae7");
            fixture.clean_plugin_data(days_from_now(8));
            assert!(!older.exists(), "{}", socket);
            assert!(newer.exists(), "{}", socket);
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_desktop_app_control_sockets_are_not_sessions() {
        let fixture = Fixture::new();
        fs::create_dir_all(app_dir_in(&fixture.sock_dir())).unwrap();
        let _socket =
            std::os::unix::net::UnixListener::bind(app_dir_in(&fixture.sock_dir()).join("control"))
                .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let folder = fixture.add_plugin_data(PLUGIN_DATA);
        fixture.clean_plugin_data(days_from_now(8));
        assert!(!folder.exists());
    }

    fn attaching_config(attach_to_session: Option<bool>) -> Options {
        Options {
            session_name: Some("configured".to_owned()),
            attach_to_session,
            ..Options::default()
        }
    }

    fn attach_args(session_name: Option<&str>) -> AttachArgs {
        AttachArgs {
            session_name: session_name.map(str::to_owned),
            ..AttachArgs::default()
        }
    }

    #[test]
    fn a_client_keeps_the_session_it_is_about_to_attach_to() {
        let attach = |session_name| CliArgs {
            command: Some(Command::Sessions(Sessions::Attach {
                args: attach_args(session_name),
                create_background: false,
            })),
            ..CliArgs::default()
        };
        let config = attaching_config(Some(true));
        assert_eq!(
            session_kept_for_client(&attach(Some("named")), &config),
            Some("named".to_owned())
        );
        assert_eq!(session_kept_for_client(&attach(None), &config), None);
        let new_session = CliArgs {
            session: Some("configured".to_owned()),
            ..CliArgs::default()
        };
        assert_eq!(session_kept_for_client(&new_session, &config), None);
        assert_eq!(
            session_kept_for_client(&CliArgs::default(), &config),
            Some("configured".to_owned())
        );
        for attach_to_session in [None, Some(false)] {
            assert_eq!(
                session_kept_for_client(&CliArgs::default(), &attaching_config(attach_to_session)),
                None
            );
        }
    }

    #[test]
    fn a_terminal_keeps_the_named_session_or_else_the_one_it_is_configured_to_attach_to() {
        let named = TerminalArgs {
            attach: attach_args(Some("named")),
            ..TerminalArgs::default()
        };
        assert_eq!(
            session_kept_for_terminal(&named, &attaching_config(Some(true))),
            Some("named".to_owned())
        );
        assert_eq!(
            session_kept_for_terminal(&TerminalArgs::default(), &attaching_config(Some(true))),
            Some("configured".to_owned())
        );
        assert_eq!(
            session_kept_for_terminal(&TerminalArgs::default(), &attaching_config(None)),
            None
        );
    }

    #[test]
    fn options_are_read_without_downloading_a_remote_layout() {
        let config_dir = tempfile::tempdir().unwrap();
        fs::write(
            config_dir.path().join("config.kdl"),
            "session_name \"configured\"\nattach_to_session true\n",
        )
        .unwrap();
        let mut opts = CliArgs {
            config_dir: Some(config_dir.path().to_path_buf()),
            ..CliArgs::default()
        };
        let options = Setup::options_without_downloading(&opts).unwrap();
        assert_eq!(
            configured_session_to_attach(&options),
            Some("configured".to_owned())
        );
        opts.layout = Some(PathBuf::from("https://example.invalid/layout.kdl"));
        assert!(Setup::options_without_downloading(&opts).is_none());
    }
}
