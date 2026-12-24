use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use zellij_utils::shared::clean_string_from_control_and_linebreak;

use super::Tab;
use crate::{panes::PaneId, ClientId};

pub type PaneDirectoryNames = Rc<RefCell<HashMap<PaneId, String>>>;

pub fn is_default_tab_name(name: &str) -> bool {
    name.strip_prefix("Tab #").map_or(false, |number| {
        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
    })
}

pub fn directory_tab_name(directory: &Path, home_directories: &[PathBuf]) -> String {
    if home_directories.iter().any(|home| home == directory) {
        return "~".to_owned();
    }
    let last_component = directory.file_name().unwrap_or(directory.as_os_str());
    clean_string_from_control_and_linebreak(&last_component.to_string_lossy())
}

#[derive(Default)]
pub(super) struct TabNaming {
    follows_cwd: bool,
    manually_named: bool,
    prev_manually_named: bool,
    edit: Option<NameEdit>,
    pane_directory_names: PaneDirectoryNames,
    tracked_directory: RefCell<TrackedDirectory>,
}

impl TabNaming {
    pub(super) fn new(manually_named: bool) -> Self {
        TabNaming {
            manually_named,
            prev_manually_named: manually_named,
            ..Default::default()
        }
    }
}

struct NameEdit {
    seed: String,
    stored_name: String,
    was_manually_named: bool,
    was_cleared: bool,
}

#[derive(Default)]
struct TrackedDirectory {
    focus_by_client: HashMap<ClientId, PaneId>,
    followed: Option<(Option<ClientId>, PaneId)>,
    name: Option<String>,
}

impl TrackedDirectory {
    fn observe_focus(&mut self, focus: &[(ClientId, PaneId)]) {
        let moved = focus.iter().rev().find(|(client_id, pane_id)| {
            self.focus_by_client
                .get(client_id)
                .map_or(false, |previous| previous != pane_id)
        });
        let followed_client = self.followed.and_then(|(client_id, _)| client_id);
        let next = moved
            .or_else(|| {
                focus
                    .iter()
                    .find(|(client_id, _)| Some(*client_id) == followed_client)
            })
            .or_else(|| focus.first());
        if let Some((client_id, pane_id)) = next {
            self.followed = Some((Some(*client_id), *pane_id));
        }
        self.focus_by_client.extend(focus.iter().copied());
    }
}

impl Tab {
    pub fn set_follows_cwd(&mut self, follows_cwd: bool) {
        self.naming.follows_cwd = follows_cwd;
    }

    pub fn set_pane_directory_names(&mut self, pane_directory_names: PaneDirectoryNames) {
        self.naming.pane_directory_names = pane_directory_names;
    }

    pub fn effective_name(&self) -> String {
        self.refresh_directory_name();
        if !self.follows_directory() {
            return self.name.clone();
        }
        match &self.naming.tracked_directory.borrow().name {
            Some(directory_name) => directory_name.clone(),
            None if self.name.is_empty() => self.numbered_name(),
            None => self.name.clone(),
        }
    }

    pub fn serialized_name(&self) -> String {
        if !self.naming.follows_cwd || self.naming.manually_named {
            return self.name.clone();
        }
        let stored_name = self
            .naming
            .edit
            .as_ref()
            .map_or(&self.name, |edit| &edit.stored_name);
        if is_default_tab_name(stored_name) {
            stored_name.clone()
        } else {
            self.numbered_name()
        }
    }

    pub fn single_pane_tab_name(&self) -> Option<String> {
        if !self.single_pane_titles() {
            return None;
        }
        let (_, pane) = self.get_selectable_tiled_content_panes().next()?;
        let effective_name = self.effective_name();
        let mut base = if self.pane_title_may_replace_name() && pane.has_explicit_title() {
            pane.current_title()
        } else {
            effective_name
        };
        if pane.is_held() && pane.exited() {
            match pane.exit_status() {
                Some(exit_code) => base.push_str(&format!(" [ EXIT CODE: {} ] ", exit_code)),
                None => base.push_str(" [ EXITED ] "),
            }
        }
        Some(base)
    }

    pub fn rename(&mut self, name: String) {
        self.naming.edit = None;
        self.naming.manually_named = !name.is_empty();
        self.name = name;
    }

    pub fn apply_layout_name(&mut self, name: String) {
        self.rename(name);
        self.treat_default_name_as_unnamed();
    }

    pub fn treat_default_name_as_unnamed(&mut self) {
        if is_default_tab_name(&self.name) {
            self.naming.manually_named = false;
            self.naming.prev_manually_named = false;
        }
    }

    pub fn begin_name_edit(&mut self) {
        if self.naming.follows_cwd && self.naming.edit.is_some() {
            return;
        }
        if self.naming.edit.is_none() {
            let stored_name = self.name.clone();
            self.name = self.effective_name();
            self.naming.edit = Some(NameEdit {
                seed: self.name.clone(),
                stored_name,
                was_manually_named: self.naming.manually_named,
                was_cleared: false,
            });
        }
        self.prev_name = self.name.clone();
        self.naming.prev_manually_named = self.naming.manually_named;
    }

    pub fn begin_name_edit_for_typing(&mut self) {
        if self.naming.follows_cwd && self.naming.edit.is_none() {
            self.begin_name_edit();
        }
    }

    pub fn edit_name(&mut self, input: &str) {
        match input {
            "\0" => {
                self.name.clear();
                if let Some(edit) = self.naming.edit.as_mut() {
                    edit.was_cleared = true;
                }
            },
            "\u{007F}" | "\u{0008}" => {
                self.start_typing_from_effective_name();
                zellij_utils::graphemes::pop_cluster(&mut self.name);
            },
            typed => {
                let typed = clean_string_from_control_and_linebreak(typed);
                if typed.is_empty() {
                    return;
                }
                self.start_typing_from_effective_name();
                self.name.push_str(&typed);
            },
        }
        if self.naming.edit.is_none() {
            self.naming.manually_named = !self.name.is_empty();
        }
    }

    pub fn undo_name_edit(&mut self) -> bool {
        let changed = self.name != self.prev_name
            || self.naming.manually_named != self.naming.prev_manually_named;
        self.name = self.prev_name.clone();
        self.naming.manually_named = self.naming.prev_manually_named;
        if let Some(edit) = self.naming.edit.as_mut() {
            edit.was_cleared = false;
        }
        changed
    }

    pub fn finish_name_edit(&mut self) {
        let Some(edit) = self.naming.edit.take() else {
            return;
        };
        if edit.seed != edit.stored_name && self.prev_name == edit.seed {
            self.prev_name = edit.stored_name.clone();
        }
        if !edit.was_cleared && self.name == edit.seed {
            self.name = edit.stored_name;
            self.naming.manually_named = edit.was_manually_named;
        } else {
            self.naming.manually_named = !self.name.is_empty();
        }
    }

    pub fn forget_client_focus(&mut self, client_id: ClientId) {
        let tracked_directory = self.naming.tracked_directory.get_mut();
        tracked_directory.focus_by_client.remove(&client_id);
        if let Some((followed_client, _)) = tracked_directory.followed.as_mut() {
            if *followed_client == Some(client_id) {
                *followed_client = None;
            }
        }
    }

    fn numbered_name(&self) -> String {
        format!("Tab #{}", self.id + 1)
    }

    fn follows_directory(&self) -> bool {
        self.naming.follows_cwd && !self.naming.manually_named && self.naming.edit.is_none()
    }

    fn start_typing_from_effective_name(&mut self) {
        if !self.name.is_empty() && self.follows_directory() {
            self.name = self.effective_name();
        }
    }

    fn tab_name_is_default(&self) -> bool {
        !self.name.is_empty() && self.name == self.default_name
    }

    fn pane_title_may_replace_name(&self) -> bool {
        if !self.naming.follows_cwd {
            return self.tab_name_is_default();
        }
        if self.naming.manually_named {
            return false;
        }
        if self.naming.edit.is_some() {
            return self.tab_name_is_default();
        }
        self.naming.tracked_directory.borrow().name.is_none()
            && (self.name.is_empty() || is_default_tab_name(&self.name))
    }

    fn refresh_directory_name(&self) {
        let mut focus: Vec<(ClientId, PaneId)> = self
            .connected_clients
            .borrow()
            .iter()
            .filter_map(|client_id| {
                self.get_active_pane_id(*client_id)
                    .map(|pane_id| (*client_id, pane_id))
            })
            .collect();
        focus.sort_by_key(|(client_id, _)| *client_id);

        let mut tracked_directory = self.naming.tracked_directory.borrow_mut();
        tracked_directory.observe_focus(&focus);
        let followed_pane = tracked_directory
            .followed
            .map(|(_, pane_id)| pane_id)
            .filter(|pane_id| self.has_non_suppressed_pane_with_pid(pane_id));
        let followed_pane = followed_pane.or_else(|| {
            let pane_id = self.pane_to_focus_for_next_client()?;
            tracked_directory.followed = Some((None, pane_id));
            Some(pane_id)
        });
        if let Some(directory_name) = followed_pane.and_then(|pane_id| {
            self.naming
                .pane_directory_names
                .borrow()
                .get(&pane_id)
                .cloned()
        }) {
            tracked_directory.name = Some(directory_name);
        }
    }

    fn pane_to_focus_for_next_client(&self) -> Option<PaneId> {
        self.focus_pane_id
            .filter(|pane_id| self.tiled_panes.panes_contain(pane_id))
            .or_else(|| self.tiled_panes.first_selectable_pane_id())
    }
}
