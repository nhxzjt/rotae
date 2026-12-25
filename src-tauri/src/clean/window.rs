use super::{elsewhere, redact, scan, CoverPage, Scan};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[tauri::command]
pub async fn clean_scan(window: tauri::WebviewWindow, path: String) -> Result<Scan, String> {
    // an editor window may read only the file it was opened for
    let own = window.url().ok().and_then(|u| u.query_pairs().find(|(k, _)| k == "path").map(|(_, v)| v.into_owned()));
    if own.as_deref() != Some(path.as_str()) {
        return Err("this window can only look at its own file".into());
    }
    let p = std::path::PathBuf::from(path);
    tauri::async_runtime::spawn_blocking(move || scan(&p).map_err(|e| format!("{e:#}"))).await.map_err(|e| e.to_string())?
}

static SEARCHES: std::sync::Mutex<BTreeMap<String, Arc<AtomicU64>>> = std::sync::Mutex::new(BTreeMap::new());

fn new_search(window: &str) -> (Arc<AtomicU64>, u64) {
    let mut all = SEARCHES.lock().unwrap_or_else(|e| e.into_inner());
    let turns = all.entry(window.to_string()).or_default().clone();
    let turn = turns.fetch_add(1, Ordering::SeqCst) + 1;
    (turns, turn)
}

#[tauri::command]
pub async fn clean_elsewhere(window: tauri::WebviewWindow, path: String, pages: Vec<CoverPage>) -> Result<redact::Found, String> {
    let own = window.url().ok().and_then(|u| u.query_pairs().find(|(k, _)| k == "path").map(|(_, v)| v.into_owned()));
    if own.as_deref() != Some(path.as_str()) {
        return Err("this window can only look at its own file".into());
    }
    let (turns, turn) = new_search(window.label());
    let p = std::path::PathBuf::from(path);
    let search = move || elsewhere(&p, &pages, &|| turns.load(Ordering::SeqCst) != turn);
    tauri::async_runtime::spawn_blocking(move || search().map_err(|e| format!("{e:#}"))).await.map_err(|e| e.to_string())?
}
