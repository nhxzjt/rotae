mod read;
#[cfg(test)]
mod tests;
mod want;

use super::{Action, Level};
use crate::naming::{ext, kind, Kind};
use std::path::Path;
use want::{hear, About, Want, TO_THE_END};

#[derive(serde::Serialize, Clone, Debug)]
pub struct Step {
    pub label: String,
    pub action: Action,
    pub ask: Option<&'static str>,
}

#[derive(serde::Serialize, Clone, Debug, Default)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub unknown: Vec<String>,
    pub problems: Vec<String>,
}

impl Plan {
    pub fn sure(&self) -> bool {
        !self.steps.is_empty() && self.unknown.is_empty() && self.problems.is_empty()
    }
}

const LONGEST: usize = 600;

pub fn plan(text: &str, files: &[&Path]) -> Plan {
    let kinds: Vec<Kind> = files.iter().map(|p| kind(p)).collect();
    let any = |k: Kind| kinds.contains(&k);
    let exts: Vec<String> = files.iter().map(|p| ext(p)).collect();
    let about = About {
        exts: exts.clone(),
        image: any(Kind::Image),
        video: any(Kind::Video),
        audio: any(Kind::Audio),
        pdf: any(Kind::Pdf),
        office: any(Kind::Office),
        archive: any(Kind::Archive),
        text: any(Kind::Text),
        many: files.len() > 1,
    };
    let short: String = text.chars().take(LONGEST).collect();
    let heard = hear(&short, &about);
    let mut plan = Plan { steps: vec![], unknown: heard.unknown, problems: heard.problems };
    if short.len() < text.len() {
        plan.problems.push("That is too long to read as one wish".into());
    }
    let (steps, problem) = settle(&heard.wants, &exts);
    plan.steps = steps.into_iter().map(step).collect();
    plan.problems.extend(problem);
    if plan.steps.is_empty() && plan.problems.is_empty() && !heard.wants.is_empty() {
        plan.problems.push("Nothing to do: the file is that already".into());
    }
    plan
}

fn settle(wants: &[Want], files: &[String]) -> (Vec<Action>, Option<String>) {
    let mut ranked: Vec<Want> = wants.to_vec();
    if ranked.iter().any(|w| matches!(w, Want::Do(Action::TargetSize { .. }))) {
        ranked.retain(|w| !matches!(w, Want::Shrink(_)));
    }
    ranked.sort_by_key(rank);
    let mut orders = vec![ranked.clone()];
    if let Some(cut) = ranked.iter().position(|w| matches!(w, Want::Do(Action::RemoveBg))) {
        let mut first = ranked.clone();
        let w = first.remove(cut);
        let at = first.iter().position(|w| matches!(w, Want::To(_))).unwrap_or(cut).min(cut);
        first.insert(at, w);
        orders.insert(0, first);
    }
    let converts_last = |w: &Want| (rank(w).max(1), matches!(w, Want::To(_)));
    let mut late = ranked.clone();
    late.sort_by_key(converts_last);
    let mut early = ranked;
    early.sort_by_key(|w| (rank(w), !matches!(w, Want::To(_))));
    orders.extend([late, early]);
    let mut first_problem = None;
    let mut best = Vec::new();
    for order in orders {
        match walk(&order, files) {
            Ok(done) => return (done, None),
            Err((done, why)) => {
                if first_problem.is_none() {
                    first_problem = Some(why);
                    best = done;
                }
            }
        }
    }
    (best, first_problem)
}

fn rank(w: &Want) -> u8 {
    match w {
        Want::Shrink(_) | Want::Do(Action::TargetSize { .. }) => 5,
        Want::Lock => 6,
        Want::Do(Action::Zip) => 7,
        Want::Do(Action::Encrypt { .. }) => 8,
        Want::Do(Action::Hashes { .. }) => 9,
        _ => 1,
    }
}

type Walked = Result<Vec<Action>, (Vec<Action>, String)>;

fn walk(wants: &[Want], files: &[String]) -> Walked {
    let mut now: Vec<String> = files.to_vec();
    let mut done: Vec<Action> = Vec::new();
    for (i, w) in wants.iter().enumerate() {
        let merges_later = wants[i + 1..].iter().any(|w| matches!(w, Want::OnePdf | Want::Do(Action::Merge)));
        for a in actions(w, &now, merges_later).map_err(|why| (done.clone(), why))? {
            if done.iter().any(|d| same(d, &a)) {
                continue;
            }
            match after(&a, &now) {
                Ok(next) => now = next,
                Err(why) => return Err((done, why)),
            }
            done.push(a);
        }
    }
    Ok(done)
}

fn same(a: &Action, b: &Action) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

fn kind_of(ext: &str) -> Kind {
    kind(Path::new(&format!("a.{ext}")))
}

fn all(files: &[String], k: Kind) -> bool {
    !files.is_empty() && files.iter().all(|e| kind_of(e) == k)
}

fn is_format(ext: &str, to: &str) -> bool {
    ext == to || matches!((ext, to), ("jpeg", "jpg") | ("tif", "tiff") | ("yml", "yaml") | ("htm", "html") | ("markdown", "md"))
}

fn convert(to: &str) -> Action {
    Action::Convert { to: to.into() }
}

fn actions(w: &Want, now: &[String], merges_later: bool) -> Result<Vec<Action>, String> {
    Ok(match w {
        Want::To(f) if now.iter().all(|e| is_format(e, f)) => vec![],
        Want::To("jpg" | "png" | "webp") if all(now, Kind::Video) => return Err("From a video, write \"a picture every 5 seconds\" or \"thumbnail\"".into()),
        Want::To(f) => vec![convert(f)],
        Want::OnePdf => {
            let mut list = Vec::new();
            if now.iter().any(|e| !matches!(kind_of(e), Kind::Pdf | Kind::Image)) {
                list.push(convert("pdf"));
            }
            list.push(Action::Merge);
            list
        }
        Want::Do(Action::Merge) if now.iter().any(|e| matches!(kind_of(e), Kind::Office | Kind::Text)) && !merges_later => vec![convert("pdf"), Action::Merge],
        Want::Do(Action::Fit { width: 0, height }) if all(now, Kind::Video) => vec![Action::Resize { value: *height }],
        Want::Do(Action::Convert { to }) => vec![convert(to)],
        Want::Do(Action::Decrypt { .. }) if !now.iter().all(|e| e == "age") => return Err("Only files encrypted by Rotae (.age) can be decrypted".into()),
        Want::Do(a) => vec![a.clone()],
        Want::Shrink(level) => vec![Action::Compress { level: *level }],
        Want::Text { copy } => match now.first().map(|e| kind_of(e)) {
            Some(Kind::Image) => vec![Action::Ocr { to: if *copy { "clipboard" } else { "txt" }.into() }],
            Some(Kind::Pdf) => vec![Action::PdfText],
            Some(Kind::Office) => vec![convert("txt")],
            Some(Kind::Text) if *copy => vec![Action::CopyText],
            Some(Kind::Video | Kind::Audio) => vec![Action::Transcribe { burn: false }],
            _ => return Err("There is no text to take out of this file".into()),
        },
        Want::Subtitles { burn: true } if is_film_with_subtitles(now) => vec![Action::BurnFile],
        Want::Subtitles { burn } => vec![Action::Transcribe { burn: *burn }],
        Want::Pictures => match now.first().map(|e| kind_of(e)) {
            Some(Kind::Pdf) => vec![Action::ExtractImages],
            Some(Kind::Video) => vec![Action::Frames { every: 1.0 }],
            _ => return Err("Pictures can be taken out of a PDF or a video".into()),
        },
        Want::Lock if all(now, Kind::Pdf) => vec![Action::Protect { password: String::new() }],
        Want::Lock => return Err("Only a PDF can carry a password; write \"encrypt\" to lock any other file".into()),
        Want::Unlock if all(now, Kind::Pdf) => vec![Action::Unprotect { password: String::new() }],
        Want::Unlock if now.iter().all(|e| e == "age") => vec![Action::Decrypt { password: String::new() }],
        Want::Unlock => return Err("A password can be taken off a PDF or a file encrypted by Rotae (.age)".into()),
    })
}

fn after(a: &Action, now: &[String]) -> Result<Vec<String>, String> {
    let needs = |ok: &[Kind], what: &str| -> Result<(), String> {
        match now.iter().find(|e| !ok.contains(&kind_of(e))) {
            None if now.is_empty() => Err("Choose a file first".into()),
            None => Ok(()),
            Some(e) => Err(format!("\"{what}\" does not work on {} files", if e.is_empty() { "such".into() } else { e.to_uppercase() })),
        }
    };
    let what = label(a);
    let each = |to: &str| Ok(vec![to.to_string(); now.len()]);
    let one = |to: &str| Ok(vec![to.to_string()]);
    let same = || Ok(now.to_vec());
    use Kind::*;
    match a {
        Action::Convert { to } => {
            for e in now {
                if !can_become(e, to) {
                    return Err(format!("A {} file cannot become {}", e.to_uppercase(), to.to_uppercase()));
                }
            }
            each(to)
        }
        Action::Compress { .. } | Action::TargetSize { .. } => {
            needs(&[Image, Video, Audio, Pdf], &what)?;
            Ok(now
                .iter()
                .map(|e| match kind_of(e) {
                    Video => "mp4".into(),
                    Audio => "mp3".into(),
                    Image if !matches!(e.as_str(), "png" | "webp") => "jpg".into(),
                    _ => e.clone(),
                })
                .collect())
        }
        Action::Resize { .. } | Action::Fit { .. } | Action::Flip { .. } => needs(&[Image, Video], &what).and_then(|_| same()),
        Action::Rotate { .. } => needs(&[Image, Video, Pdf], &what).and_then(|_| same()),
        Action::Clean { .. } => needs(&[Image, Video, Audio, Pdf, Office], &what).and_then(|_| same()),
        Action::ExtractAudio { to } => needs(&[Video], &what).and_then(|_| each(to)),
        Action::Mute => needs(&[Video], &what).and_then(|_| same()),
        Action::Trim { .. } | Action::Speed { .. } | Action::AudioFix { .. } => needs(&[Video, Audio], &what).and_then(|_| same()),
        Action::BurnFile => one("mp4"),
        Action::Transcribe { burn: true } => needs(&[Video], &what).and_then(|_| each("mp4")),
        Action::Transcribe { .. } => needs(&[Video, Audio], &what).and_then(|_| each("srt")),
        Action::Frames { every } if *every <= 0.0 => Err("The time between two pictures has to be more than zero".into()),
        Action::Frames { .. } => needs(&[Video], &what).and_then(|_| each("")),
        Action::Thumbnail => needs(&[Video], &what).and_then(|_| each("jpg")),
        Action::Slideshow { .. } => needs(&[Image], &what).and_then(|_| several(now)).and_then(|_| one("mp4")),
        Action::ContactSheet => needs(&[Image], &what).and_then(|_| several(now)).and_then(|_| one("jpg")),
        Action::Merge => {
            several(now)?;
            if all(now, Video) {
                one("mp4")
            } else if all(now, Audio) {
                one(now.first().filter(|e| ["mp3", "wav", "m4a", "flac", "ogg", "opus"].contains(&e.as_str())).map_or("mp3", String::as_str))
            } else if now.iter().all(|e| matches!(kind_of(e), Pdf | Image)) {
                one("pdf")
            } else {
                Err("These files cannot be merged together".into())
            }
        }
        Action::Split | Action::PickPages { .. } | Action::PageNumbers | Action::PdfText | Action::ExtractImages | Action::Protect { .. } | Action::Unprotect { .. } => {
            needs(&[Pdf], &what)?;
            match a {
                Action::PdfText => each("txt"),
                Action::ExtractImages => each(""),
                _ => same(),
            }
        }
        Action::Watermark { .. } => needs(&[Image, Pdf], &what).and_then(|_| same()),
        Action::RemoveBg => needs(&[Image], &what).and_then(|_| each("png")),
        Action::BlurFaces | Action::Upscale { .. } => needs(&[Image], &what).and_then(|_| same()),
        Action::Ocr { .. } => needs(&[Image], &what).and_then(|_| each("txt")),
        Action::QrRead | Action::Palette => needs(&[Image], &what).and_then(|_| same()),
        Action::Vectorize => needs(&[Image], &what).and_then(|_| each("svg")),
        Action::IconSet { .. } => needs(&[Image], &what).and_then(|_| each("")),
        Action::Zip => one("zip"),
        Action::Extract => needs(&[Archive], &what).and_then(|_| each("")),
        Action::Encrypt { .. } => each("age"),
        Action::CopyText => needs(&[Text], &what).and_then(|_| same()),
        _ => same(),
    }
}

const SUBTITLE_FILES: [&str; 4] = ["srt", "vtt", "ass", "ssa"];

pub fn is_film_with_subtitles(exts: &[String]) -> bool {
    let words = exts.iter().filter(|e| SUBTITLE_FILES.contains(&e.as_str())).count();
    let films = exts.iter().filter(|e| kind_of(e) == Kind::Video).count();
    exts.len() == 2 && words == 1 && films == 1
}

fn several(now: &[String]) -> Result<(), String> {
    if now.len() < 2 {
        return Err("That needs at least two files".into());
    }
    Ok(())
}

fn can_become(from: &str, to: &str) -> bool {
    let words = matches!(from, "doc" | "docx" | "docm" | "odt" | "rtf");
    match kind_of(from) {
        Kind::Image => matches!(to, "jpg" | "png" | "webp" | "avif" | "pdf" | "ico" | "bmp" | "tiff" | "gif") || (from == "gif" && matches!(to, "mp4" | "webm" | "mov" | "mkv")),
        Kind::Video => matches!(to, "mp4" | "mov" | "webm" | "mkv" | "gif" | "avi"),
        Kind::Audio => matches!(to, "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus"),
        Kind::Pdf => matches!(to, "jpg" | "png" | "webp"),
        Kind::Office => to == "pdf" || (words && matches!(to, "txt" | "docx")) || (from == "docx" && to == "md"),
        Kind::Text => match to {
            "pdf" => true,
            "html" => !matches!(from, "html" | "htm"),
            "docx" => matches!(from, "md" | "markdown" | "html" | "htm"),
            "json" => matches!(from, "csv" | "tsv" | "yaml" | "yml" | "toml" | "xml"),
            "csv" => from == "json",
            "yaml" | "toml" => matches!(from, "json" | "yaml" | "yml" | "toml" | "xml"),
            _ => false,
        },
        _ => false,
    }
}

fn step(action: Action) -> Step {
    let ask = match &action {
        Action::Protect { password } | Action::Unprotect { password } | Action::Encrypt { password } | Action::Decrypt { password } if password.is_empty() => Some("password"),
        Action::Watermark { text } if text.is_empty() => Some("text"),
        _ => None,
    };
    Step { label: label(&action), action, ask }
}

fn clock(s: f64) -> String {
    let (whole, part) = (s.trunc() as u64, (s.fract() * 10.0).round() as u64);
    let tail = if part > 0 { format!(".{part}") } else { String::new() };
    if whole >= 3600 {
        format!("{}:{:02}:{:02}{tail}", whole / 3600, whole / 60 % 60, whole % 60)
    } else {
        format!("{}:{:02}{tail}", whole / 60, whole % 60)
    }
}

fn number(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn label(a: &Action) -> String {
    match a {
        Action::Convert { to } => format!("Convert to {}", to.to_uppercase()),
        Action::Compress { level } => match level {
            Level::Low => "Compress lightly",
            Level::Medium => "Compress",
            Level::High => "Compress strongly",
        }
        .into(),
        Action::TargetSize { mb } if *mb < 1.0 => format!("Under {} KB", number(mb * 1000.0)),
        Action::TargetSize { mb } => format!("Under {} MB", number(*mb)),
        Action::Resize { value } if *value >= 100 => format!("Resize to {value}p"),
        Action::Resize { value } => format!("Resize to {value}%"),
        Action::Fit { width: 0, height } => format!("{height} pixels high"),
        Action::Fit { width, height: 0 } => format!("{width} pixels wide"),
        Action::Fit { width, height } => format!("Fit into {width} × {height}"),
        Action::Rotate { deg } => format!("Turn {deg}°"),
        Action::Flip { dir } => if dir == "v" { "Flip upside down" } else { "Mirror" }.into(),
        Action::Clean { .. } => "Remove hidden info".into(),
        Action::ExtractAudio { to } => format!("Take the sound out as {}", to.to_uppercase()),
        Action::Mute => "Remove the sound".into(),
        Action::Trim { start, end } => match (*start, *end) {
            (s, e) if s < 0.0 && e >= TO_THE_END => format!("Keep the last {}", clock(-s)),
            (s, e) if e < 0.0 && s == 0.0 => format!("Cut off the last {}", clock(-e)),
            (s, e) if e >= TO_THE_END => format!("Keep from {} to the end", clock(s)),
            (s, e) => format!("Keep {} to {}", clock(s), clock(e)),
        },
        Action::Speed { factor } => format!("Speed {}×", number(*factor)),
        Action::AudioFix { mode } => if mode == "denoise" { "Remove noise" } else { "Even out loudness" }.into(),
        Action::Transcribe { burn } => if *burn { "Write subtitles into the video" } else { "Subtitles from speech (.srt)" }.into(),
        Action::BurnFile => "Put the subtitle file into the video".into(),
        Action::Frames { every } => format!("A picture every {} s", number(*every)),
        Action::Thumbnail => "Thumbnail".into(),
        Action::Merge => "Merge into one file".into(),
        Action::Slideshow { seconds } => format!("Slideshow, {} s each", number(*seconds)),
        Action::ContactSheet => "Contact sheet".into(),
        Action::Split => "Split into single pages".into(),
        Action::PickPages { list, drop } if list == "-1" => if *drop { "Remove the last page" } else { "Keep the last page" }.into(),
        Action::PickPages { list, drop } => format!("{} {}", if *drop { "Remove pages" } else { "Keep pages" }, list.replace("--1", " to the last").replace("-1", "last")),
        Action::PageNumbers => "Page numbers".into(),
        Action::PdfText => "Text into a file".into(),
        Action::ExtractImages => "Take the pictures out".into(),
        Action::Protect { .. } => "Set a password".into(),
        Action::Unprotect { .. } => "Take the password off".into(),
        Action::Watermark { text } if text.is_empty() => "Watermark".into(),
        Action::Watermark { text } => format!("Watermark “{text}”"),
        Action::RemoveBg => "Remove the background".into(),
        Action::BlurFaces => "Blur faces".into(),
        Action::Upscale { scale } => format!("Enlarge {scale}×"),
        Action::Ocr { to } => if to == "clipboard" { "Copy the text in the picture" } else { "Text in the picture into a file" }.into(),
        Action::QrRead => "Read the QR code".into(),
        Action::Vectorize => "Trace to SVG".into(),
        Action::Palette => "Copy the colours".into(),
        Action::IconSet { web } => if *web { "Make favicons" } else { "Make an app icon" }.into(),
        Action::Zip => "Zip".into(),
        Action::Extract => "Extract".into(),
        Action::Hashes { algo } => format!("Copy the {} checksum", algo.to_uppercase()),
        Action::Encrypt { .. } => "Encrypt".into(),
        Action::Decrypt { .. } => "Decrypt".into(),
        Action::CopyPath => "Copy the path".into(),
        Action::CopyText => "Copy the text".into(),
        Action::Strings => "Extract strings".into(),
        _ => "Run".into(),
    }
}
