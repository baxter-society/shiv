use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use shiv_api::{DownloadFile, ModDto};

use super::PickerInstallMode;

#[derive(Clone)]
pub(crate) struct DownloadPickerEntry {
    pub(crate) file: DownloadFile,
    pub(crate) sha256: Option<String>,
    pub(crate) resolver: Option<String>,
    pub(crate) selected_paths: Option<Vec<String>>,
}

#[derive(Clone)]
pub(crate) struct DownloadPickerModal {
    pub(crate) mod_id: String,
    pub(crate) mod_name: String,
    pub(crate) entries: Vec<DownloadPickerEntry>,
    pub(crate) selected: BTreeSet<usize>,
    pub(crate) installed_files: BTreeSet<String>,
    pub(crate) already_installed: bool,
    pub(crate) mode: PickerInstallMode,
    pub(crate) allowed_origins: Option<Vec<String>>,
    pub(crate) scroll_y_bits: Arc<AtomicU32>,
    pub(crate) max_scroll_bits: Arc<AtomicU32>,
}

impl DownloadPickerModal {
    pub(crate) fn new(
        mod_id: String,
        mod_name: String,
        entries: Vec<DownloadPickerEntry>,
        installed_files: BTreeSet<String>,
        already_installed: bool,
        mode: PickerInstallMode,
        allowed_origins: Option<Vec<String>>,
    ) -> Self {
        let mut selected = BTreeSet::new();
        if mode == PickerInstallMode::Replace && already_installed && !installed_files.is_empty() {
            for (idx, entry) in entries.iter().enumerate() {
                if installed_files.contains(entry.file.name.trim()) {
                    selected.insert(idx);
                }
            }
        }
        Self {
            mod_id,
            mod_name,
            entries,
            selected,
            installed_files,
            already_installed,
            mode,
            allowed_origins,
            scroll_y_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            max_scroll_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
        }
    }

    pub(crate) fn toggle(&mut self, idx: usize) {
        if idx < self.entries.len() && !self.selected.remove(&idx) {
            self.selected.insert(idx);
        }
    }

    pub(crate) fn select_all(&mut self) {
        self.selected.extend(0..self.entries.len());
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selected.clear();
    }

    pub(crate) fn selected_entries(&self) -> Vec<DownloadPickerEntry> {
        self.selected
            .iter()
            .filter_map(|&idx| self.entries.get(idx).cloned())
            .collect()
    }

    pub(crate) fn selected_total_bytes(&self) -> u64 {
        self.selected
            .iter()
            .filter_map(|&idx| self.entries.get(idx)?.file.size)
            .sum()
    }

    pub(crate) fn is_entry_installed(&self, idx: usize) -> bool {
        self.entries
            .get(idx)
            .is_some_and(|e| self.installed_files.contains(e.file.name.trim()))
    }
}

#[derive(Clone)]
pub(crate) struct ComponentPickerModal {
    pub(crate) mod_dto: ModDto,
    pub(crate) release: shiv_api::NativeRelease,
    pub(crate) plan: shiv_api::ComponentPlan,
    pub(crate) selected: BTreeSet<String>,
    pub(crate) mode: PickerInstallMode,
    pub(crate) allowed_origins: Option<Vec<String>>,
    pub(crate) scroll_y_bits: Arc<AtomicU32>,
    pub(crate) max_scroll_bits: Arc<AtomicU32>,
}

impl ComponentPickerModal {
    pub(crate) fn new(
        mod_dto: ModDto,
        release: shiv_api::NativeRelease,
        plan: shiv_api::ComponentPlan,
        mode: PickerInstallMode,
        allowed_origins: Option<Vec<String>>,
    ) -> Self {
        let selected: BTreeSet<String> = plan.default_selection().into_iter().collect();
        Self {
            mod_dto,
            release,
            plan,
            selected,
            mode,
            allowed_origins,
            scroll_y_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            max_scroll_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
        }
    }

    pub(crate) fn toggle(&mut self, group_idx: usize, comp_id: &str) {
        let Some(group) = self.plan.choice_groups.get(group_idx) else {
            return;
        };
        if !group.component_ids.iter().any(|id| id == comp_id) {
            return;
        }
        if group.max_selections == 1 {
            let was_selected = self.selected.contains(comp_id);
            for member in &group.component_ids {
                self.selected.remove(member);
            }
            if !was_selected || group.min_selections == 1 {
                self.selected.insert(comp_id.to_owned());
            }
            return;
        }
        if !self.selected.remove(comp_id) {
            let count = group
                .component_ids
                .iter()
                .filter(|id| self.selected.contains(*id))
                .count();
            if count < group.max_selections {
                self.selected.insert(comp_id.to_owned());
            }
        }
    }

    pub(crate) fn selected_vec(&self) -> Vec<String> {
        self.selected.iter().cloned().collect()
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.plan
            .validate_saved_selection(&self.selected_vec())
            .is_some()
    }
}
