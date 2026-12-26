use super::{note, tools, Progress};
use anyhow::{bail, Context, Result};
use std::{
    fs::File,
    io::{BufWriter, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::{Foundation::FILETIME, Storage::FileSystem::FileTimeToLocalFileTime, System::Time::FileTimeToSystemTime};
use zip::{write::SimpleFileOptions, CompressionMethod, DateTime, ZipWriter};

const PACKED_ALREADY: &[&str] = &[
    "7z", "aac", "apk", "avif", "br", "bz2", "cab", "docx", "flac", "gif", "gz", "heic", "heif", "jar", "jpeg", "jpg", "jxl", "m4a", "m4v", "mkv", "mov", "mp3", "mp4", "msix",
    "odp", "ods", "odt", "ogg", "opus", "png", "pptx", "rar", "webm", "webp", "whl", "wmv", "xlsx", "xz", "zip", "zst",
];
const FOUR_GIB_WITH_ROOM: u64 = 0xF000_0000;
const SMALLEST_STEP_SHOWN: f32 = 0.005;

struct Entry {
    path: PathBuf,
    name: String,
    folder: bool,
    bytes: u64,
    written: u64,
}

fn local_time(filetime: u64) -> Option<DateTime> {
    let utc = FILETIME { dwLowDateTime: filetime as u32, dwHighDateTime: (filetime >> 32) as u32 };
    let mut local = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut t = unsafe { std::mem::zeroed() };
    if unsafe { FileTimeToLocalFileTime(&utc, &mut local) == 0 || FileTimeToSystemTime(&local, &mut t) == 0 } {
        return None;
    }
    DateTime::from_date_and_time(t.wYear, t.wMonth as u8, t.wDay as u8, t.wHour as u8, t.wMinute as u8, t.wSecond as u8).ok()
}

fn list(roots: &[PathBuf], out: &Path) -> Result<(Vec<Entry>, usize)> {
    let mut entries = Vec::new();
    let mut linked_folders = 0;
    let mut waiting: Vec<(PathBuf, String)> = Vec::new();
    for root in roots.iter().rev() {
        let name = root.file_name().context("this can't be zipped as a whole")?.to_string_lossy().into_owned();
        waiting.push((root.clone(), name));
    }
    while let Some((path, name)) = waiting.pop() {
        if path == out {
            continue;
        }
        let shown = || format!("couldn't read {}", path.display());
        let points_elsewhere = std::fs::symlink_metadata(&path).with_context(shown)?.file_type().is_symlink();
        let meta = std::fs::metadata(&path).with_context(shown)?;
        if meta.is_dir() && points_elsewhere {
            linked_folders += 1;
            continue;
        }
        if meta.is_dir() {
            let mut inside: Vec<_> = std::fs::read_dir(&path).with_context(shown)?.collect::<std::io::Result<_>>().with_context(shown)?;
            inside.sort_by_key(|e| std::cmp::Reverse(e.file_name()));
            waiting.extend(inside.into_iter().map(|e| (e.path(), format!("{name}/{}", e.file_name().to_string_lossy()))));
        }
        entries.push(Entry { folder: meta.is_dir(), bytes: if meta.is_dir() { 0 } else { meta.len() }, written: meta.last_write_time(), path, name });
    }
    Ok((entries, linked_folders))
}

pub fn zip(roots: &[PathBuf], out: &Path, progress: Progress) -> Result<()> {
    let (entries, linked_folders) = list(roots, out)?;
    let total = entries.iter().map(|e| e.bytes).sum::<u64>().max(1);
    let (mut done, mut shown_at) = (0u64, 0f32);
    let mut w = ZipWriter::new(BufWriter::with_capacity(1 << 20, File::create(out)?));
    let mut buf = vec![0u8; 1 << 20];
    for e in &entries {
        let packed = PACKED_ALREADY.contains(&crate::naming::ext(&e.path).as_str());
        let mut how =
            SimpleFileOptions::default().compression_method(if packed { CompressionMethod::Stored } else { CompressionMethod::Deflated }).large_file(e.bytes >= FOUR_GIB_WITH_ROOM);
        if let Some(t) = local_time(e.written) {
            how = how.last_modified_time(t);
        }
        if e.folder {
            w.add_directory(e.name.as_str(), how)?;
            continue;
        }
        let shown = || format!("couldn't read {}", e.path.display());
        let mut f = File::open(&e.path).with_context(shown)?;
        w.start_file(e.name.as_str(), how)?;
        loop {
            if tools::quitting() {
                bail!("Rotae was closed");
            }
            let n = f.read(&mut buf).with_context(shown)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
            done += n as u64;
            let at = (done as f32 / total as f32).min(1.0);
            if at - shown_at >= SMALLEST_STEP_SHOWN {
                shown_at = at;
                progress(at);
            }
        }
    }
    w.finish()?.flush()?;
    if linked_folders > 0 {
        note(&format!("{linked_folders} linked folder{} left out: they point somewhere else", if linked_folders == 1 { " was" } else { "s were" }));
    }
    Ok(())
}
