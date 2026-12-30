use crate::engines::{self, say, Action};
use std::{
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
};

const HELP: &str = "\
Rotae in the terminal

  rotae do \"under 10 MB, 720p\" talk.mp4
  rotae do \"remove the location, zip\" *.jpg
  rotae plan \"keep pages 1-3, set a password\" deed.pdf

  do      runs the steps and writes the paths of the new files
  plan    only says what the steps would be

The words can be English or Vietnamese. The original files stay as they are.
Nothing runs when a word was not understood; add --anyway after do to run the rest.
A step that needs a password takes it from the ROTAE_PASSWORD variable.
Leaves with 0 when all went well, 1 when a file failed, 2 when the words were not understood.
";

const FAILED: i32 = 1;
const NOT_UNDERSTOOD: i32 = 2;

pub fn asked(args: &[String]) -> bool {
    matches!(args.first().map(String::as_str), Some("do" | "plan" | "help" | "--help" | "-h" | "--version"))
}

pub fn answer(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let command = args.first().map(String::as_str).unwrap_or_default();
    if command == "--version" {
        let _ = writeln!(out, "Rotae {}", env!("CARGO_PKG_VERSION"));
        return 0;
    }
    if !matches!(command, "do" | "plan") {
        let _ = write!(out, "{HELP}");
        return 0;
    }
    let anyway = args.iter().skip(1).take_while(|a| a.starts_with("--")).any(|a| a == "--anyway");
    let rest: Vec<&String> = args.iter().skip(1).skip_while(|a| *a == "--anyway").collect();
    let Some((words, names)) = rest.split_first().filter(|r| !r.1.is_empty()) else {
        let _ = write!(err, "{HELP}");
        return NOT_UNDERSTOOD;
    };
    let mut files = Vec::new();
    for name in names {
        let found = matching(name);
        if found.is_empty() {
            let _ = writeln!(err, "There is no file {name}");
            return NOT_UNDERSTOOD;
        }
        files.extend(found);
    }
    let plan = say::plan(words, &files.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    let steps = |to: &mut dyn Write| plan.steps.iter().enumerate().for_each(|(i, s)| drop(writeln!(to, "{}. {}", i + 1, s.label)));
    if command == "plan" {
        steps(out);
    }
    for u in &plan.unknown {
        let _ = writeln!(err, "Not understood: {u}");
    }
    for p in &plan.problems {
        let _ = writeln!(err, "{p}");
    }
    if plan.steps.is_empty() && plan.unknown.is_empty() && plan.problems.is_empty() {
        let _ = writeln!(err, "Nothing to do was found in \"{words}\"");
    }
    let go = plan.sure() || (anyway && !plan.steps.is_empty() && plan.problems.is_empty());
    if !go {
        return NOT_UNDERSTOOD;
    }
    if command == "plan" {
        return 0;
    }
    steps(err);
    let mut list: Vec<Action> = plan.steps.into_iter().map(|s| s.action).collect();
    if let Err(why) = list.iter_mut().try_for_each(|a| fill_in(a, std::env::var("ROTAE_PASSWORD").ok())) {
        let _ = writeln!(err, "{why}");
        return NOT_UNDERSTOOD;
    }
    let action = if list.len() == 1 { list.remove(0) } else { Action::Chain { steps: list } };
    if run(&files, &action, out, err) {
        0
    } else {
        FAILED
    }
}

fn fill_in(a: &mut Action, secret: Option<String>) -> Result<(), &'static str> {
    match a {
        Action::Protect { password } | Action::Unprotect { password } | Action::Encrypt { password } | Action::Decrypt { password } => {
            *password = secret.filter(|s| !s.is_empty()).ok_or("This needs a password: put it in the ROTAE_PASSWORD variable first")?;
        }
        Action::Watermark { text } if text.is_empty() => return Err("Which text? Write it in the words, for example: watermark \"Draft\""),
        _ => {}
    }
    Ok(())
}

fn run(files: &[PathBuf], action: &Action, out: &mut dyn Write, err: &mut dyn Write) -> bool {
    let units: Vec<Vec<PathBuf>> = if engines::is_group(action) { vec![files.to_vec()] } else { files.iter().map(|f| vec![f.clone()]).collect() };
    let watched = std::io::stderr().is_terminal();
    let mut all_well = true;
    engines::take_notes();
    for (i, unit) in units.iter().enumerate() {
        let name = unit[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let progress = |p: f32| {
            if watched {
                eprint!("\r{:3.0}% ", (i as f32 + p.clamp(0.0, 1.0)) / units.len() as f32 * 100.0);
            }
        };
        crate::naming::begin();
        let made = engines::run(unit, action, &progress);
        if watched {
            eprint!("\r      \r");
        }
        match made {
            Ok(made) => {
                crate::naming::finish();
                made.iter().for_each(|p| drop(writeln!(out, "{}", p.display())));
            }
            Err(e) => {
                crate::naming::discard();
                all_well = false;
                let _ = writeln!(err, "{name}: {e}");
            }
        }
        for n in engines::take_notes() {
            let _ = writeln!(err, "{name}: {n}");
        }
    }
    all_well
}

fn matching(name: &str) -> Vec<PathBuf> {
    let whole = std::path::absolute(name).unwrap_or_else(|_| name.into());
    if whole.exists() {
        return vec![whole];
    }
    let (Some(folder), Some(pattern)) = (whole.parent(), whole.file_name().and_then(|n| n.to_str())) else { return vec![] };
    if !pattern.contains(['*', '?']) {
        return vec![];
    }
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let fits = |p: &Path| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| like(&pattern, &n.to_lowercase().chars().collect::<Vec<_>>()));
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && fits(p)).collect();
    found.sort();
    found
}

fn like(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n, mut star) = (0, 0, None);
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(c) if *c == '?' || *c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match star {
                Some((at, from)) => {
                    star = Some((at, from + 1));
                    p = at + 1;
                    n = from + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(args: &[&str]) -> (i32, String, String) {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = answer(&args, &mut out, &mut err);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    fn picture(folder: &Path, name: &str) -> String {
        let p = folder.join(name);
        image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([x as u8 * 3, y as u8 * 5, 90])).save(&p).unwrap();
        p.to_str().unwrap().to_string()
    }

    #[test]
    fn stars_and_question_marks() {
        let l = |p: &str, n: &str| like(&p.chars().collect::<Vec<_>>(), &n.chars().collect::<Vec<_>>());
        assert!(l("*.jpg", "a.b.jpg") && l("a?c*", "abcd") && l("*", "") && l("**a", "bca") && l("a*b*c", "axxbyyc"));
        assert!(!l("*.jpg", "a.png") && !l("a?", "a") && !l("", "a") && !l("a*b", "axc"));
    }

    #[test]
    fn plan_says_the_steps_and_touches_nothing() {
        let d = crate::testdir::TestDir::new("terminal-plan");
        let a = picture(&d, "a.png");
        let (code, out, err) = told(&["plan", "jpg, 50%", &a]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "1. Convert to JPG\n2. Resize to 50%\n", ""));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    }

    #[test]
    fn do_makes_the_files_and_names_them() {
        let d = crate::testdir::TestDir::new("terminal-do");
        picture(&d, "a.png");
        picture(&d, "b.png");
        let stars = d.join("*.png");
        let (code, out, err) = told(&["do", "đổi sang jpg", stars.to_str().unwrap()]);
        assert_eq!(code, 0, "{err}");
        let made: Vec<&Path> = out.lines().map(Path::new).collect();
        assert_eq!(made.len(), 2);
        assert!(made.iter().all(|p| p.extension().unwrap() == "jpg" && p.is_file()));
    }

    #[test]
    fn unknown_words_stop_it_unless_told_otherwise() {
        let d = crate::testdir::TestDir::new("terminal-unknown");
        let a = picture(&d, "a.png");
        let (code, out, err) = told(&["do", "jpg with glitter", &a]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("glitter"), "{err}");
        assert_eq!(told(&["do", "--anyway", "jpg with glitter", &a]).0, 0);
        assert_eq!(told(&["do", "--anyway", "glitter", &a]).0, 2);
    }

    #[test]
    fn wrong_use_and_missing_files_are_told() {
        assert_eq!(told(&["do", "jpg"]).0, 2);
        let (code, _, err) = told(&["do", "jpg", "no-such-file.png"]);
        assert_eq!(code, 2);
        assert!(err.contains("no-such-file.png"));
        assert_eq!(told(&["help"]).0, 0);
    }

    #[test]
    fn a_password_never_comes_from_the_words() {
        let mut a = Action::Protect { password: String::new() };
        assert!(fill_in(&mut a, None).is_err());
        assert!(fill_in(&mut a, Some(String::new())).is_err());
        fill_in(&mut a, Some("made up".into())).unwrap();
        assert!(matches!(a, Action::Protect { password } if password == "made up"));
    }
}
