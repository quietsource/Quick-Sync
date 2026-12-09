use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagDef {
    pub id: String,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagStore {
    pub tags: Vec<TagDef>,
    /// Map of normalized file/folder path -> list of tag IDs
    pub assignments: HashMap<String, Vec<String>>,
}

impl Default for TagStore {
    fn default() -> Self {
        Self {
            tags: vec![
                TagDef { id: "work".into(), name: "Work".into(), color: "#0078D4".into() },
                TagDef { id: "important".into(), name: "Important".into(), color: "#E81123".into() },
                TagDef { id: "personal".into(), name: "Personal".into(), color: "#107C10".into() },
                TagDef { id: "archive".into(), name: "Archive".into(), color: "#8764B8".into() },
                TagDef { id: "media".into(), name: "Media".into(), color: "#FF8C00".into() },
            ],
            assignments: HashMap::new(),
        }
    }
}

fn store_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("quicksync-files").join("tags.json")
}

fn load_store() -> TagStore {
    let p = store_path();
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_store(store: &TagStore) -> Result<(), String> {
    let p = store_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    fs::write(&p, json).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_tag_store() -> TagStore {
    load_store()
}

#[tauri::command]
pub fn create_tag(name: String, color: String) -> Result<TagStore, String> {
    let mut store = load_store();
    let id = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>();
    if !store.tags.iter().any(|t| t.id == id) {
        store.tags.push(TagDef { id, name, color });
        save_store(&store)?;
    }
    Ok(store)
}

#[tauri::command]
pub fn toggle_item_tag(path: String, tag_id: String) -> Result<TagStore, String> {
    let mut store = load_store();
    let entry = store.assignments.entry(path).or_default();
    if let Some(pos) = entry.iter().position(|t| t == &tag_id) {
        entry.remove(pos);
    } else {
        entry.push(tag_id);
    }
    save_store(&store)?;
    Ok(store)
}
