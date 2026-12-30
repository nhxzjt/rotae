//! Watched folders: a new file that lands in one (a download, a scan, a screenshot) runs the
//! chosen recipe on its own. Polls every two seconds; a file counts once its size stops changing.

use crate::{engines::Action, settings};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::AppHandle;

/// Files Rotae made itself, so a recipe never runs on its own output.
static MADE: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

pub fn made(outputs: &[PathBuf]) {
    let mut m = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.get_or_insert_with(HashSet::new);
    // a long-running PC: older outputs are already in the watcher's "seen" lists anyway
    if m.len() > 10_000 {
        m.clear();
    }
    m.extend(outputs.iter().cloned());
}

fn forget_deleted_outputs(dir: &Path, now: &HashSet<PathBuf>) {
    if let Some(m) = MADE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.retain(|p| p.parent() != Some(dir) || now.contains(p) || p.exists());
    }
}

#[derive(Default)]
struct Handled {
    seen: HashSet<PathBuf>,
    missing: HashSet<PathBuf>,
}

impl Handled {
    fn forget_gone(&mut self, now: &HashSet<PathBuf>) {
        let missing: HashSet<PathBuf> = self.seen.iter().filter(|p| !now.contains(*p)).cloned().collect();
        self.seen.retain(|p| !(missing.contains(p) && self.missing.contains(p)));
        self.missing = missing;
    }
}

/// Made by Rotae, or still being written by a job (a slow encode can sit at one size for a while).
fn is_made(p: &PathBuf) -> bool {
    MADE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.contains(p)) || crate::naming::is_running_output(p)
}

/// Seen before, or Rotae's own output. Outputs go into `seen` too: MADE is emptied now and then
/// on a long-running PC, and an output only remembered there would later be taken for a new
/// file and processed again (and its output after it, and so on).
fn already_handled(seen: &mut HashSet<PathBuf>, p: &PathBuf) -> bool {
    if seen.contains(p) {
        return true;
    }
    if is_made(p) {
        seen.insert(p.clone());
        return true;
    }
    false
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        // watch → files already there (or handled), and sizes of files still being written.
        // Each watch keeps its own list: two watches on one folder (PDFs here, PNGs there) both fire.
        let mut known: HashMap<String, Handled> = HashMap::new();
        let mut growing: HashMap<(String, PathBuf), u64> = HashMap::new();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let watches = settings::get(&app).watches;
            let key = |w: &settings::Watch| format!("{}|{}|{}", w.folder, w.exts.join(","), w.action);
            known.retain(|k, _| watches.iter().any(|w| key(w) == *k));
            growing.retain(|(_, p), _| p.exists());
            for w in &watches {
                let dir = PathBuf::from(&w.folder);
                let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                let Ok(all) = rd.map(|e| e.map(|e| e.path())).collect::<std::io::Result<HashSet<PathBuf>>>() else { continue };
                forget_deleted_outputs(&dir, &all);
                let Some(handled) = known.get_mut(&key(w)) else {
                    // first look: what is already there is left alone
                    known.insert(key(w), Handled { seen: all.into_iter().filter(|p| p.is_file()).collect(), missing: HashSet::new() });
                    continue;
                };
                handled.forget_gone(&all);
                let seen = &mut handled.seen;
                for p in all.into_iter().filter(|p| p.is_file()) {
                    if already_handled(seen, &p) || ignorable(&p) {
                        continue;
                    }
                    let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    let g = (key(w), p.clone());
                    if growing.get(&g) != Some(&size) || size == 0 {
                        growing.insert(g, size);
                        continue;
                    }
                    growing.remove(&g);
                    seen.insert(p.clone());
                    if !w.exts.is_empty() && !w.exts.iter().any(|e| crate::naming::ext(&p) == e.trim().trim_start_matches('.').to_lowercase()) {
                        continue;
                    }
                    match serde_json::from_value::<Action>(w.action.clone()) {
                        Ok(action) if !unattended_ok(&action) => crate::log(&format!("watch {}: action not allowed unattended", w.folder)),
                        Ok(action) => {
                            crate::log(&format!("watch {}: {}", w.folder, p.display()));
                            let _ = crate::jobs::queue(&app, vec![p], action, w.title.clone());
                        }
                        Err(e) => crate::log(&format!("watch: bad action {e}")),
                    }
                }
            }
        }
    });
}

/// Files arriving in a watched folder can come from anyone (a download, a share). Nothing that
/// runs commands, destroys data or sends the file off this PC is done without the user present.
fn unattended_ok(a: &Action) -> bool {
    // allow-list: an action added later stays off for watched folders until it is put here
    match a {
        Action::Chain { steps } => steps.iter().all(unattended_ok),
        Action::Convert { .. }
        | Action::Compress { .. }
        | Action::Resize { .. }
        | Action::Rotate { .. }
        | Action::StripMetadata
        | Action::Clean { .. }
        | Action::ExtractAudio { .. }
        | Action::Mute
        | Action::Crop { .. }
        | Action::AddBg { .. }
        | Action::Trim { .. }
        | Action::FormatJson { .. }
        | Action::Zip
        | Action::Hash
        | Action::Hashes { .. }
        | Action::Identify
        | Action::TargetSize { .. }
        | Action::Fit { .. }
        | Action::PickPages { .. }
        | Action::Speed { .. }
        | Action::Flip { .. }
        | Action::Thumbnail
        | Action::AudioFix { .. }
        | Action::Ocr { .. }
        | Action::QrRead
        | Action::IconSet { .. }
        | Action::Palette
        | Action::Watermark { .. }
        | Action::Vectorize
        | Action::RemoveBg
        | Action::BlurFaces
        | Action::Upscale { .. }
        | Action::PageNumbers
        | Action::PdfText
        | Action::ExtractImages => true,
        _ => false,
    }
}

/// Browser partial downloads and temporary files.
fn ignorable(p: &std::path::Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    n.starts_with('~') || n.starts_with('.') || [".crdownload", ".part", ".tmp", ".download", ".partial"].iter().any(|e| n.ends_with(e))
}

#[tauri::command]
pub async fn folder_exists(path: String) -> bool {
    std::path::Path::new(&path).is_dir()
}

#[cfg(test)]
mod tests {
    use super::{already_handled, forget_deleted_outputs, made, Handled};
    use crate::engines::Action;
    use std::{collections::HashSet, path::PathBuf};

    #[test]
    fn a_new_file_under_an_old_name_is_new_once_the_old_one_was_gone_for_two_looks() {
        let scan = PathBuf::from("scan.pdf");
        let here = HashSet::from([scan.clone()]);
        let mut handled = Handled { seen: here.clone(), missing: HashSet::new() };
        handled.forget_gone(&HashSet::new());
        assert!(already_handled(&mut handled.seen, &scan), "a program that saves by replacing the file is not a new file");
        handled.forget_gone(&here);
        handled.forget_gone(&HashSet::new());
        assert!(already_handled(&mut handled.seen, &scan));
        handled.forget_gone(&HashSet::new());
        assert!(!already_handled(&mut handled.seen, &scan));
    }

    #[test]
    fn a_deleted_output_no_longer_hides_a_new_file_of_that_name() {
        let dir = std::env::temp_dir().join(format!("rotae-test-made-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (kept, deleted) = (dir.join("kept.jpg"), dir.join("deleted.jpg"));
        std::fs::write(&kept, "x").unwrap();
        made(&[kept.clone(), deleted.clone()]);
        forget_deleted_outputs(&dir, &HashSet::new());
        assert!(already_handled(&mut HashSet::new(), &kept));
        assert!(!already_handled(&mut HashSet::new(), &deleted));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_safe_actions_run_unattended() {
        assert!(super::unattended_ok(&Action::Convert { to: "png".into() }));
        assert!(super::unattended_ok(&Action::Chain { steps: vec![Action::StripMetadata, Action::Zip] }));
        assert!(!super::unattended_ok(&Action::Shred));
        assert!(!super::unattended_ok(&Action::Chain { steps: vec![Action::Zip, Action::Custom { command: "x".into() }] }));
    }
}
