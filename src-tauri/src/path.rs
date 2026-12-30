//! The folder this program is in, on the user's PATH: the installer puts it there, the uninstaller
//! takes it away again.

use anyhow::{bail, Context, Result};

/// `old` with `folder` at the end, or without it; `None` when it already is that way.
fn changed(old: &str, folder: &str, wanted: bool) -> Option<String> {
    let plain = |s: &str| s.trim().trim_matches('"').trim_end_matches('\\').to_lowercase();
    let ours = |entry: &&str| plain(entry) == plain(folder);
    if old.split(';').any(|entry| ours(&entry)) == wanted {
        return None;
    }
    if !wanted {
        return Some(old.split(';').filter(|entry| !ours(entry)).collect::<Vec<_>>().join(";"));
    }
    let old = old.trim_end_matches(';');
    Some(if old.is_empty() { folder.to_owned() } else { format!("{old};{folder}") })
}

const TERMINAL: &str = "@echo off\r\n\
    for %%w in (do plan help --help -h --version) do if \"%~1\"==\"%%w\" goto wait\r\n\
    start \"\" \"%~dp0..\\Rotae.exe\" %*\r\n\
    exit /b\r\n\
    :wait\r\n\
    \"%~dp0..\\Rotae.exe\" %*\r\n";

fn place_command(program_folder: &std::path::Path, wanted: bool) -> Result<std::path::PathBuf> {
    let bin = program_folder.join("bin");
    let file = bin.join("rotae.cmd");
    if wanted {
        std::fs::create_dir_all(&bin)?;
        std::fs::write(&file, TERMINAL)?;
    } else {
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&bin);
    }
    Ok(bin)
}

/// Changes the user's PATH in the registry. New terminals see it once the caller has announced the
/// change (the installer does).
pub fn set(wanted: bool) -> Result<()> {
    use windows_registry::{Type, CURRENT_USER};
    const NOT_FOUND: i32 = 0x8007_0002_u32 as i32;

    let program = std::env::current_exe()?;
    let bin = place_command(program.parent().context("this program is in no folder")?, wanted)?;
    let folder = bin.to_str().context("this folder's name isn't readable")?;
    let before = program.parent().and_then(|f| f.to_str()).unwrap_or_default();
    if folder.contains(';') {
        bail!("{folder} has a ; in its name, which a PATH can't hold");
    }
    let key = CURRENT_USER.create("Environment")?;
    // anything but "there is no PATH yet" stops here: writing over a PATH that couldn't be read would lose it
    let (old, plain) = match key.get_type("Path") {
        Ok(kind) => (key.get_string("Path")?, kind == Type::String),
        Err(e) if e.code().0 == NOT_FOUND => (String::new(), false),
        Err(e) => return Err(e.into()),
    };
    let without_older = changed(&old, before, false);
    let Some(new) = changed(without_older.as_deref().unwrap_or(&old), folder, wanted).or(without_older) else { return Ok(()) };
    // entries such as %USERPROFILE%\bin only work in the kind of value they were in
    if plain { key.set_string("Path", new) } else { key.set_expand_string("Path", new) }?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{changed, place_command};

    const OURS: &str = r"C:\Users\Thảo\AppData\Local\Rotae";

    #[test]
    fn adds_once_and_keeps_the_rest() {
        let old = r"%USERPROFILE%\bin;C:\Tools;";
        let new = changed(old, OURS, true).unwrap();
        assert_eq!(new, format!(r"%USERPROFILE%\bin;C:\Tools;{OURS}"));
        assert_eq!(changed(&new, OURS, true), None);
        assert_eq!(changed("", OURS, true).unwrap(), OURS);
    }

    #[test]
    fn takes_away_only_its_own_folder() {
        let old = format!(r#"C:\Tools;"{}\";C:\Rotae"#, OURS.to_uppercase());
        assert_eq!(changed(&old, OURS, false).unwrap(), r"C:\Tools;C:\Rotae");
        assert_eq!(changed(r"C:\Tools", OURS, false), None);
    }

    #[test]
    fn the_command_file_comes_and_goes() {
        let d = crate::testdir::TestDir::new("command-file");
        let bin = place_command(&d, true).unwrap();
        let text = std::fs::read_to_string(bin.join("rotae.cmd")).unwrap();
        assert!(text.is_ascii() && text.lines().count() == 6 && text.contains(r#""%~dp0..\Rotae.exe" %*"#), "{text}");
        place_command(&d, false).unwrap();
        assert!(!bin.exists());
    }

    #[test]
    fn a_long_path_stays_whole() {
        let old = (0..400).map(|n| format!(r"C:\Programs\number {n}")).collect::<Vec<_>>().join(";");
        let new = changed(&old, OURS, true).unwrap();
        assert!(new.starts_with(&old) && new.ends_with(OURS));
        assert_eq!(changed(&new, OURS, false).unwrap(), old);
    }
}
