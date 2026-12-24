use std::collections::HashSet;

use serde::Deserialize;

use crate::error::ApiError;
use crate::http::deserialize_null_default;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentFile {
    pub artifact_id: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallComponent {
    pub id: String,
    pub label: String,
    pub files: Vec<ComponentFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceGroup {
    pub id: String,
    pub label: String,
    pub min_selections: usize,
    pub max_selections: usize,
    pub component_ids: Vec<String>,
    pub default_component_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentPlan {
    pub components: Vec<InstallComponent>,
    pub required_components: Vec<String>,
    pub choice_groups: Vec<ChoiceGroup>,
}

impl ComponentPlan {
    /// Default component IDs for first-time installation (`requiredComponents`
    /// plus each choice group's `defaultComponentIds`).
    #[must_use]
    pub fn default_selection(&self) -> Vec<String> {
        let mut out = self.required_components.clone();
        for group in &self.choice_groups {
            for id in &group.default_component_ids {
                if !out.contains(id) {
                    out.push(id.clone());
                }
            }
        }
        out
    }

    /// Re-validate saved component IDs against this plan. Returns `None` if any
    /// previously chosen component was removed or any choice group's bounds are
    /// no longer satisfied.
    #[must_use]
    pub fn validate_saved_selection(&self, saved: &[String]) -> Option<Vec<String>> {
        let valid_ids: HashSet<&str> = self.components.iter().map(|c| c.id.as_str()).collect();
        if saved.iter().any(|id| !valid_ids.contains(id.as_str())) {
            return None;
        }
        let saved_set: HashSet<&str> = saved.iter().map(String::as_str).collect();
        let mut out = self.required_components.clone();
        for group in &self.choice_groups {
            let mut count = 0_usize;
            for cid in &group.component_ids {
                if saved_set.contains(cid.as_str()) {
                    count += 1;
                    if !out.contains(cid) {
                        out.push(cid.clone());
                    }
                }
            }
            if count < group.min_selections || count > group.max_selections {
                return None;
            }
        }
        Some(out)
    }

    /// All `(artifact_id, path)` files required by `required_components` plus
    /// `chosen_ids`.
    #[must_use]
    pub fn selected_files(&self, chosen_ids: &[String]) -> Vec<&ComponentFile> {
        let chosen: HashSet<&str> = self
            .required_components
            .iter()
            .map(String::as_str)
            .chain(chosen_ids.iter().map(String::as_str))
            .collect();
        let mut files = Vec::new();
        for comp in &self.components {
            if chosen.contains(comp.id.as_str()) {
                files.extend(comp.files.iter());
            }
        }
        files
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallationWire {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    components: Vec<ComponentWire>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    required_components: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    choice_groups: Vec<ChoiceGroupWire>,
}

#[derive(Deserialize)]
struct ComponentWire {
    id: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    files: Vec<ComponentFileWire>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ComponentFileWire {
    artifact_id: Option<String>,
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChoiceGroupWire {
    id: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    min_selections: Option<usize>,
    #[serde(default)]
    max_selections: Option<usize>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    component_ids: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    default_component_ids: Vec<String>,
}

fn is_valid_component_vpk_path(path: &str) -> bool {
    if path.is_empty()
        || path.len() > 4096
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path.chars().any(char::is_control)
        || !path.to_ascii_lowercase().ends_with(".vpk")
    {
        return false;
    }
    path.split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn parse_components(
    raw: Vec<ComponentWire>,
    release_id: &str,
    artifact_ids: &HashSet<&str>,
) -> Result<Vec<InstallComponent>, ApiError> {
    if raw.is_empty() || raw.len() > 500 {
        return Err(ApiError::Parse(format!(
            "the release {release_id} must declare between 1 and 500 components"
        )));
    }
    let mut seen_comp_ids = HashSet::with_capacity(raw.len());
    let mut components = Vec::with_capacity(raw.len());
    for comp in raw {
        let cid = comp
            .id
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| ApiError::Parse(format!("a component in {release_id} has no id")))?;
        if !seen_comp_ids.insert(cid.clone()) {
            return Err(ApiError::Parse(format!(
                "the release {release_id} declares component {cid:?} twice"
            )));
        }
        let label = comp
            .label
            .filter(|s| !s.trim().is_empty() && s.len() <= 1024)
            .ok_or_else(|| {
                ApiError::Parse(format!(
                    "component {cid:?} in {release_id} has an invalid label"
                ))
            })?;
        if comp.files.is_empty() || comp.files.len() > 500 {
            return Err(ApiError::Parse(format!(
                "component {cid:?} in {release_id} must declare 1 to 500 files"
            )));
        }
        let mut files = Vec::with_capacity(comp.files.len());
        for f in comp.files {
            let artifact_id = f
                .artifact_id
                .filter(|id| artifact_ids.contains(id.as_str()))
                .ok_or_else(|| {
                    ApiError::Parse(format!(
                        "component {cid:?} in {release_id} references an unknown artifactId"
                    ))
                })?;
            let path = f
                .path
                .filter(|p| is_valid_component_vpk_path(p))
                .ok_or_else(|| {
                    ApiError::Parse(format!(
                        "component {cid:?} in {release_id} has an invalid VPK path"
                    ))
                })?;
            files.push(ComponentFile { artifact_id, path });
        }
        components.push(InstallComponent {
            id: cid,
            label,
            files,
        });
    }
    Ok(components)
}

fn parse_choice_groups(
    raw: Vec<ChoiceGroupWire>,
    release_id: &str,
    seen_comp_ids: &HashSet<&str>,
    assigned: &mut HashSet<String>,
) -> Result<Vec<ChoiceGroup>, ApiError> {
    if raw.len() > 100 {
        return Err(ApiError::Parse(format!(
            "the release {release_id} has more than 100 choice groups"
        )));
    }
    let mut seen_group_ids = HashSet::with_capacity(raw.len());
    let mut choice_groups = Vec::with_capacity(raw.len());
    for group in raw {
        let gid = group
            .id
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| ApiError::Parse(format!("a choice group in {release_id} has no id")))?;
        if !seen_group_ids.insert(gid.clone()) {
            return Err(ApiError::Parse(format!(
                "the release {release_id} declares choice group {gid:?} twice"
            )));
        }
        let label = group
            .label
            .filter(|s| !s.trim().is_empty() && s.len() <= 1024)
            .ok_or_else(|| {
                ApiError::Parse(format!(
                    "choice group {gid:?} in {release_id} has an invalid label"
                ))
            })?;
        let min_selections = group.min_selections.unwrap_or(0);
        let max_selections = group.max_selections.unwrap_or(group.component_ids.len());
        if min_selections > max_selections || max_selections > group.component_ids.len() {
            return Err(ApiError::Parse(format!(
                "choice group {gid:?} in {release_id} has invalid selection bounds"
            )));
        }
        let mut group_members = HashSet::with_capacity(group.component_ids.len());
        for cid in &group.component_ids {
            if !seen_comp_ids.contains(cid.as_str()) {
                return Err(ApiError::Parse(format!(
                    "choice group {gid:?} in {release_id} references unknown component {cid:?}"
                )));
            }
            if !assigned.insert(cid.clone()) {
                return Err(ApiError::Parse(format!(
                    "component {cid:?} in {release_id} is assigned more than once"
                )));
            }
            group_members.insert(cid.as_str());
        }
        let mut seen_defaults = HashSet::with_capacity(group.default_component_ids.len());
        for def in &group.default_component_ids {
            if !group_members.contains(def.as_str()) || !seen_defaults.insert(def.as_str()) {
                return Err(ApiError::Parse(format!(
                    "choice group {gid:?} in {release_id} has invalid default {def:?}"
                )));
            }
        }
        if group.default_component_ids.len() < min_selections
            || group.default_component_ids.len() > max_selections
        {
            return Err(ApiError::Parse(format!(
                "choice group {gid:?} in {release_id} defaults outside selection bounds"
            )));
        }
        choice_groups.push(ChoiceGroup {
            id: gid,
            label,
            min_selections,
            max_selections,
            component_ids: group.component_ids,
            default_component_ids: group.default_component_ids,
        });
    }
    Ok(choice_groups)
}

impl InstallationWire {
    pub(crate) fn into_plan(
        self,
        release_id: &str,
        artifact_ids: &HashSet<&str>,
    ) -> Result<Option<ComponentPlan>, ApiError> {
        let mode = self.mode.as_deref().unwrap_or("manual");
        if mode == "manual" {
            return Ok(None);
        }
        if mode != "components" {
            return Err(ApiError::Parse(format!(
                "the release {release_id} uses installation mode {mode:?}, which Shiv cannot install yet"
            )));
        }
        let components = parse_components(self.components, release_id, artifact_ids)?;
        let seen_comp_ids: HashSet<&str> = components.iter().map(|c| c.id.as_str()).collect();
        let mut assigned = HashSet::with_capacity(components.len());
        for req in &self.required_components {
            if !seen_comp_ids.contains(req.as_str()) {
                return Err(ApiError::Parse(format!(
                    "required component {req:?} in {release_id} does not exist"
                )));
            }
            if !assigned.insert(req.clone()) {
                return Err(ApiError::Parse(format!(
                    "required component {req:?} in {release_id} is listed twice"
                )));
            }
        }
        let choice_groups = parse_choice_groups(
            self.choice_groups,
            release_id,
            &seen_comp_ids,
            &mut assigned,
        )?;
        if assigned.len() != components.len() {
            return Err(ApiError::Parse(format!(
                "every component in {release_id} must be required or in one choice group"
            )));
        }
        Ok(Some(ComponentPlan {
            components,
            required_components: self.required_components,
            choice_groups,
        }))
    }
}
