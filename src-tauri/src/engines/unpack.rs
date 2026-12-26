use anyhow::{bail, Context, Result};
use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_SYSTEM32};
use std::{
    ffi::{c_char, c_int, c_void, CStr, OsString},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::Path,
    process::Command,
};

const FROM: &str = "ROTAE_UNPACK_FROM";
const INTO: &str = "ROTAE_UNPACK_INTO";

const OK: c_int = 0;
const END: c_int = 1;
const WARN: c_int = -20;

const EXTRACT_TIME: c_int = 0x0004;
const EXTRACT_SECURE_SYMLINKS: c_int = 0x0100;
const EXTRACT_SECURE_NODOTDOT: c_int = 0x0200;
const EXTRACT_SECURE_NOABSOLUTEPATHS: c_int = 0x10000;
const SAFELY: c_int = EXTRACT_TIME | EXTRACT_SECURE_SYMLINKS | EXTRACT_SECURE_NODOTDOT | EXTRACT_SECURE_NOABSOLUTEPATHS;

const READ_BLOCK: usize = 1 << 16;

type Handle = *mut c_void;
type Take = unsafe extern "C" fn(Handle) -> c_int;

fn windows_library() -> Result<Library> {
    Ok(unsafe { Library::load_with_flags("archiveint.dll", LOAD_LIBRARY_SEARCH_SYSTEM32) }?)
}

pub fn available() -> bool {
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| windows_library().is_ok_and(|l| unsafe { l.get::<Take>(b"archive_entry_pathname_w\0") }.is_ok()))
}

pub fn command(src: &Path, dir: &Path) -> Result<Command> {
    let mut cmd = Command::new(std::env::current_exe()?);
    #[cfg(not(test))]
    cmd.arg("--unpack");
    #[cfg(test)]
    cmd.args(["--exact", "engines::unpack::tests::in_a_process_of_its_own", "--ignored", "--nocapture"]);
    cmd.env(FROM, std::path::absolute(src)?).env(INTO, std::path::absolute(dir)?);
    cmd.creation_flags(super::tools::CREATE_NO_WINDOW);
    Ok(cmd)
}

pub fn as_asked() -> bool {
    let asked = |name: &str| std::env::var_os(name).context("nothing to unpack");
    let done = asked(FROM).and_then(|from| asked(INTO).and_then(|into| unpack(&from, Path::new(&into))));
    if let Err(e) = &done {
        eprintln!("{e:#}");
    }
    done.is_ok()
}

fn unpack(src: &OsString, dir: &Path) -> Result<()> {
    std::env::set_current_dir(dir)?;
    let lib = windows_library()?;
    let wide: Vec<u16> = src.encode_wide().chain([0]).collect();
    unsafe {
        let new_reader = lib.get::<unsafe extern "C" fn() -> Handle>(b"archive_read_new\0")?;
        let all_filters = lib.get::<Take>(b"archive_read_support_filter_all\0")?;
        let all_formats = lib.get::<Take>(b"archive_read_support_format_all\0")?;
        let open = lib.get::<unsafe extern "C" fn(Handle, *const u16, usize) -> c_int>(b"archive_read_open_filename_w\0")?;
        let next = lib.get::<unsafe extern "C" fn(Handle, *mut Handle) -> c_int>(b"archive_read_next_header\0")?;
        let name_of = lib.get::<unsafe extern "C" fn(Handle) -> *const u16>(b"archive_entry_pathname_w\0")?;
        let new_writer = lib.get::<unsafe extern "C" fn() -> Handle>(b"archive_write_disk_new\0")?;
        let set_options = lib.get::<unsafe extern "C" fn(Handle, c_int) -> c_int>(b"archive_write_disk_set_options\0")?;
        let extract = lib.get::<unsafe extern "C" fn(Handle, Handle, Handle) -> c_int>(b"archive_read_extract2\0")?;
        let why = lib.get::<unsafe extern "C" fn(Handle) -> *const c_char>(b"archive_error_string\0")?;
        let close_writer = lib.get::<Take>(b"archive_write_close\0")?;
        let free_reader = lib.get::<Take>(b"archive_read_free\0")?;
        let free_writer = lib.get::<Take>(b"archive_write_free\0")?;

        let reason = |h: Handle| {
            let text = why(h);
            if text.is_null() {
                "the archive is damaged".to_string()
            } else {
                CStr::from_ptr(text).to_string_lossy().into_owned()
            }
        };
        let (reader, writer) = (new_reader(), new_writer());
        if reader.is_null() || writer.is_null() {
            bail!("not enough memory");
        }
        let run = || -> Result<()> {
            all_filters(reader);
            all_formats(reader);
            if set_options(writer, SAFELY) < WARN {
                bail!("{}", reason(writer));
            }
            if open(reader, wide.as_ptr(), READ_BLOCK) < WARN {
                bail!("{}", reason(reader));
            }
            loop {
                let mut entry: Handle = std::ptr::null_mut();
                let step = next(reader, &mut entry);
                if step == END {
                    break;
                }
                if step < WARN || entry.is_null() {
                    bail!("{}", reason(reader));
                }
                if name_of(entry).is_null() {
                    bail!("a file in the archive has a name that can't be read");
                }
                if extract(reader, entry, writer) != OK {
                    bail!("{}", reason(reader));
                }
            }
            if close_writer(writer) < WARN {
                bail!("{}", reason(writer));
            }
            Ok(())
        };
        let done = run();
        free_reader(reader);
        free_writer(writer);
        done
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "started by the other tests, as the program starts itself"]
    fn in_a_process_of_its_own() {
        if !super::as_asked() {
            std::process::exit(1);
        }
    }
}
