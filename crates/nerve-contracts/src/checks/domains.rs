//! Checks of the smaller domains.

use nerve_compat::json::WholeNumber as _;
use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::{filled, text};
use crate::shape::Refine;

pub(crate) fn clone_remote(value: &mut Value, refine: &mut Refine) {
    let valid = value.as_str().is_some_and(|remote| {
        !nerve_compat::text::trim(remote).is_empty() && !remote.contains(['\0', '\r', '\n'])
    });
    if !valid {
        refine.refine("Invalid clone remote");
    }
}

/// `[...new Set(labels)]`.
pub(crate) fn unique_strings(value: &mut Value, _: &mut Refine) {
    if let Some(items) = value.as_array_mut() {
        let mut seen = HashSet::new();
        items.retain(|item| seen.insert(item.to_string()));
    }
}

pub(crate) fn pr_filters(filters: &mut Value, refine: &mut Refine) {
    if text(filters, "author") == "username" && !filled(filters, "username") {
        refine.at_path(
            &[json!("username")],
            "A GitHub username is required for username author filters.",
        );
    }
}

pub(crate) fn launch_command(value: &mut Value, refine: &mut Refine) {
    if value
        .as_str()
        .is_some_and(|command| nerve_compat::text::trim(command).is_empty())
    {
        refine.refine("Command must be nonblank");
    }
}

pub(crate) fn folder_label(value: &mut Value, refine: &mut Refine) {
    if value
        .as_str()
        .is_some_and(|label| nerve_compat::text::trim(label) != label)
    {
        refine.refine("Folder label must be trimmed");
    }
}

/// `launchDefinitionFileSchema`: ids, parents, sibling order and names.
pub(crate) fn launch_definition_file(catalog: &mut Value, refine: &mut Refine) {
    let list = |key: &str| catalog[key].as_array().into_iter().flatten();
    let folders: HashMap<&str, &Value> = list("folders")
        .map(|folder| (text(folder, "id"), folder))
        .collect();
    let mut ids = HashSet::new();
    // Grouped by parent, in the order first seen.
    let mut groups: Vec<(Option<&str>, Vec<&Value>)> = Vec::new();
    for entry in list("folders").chain(list("definitions")) {
        let id = text(entry, "id");
        if !ids.insert(id) {
            refine.add(&format!("Duplicate ID: {id}"));
        }
        let parent = entry["parentFolderId"].as_str();
        if let Some(parent) = parent
            && !folders.contains_key(parent)
        {
            refine.add(&format!("Missing parent: {parent}"));
        }
        match groups.iter_mut().find(|(key, _)| *key == parent) {
            Some((_, siblings)) => siblings.push(entry),
            None => groups.push((parent, vec![entry])),
        }
    }
    for (_, siblings) in &groups {
        let mut orders: Vec<i64> = siblings
            .iter()
            .filter_map(|entry| entry["order"].whole_i64())
            .collect();
        orders.sort_unstable();
        if orders
            .iter()
            .enumerate()
            .any(|(index, order)| *order != index as i64)
        {
            refine.add("Sibling orders must be contiguous and unique");
        }
        let mut names = HashSet::new();
        for folder in siblings
            .iter()
            .filter(|entry| text(entry, "id").starts_with("launchfolder_"))
        {
            let label = nerve_compat::text::trim(text(folder, "label"));
            if !names.insert(nerve_compat::text::to_lower_case(label)) {
                refine.add("Duplicate sibling folder name");
            }
        }
    }
    for folder in list("folders") {
        let mut seen = HashSet::from([text(folder, "id")]);
        let mut parent = folder["parentFolderId"].as_str();
        while let Some(id) = parent
            && let Some(next) = folders.get(id)
        {
            if !seen.insert(id) {
                refine.add("Folder cycle");
                break;
            }
            parent = next["parentFolderId"].as_str();
        }
    }
}

pub(crate) fn launch_log_query(query: &mut Value, refine: &mut Refine) {
    let mode = query["mode"].as_str().unwrap_or("recent").to_owned();
    let before = query.get("beforeSeq").is_some();
    if mode == "since_cursor" && before {
        refine.at_path(&[json!("beforeSeq")], "since_cursor cannot use beforeSeq.");
    }
    if mode != "since_cursor" && query.get("sinceSeq").is_some() {
        refine.at_path(
            &[json!("sinceSeq")],
            &format!("{mode} cannot use sinceSeq."),
        );
    }
    if mode == "first_failure" && before {
        refine.at_path(
            &[json!("beforeSeq")],
            "first_failure cannot use a directional cursor.",
        );
    }
}

pub(crate) fn application_log_query(query: &mut Value, refine: &mut Refine) {
    if query.get("sinceSeq").is_some() && query.get("beforeSeq").is_some() {
        refine.at_path(
            &[json!("beforeSeq")],
            "sinceSeq and beforeSeq cannot be combined",
        );
    }
}

pub(crate) fn maintenance_operation(operation: &mut Value, refine: &mut Refine) {
    let kind = &operation["kind"];
    let request = &operation["request"];
    let result = &operation["result"];
    if *kind != request["kind"] || (result.is_object() && result["kind"] != *kind) {
        refine.add("Maintenance kind must match its request and result.");
    }
    let expected = (request["kind"] != "storage_cleanup")
        .then(|| request.get("projectId"))
        .flatten();
    if *kind != "storage_cleanup"
        && (!operation["project"].is_object() || operation["project"].get("id") != expected)
    {
        refine.add("Project maintenance requires its project snapshot.");
    }
}

pub(crate) fn suggestion_scope(value: &mut Value, refine: &mut Refine) {
    if (text(value, "scope") == "project") != filled(value, "projectId") {
        refine.refine("A project scope needs a projectId, and only it takes one.");
    }
}

pub(crate) fn create_suggestion(value: &mut Value, refine: &mut Refine) {
    let scope = text(value, "scope");
    if scope == "project" && !filled(value, "projectId") {
        refine.at_path(&[json!("projectId")], "Project scope requires a projectId");
    }
    if scope == "user" && filled(value, "projectId") {
        refine.at_path(
            &[json!("projectId")],
            "User scope must not include a projectId",
        );
    }
}

pub(crate) fn scratch_note_update(value: &mut Value, refine: &mut Refine) {
    if value.get("title").is_none() && value.get("content").is_none() {
        refine.refine("A title or content update is required.");
    }
}

pub(crate) fn migration_progress(value: &mut Value, refine: &mut Refine) {
    if let (Some(completed), Some(total)) = (value["completed"].as_f64(), value["total"].as_f64())
        && completed > total
    {
        refine.at_path(&[json!("completed")], "completed must not exceed total");
    }
}

pub(crate) fn cleanup_request(value: &mut Value, refine: &mut Refine) {
    let selected = value
        .as_object()
        .is_some_and(|map| map.values().any(|entry| *entry != Value::Bool(false)));
    if !selected {
        refine.refine("Select at least one cleanup target.");
    }
}

pub(crate) fn provider_key(value: &mut Value, refine: &mut Refine) {
    if filled(value, "apiKey") == value["encryptedApiKey"].is_object() {
        refine.refine("Provide exactly one of apiKey or encryptedApiKey.");
    }
}

pub(crate) fn redirect_segments(value: &mut Value, refine: &mut Refine) {
    if value
        .as_str()
        .is_some_and(|path| path.split('/').any(|part| part == "." || part == ".."))
    {
        refine.refine(
            "Must be a URL path such as `/oauth/callback`: segments of letters, digits and `._~-` between single slashes, no `.` or `..` segments, no query or fragment, at most 200 characters.",
        );
    }
}

pub(crate) fn http_origin(value: &mut Value, refine: &mut Refine) {
    let exact = value.as_str().is_some_and(|origin| {
        url::Url::parse(origin).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https") && url.origin().ascii_serialization() == origin
        })
    });
    if !exact {
        refine.refine("Expected an exact HTTP(S) origin");
    }
}

pub(crate) fn skill_overrides(value: &mut Value, refine: &mut Refine) {
    if value.as_object().is_some_and(|map| map.len() > 512) {
        refine.refine("At most 512 skill overrides are allowed.");
    }
}

pub(crate) fn pack_variant(variant: &mut Value, refine: &mut Refine) {
    let library = text(variant, "library");
    if !library.is_empty()
        && !variant["files"]
            .as_array()
            .is_some_and(|files| files.iter().any(|file| text(file, "path") == library))
    {
        refine.refine("library must be one of the variant's files");
    }
}

pub(crate) fn absolute_path(value: &mut Value, refine: &mut Refine) {
    let absolute = value.as_str().is_some_and(|path| {
        let bytes = path.as_bytes();
        path.starts_with('/')
            || path.starts_with(r"\\")
            || (bytes.len() > 2
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && matches!(bytes[2], b'\\' | b'/'))
    });
    if !absolute {
        refine.refine("Expected an absolute configuration path");
    }
}

/// `disabledToolListSchema`: legacy sub-agent tools disable the whole group and
/// removed tools are dropped.
pub(crate) fn disabled_tools(value: &mut Value, _: &mut Refine) {
    const GROUP: [&str; 3] = ["subagent_prompt", "subagent_status", "subagent_stop"];
    const LEGACY: [&str; 2] = ["subagent_new", "subagent_list"];
    const REMOVED: [&str; 2] = ["explore", "explain_image"];
    let Some(list) = value.as_array_mut() else {
        return;
    };
    let is = |names: &[&str], item: &Value| item.as_str().is_some_and(|n| names.contains(&n));
    list.retain(|item| !is(&REMOVED, item));
    let group = list
        .iter()
        .any(|item| is(&GROUP, item) || is(&LEGACY, item));
    list.retain(|item| !is(&LEGACY, item));
    if group {
        list.extend(GROUP.map(Value::from));
    }
    let mut seen = HashSet::new();
    list.retain(|item| seen.insert(item.to_string()));
}

/// A version 1 project scope loses its installation-local `projectId`.
pub(crate) fn drop_project_id(scope: &mut Value, _: &mut Refine) {
    if let Some(scope) = scope.as_object_mut() {
        scope.shift_remove("projectId");
    }
}

/// `z.undefined()`: the operation takes no params value, not even an empty one.
pub(crate) fn undefined(_: &mut Value, refine: &mut Refine) {
    refine.custom_type("Invalid input: expected undefined");
}
