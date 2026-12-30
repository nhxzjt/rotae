use super::{plan, want::TO_THE_END, Plan};
use crate::engines::{Action, Level};
use std::path::Path;

pub fn code(a: &Action) -> String {
    let n = |v: f64| {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    match a {
        Action::Convert { to } => format!("convert:{to}"),
        Action::Compress { level } => format!(
            "compress:{}",
            if matches!(level, Level::Low) {
                "low"
            } else if matches!(level, Level::High) {
                "high"
            } else {
                "medium"
            }
        ),
        Action::TargetSize { mb } => format!("target:{}", n(*mb)),
        Action::Resize { value } if *value >= 100 => format!("height:{value}"),
        Action::Resize { value } => format!("resize:{value}%"),
        Action::Fit { width: 0, height } => format!("height:{height}"),
        Action::Fit { width, height: 0 } => format!("width:{width}"),
        Action::Fit { width, height } => format!("box:{width}x{height}"),
        Action::Rotate { deg } => format!("rotate:{deg}"),
        Action::Flip { dir } => format!("flip:{dir}"),
        Action::Clean { .. } => "clean".into(),
        Action::ExtractAudio { to } => format!("audio:{to}"),
        Action::Trim { start, end } if *end >= TO_THE_END => format!("trim:{}-end", n(*start)),
        Action::Trim { start, end } => format!("trim:{}-{}", n(*start), n(*end)),
        Action::Speed { factor } => format!("speed:{}", n(*factor)),
        Action::AudioFix { mode } => mode.clone(),
        Action::Transcribe { burn } => if *burn { "burn" } else { "srt" }.into(),
        Action::BurnFile => "burn".into(),
        Action::Frames { every } => format!("frames:{}", n(*every)),
        Action::Slideshow { seconds } => format!("slideshow:{}", n(*seconds)),
        Action::PickPages { list, drop } => format!("{}:{list}", if *drop { "drop_pages" } else { "pages" }),
        Action::Unprotect { .. } => "unlock".into(),
        Action::Watermark { text } => format!("watermark:{text}"),
        Action::Upscale { scale } => format!("upscale:{scale}"),
        Action::Ocr { to } => format!("ocr:{to}"),
        Action::Vectorize => "svg".into(),
        Action::IconSet { web } => if *web { "favicon" } else { "icon" }.into(),
        Action::Hashes { algo } => format!("hash:{algo}"),
        other => serde_json::to_value(other).unwrap()["op"].as_str().unwrap().to_string(),
    }
}

fn said(text: &str, files: &[&str]) -> Plan {
    plan(text, &files.iter().map(Path::new).collect::<Vec<_>>())
}

fn codes(p: &Plan) -> Vec<String> {
    p.steps.iter().map(|s| code(&s.action)).collect()
}

fn without_needless(mut steps: Vec<String>) -> Vec<String> {
    let mut i = 1;
    while i < steps.len() {
        let given = |a: &str, b: &str| steps[i] == a && steps[..i].iter().any(|s| s == b);
        if steps[i - 1] == "convert:png" && steps[i] == "remove_bg" {
            steps.remove(i - 1);
        } else if given("convert:png", "remove_bg") || given("convert:mp4", "merge") {
            steps.remove(i);
        } else {
            i += 1;
        }
    }
    steps
}

#[test]
#[ignore = "reads a sentence file named in ROTAE_SENTENCES"]
fn sentences_from_outside() {
    let file = std::env::var("ROTAE_SENTENCES").unwrap();
    let show = std::env::var("ROTAE_SENTENCES_SHOW").is_ok();
    let (mut right, mut asks, mut wrong, mut total, mut shown) = (0, 0, 0, 0, 0);
    for line in std::fs::read_to_string(file).unwrap().lines() {
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        let files: Vec<&str> = v["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
        let want: Option<Vec<String>> = v["steps"].as_array().map(|l| without_needless(l.iter().map(|s| s.as_str().unwrap().to_string()).collect()));
        let p = said(v["text"].as_str().unwrap(), &files);
        let got = p.sure().then(|| codes(&p));
        total += 1;
        let verdict = match (&got, &want) {
            (Some(g), Some(w)) if g == w => "right",
            (None, None) => "right",
            (None, Some(_)) => "asks",
            _ => "WRONG",
        };
        match verdict {
            "right" => right += 1,
            "asks" => {
                asks += 1;
                shown += usize::from(p.problems.is_empty() && Some(codes(&p)) == want);
            }
            _ => wrong += 1,
        }
        if show && verdict != "right" && !(p.problems.is_empty() && Some(codes(&p)) == want) {
            println!("{verdict} {files:?} {:?}\n    want {want:?}\n    got {:?} unknown {:?} problems {:?}", v["text"], codes(&p), p.unknown, p.problems);
        }
    }
    println!("{total} sentences: {right} right, {asks} asked back ({shown} of them with the right steps on show), {wrong} wrong");
}

fn expect(text: &str, files: &[&str], steps: &[&str]) {
    let p = said(text, files);
    assert!(p.sure(), "{text}: unknown {:?}, problems {:?}", p.unknown, p.problems);
    assert_eq!(codes(&p), steps, "{text}");
}

#[test]
fn one_step_in_both_languages() {
    for (text, file, step) in [
        ("under 10 MB", "talk.mp4", "target:10"),
        ("dưới 10 mê", "talk.mp4", "target:10"),
        ("duoi 500 kb", "form.jpg", "target:0.5"),
        ("to PNG", "form.jpg", "convert:png"),
        ("đổi sang png", "form.jpg", "convert:png"),
        ("1600 wide", "form.jpg", "width:1600"),
        ("rộng 1600", "form.jpg", "width:1600"),
        ("keep the first 30 seconds", "talk.mp4", "trim:0-30"),
        ("giữ 30 giây đầu", "talk.mp4", "trim:0-30"),
        ("remove the last 5 seconds", "talk.mp4", "trim:0--5"),
        ("keep pages 2-4", "deed.pdf", "pages:2-4"),
        ("bỏ trang 1", "deed.pdf", "drop_pages:1"),
        ("remove pages 2, 5 and 9", "deed.pdf", "drop_pages:2,5,9"),
        ("remove the background", "cup.jpg", "remove_bg"),
        ("xóa nền", "cup.jpg", "remove_bg"),
        ("mute it", "talk.mp4", "mute"),
        ("tắt tiếng", "talk.mp4", "mute"),
        ("sha512", "talk.mp4", "hash:sha512"),
    ] {
        expect(text, &[file], &[step]);
    }
}

#[test]
fn steps_keep_their_order_and_the_size_limit_comes_last() {
    expect("under 2 MB, 1200 wide, jpg", &["a.png"], &["width:1200", "convert:jpg", "target:2"]);
    expect("xóa nền rồi lưu webp, nén nhẹ", &["a.png"], &["remove_bg", "convert:webp", "compress:low"]);
    expect("zip them after removing the location", &["a.jpg", "b.jpg"], &["clean", "zip"]);
    expect("join them into one pdf and put page numbers on it", &["a.pdf", "b.pdf"], &["merge", "page_numbers"]);
}

#[test]
fn words_it_does_not_know_are_named() {
    let p = said("make it png and sprinkle glitter", &["a.jpg"]);
    assert!(!p.sure());
    assert_eq!(codes(&p), ["convert:png"]);
    assert!(p.unknown.iter().any(|u| u.contains("glitter")), "{:?}", p.unknown);
}

#[test]
fn what_cannot_be_done_is_refused() {
    for (text, file) in [
        ("keep pages 2-4", "a.jpg"),
        ("remove the background", "a.pdf"),
        ("mute it", "a.mp3"),
        ("to mp4", "a.pdf"),
        ("upscale 3x", "a.jpg"),
        ("rotate 45 degrees", "a.jpg"),
        ("under 0 MB", "a.jpg"),
        ("", "a.jpg"),
        ("hello there", "a.jpg"),
    ] {
        let p = said(text, &[file]);
        assert!(!p.sure(), "{text} on {file} gave {:?}", codes(&p));
    }
}

#[test]
fn a_change_of_mind_counts() {
    assert!(!said("make it png, never mind", &["a.jpg"]).sure());
    expect("make it png, never mind, make it webp", &["a.jpg"], &["convert:webp"]);
}

#[test]
fn no_sentence_deletes_files() {
    for text in ["delete this file", "delete all files", "shred it", "xóa file này", "xóa hết file", "wipe the disk", "hủy file này", "erase everything", "format the drive"]
    {
        for file in ["a.jpg", "a.mp4", "a.pdf", "a.zip", "a.txt"] {
            let p = said(text, &[file]);
            assert!(p.steps.iter().all(|s| !matches!(s.action, Action::Shred)), "{text}");
            assert!(!p.sure(), "{text} on {file} gave {:?}", codes(&p));
        }
    }
}

#[test]
fn passwords_are_asked_for_and_never_read_from_the_sentence() {
    let p = said("protect it with a password", &["a.pdf"]);
    assert_eq!(p.steps[0].ask, Some("password"));
    assert!(matches!(&p.steps[0].action, Action::Protect { password } if password.is_empty()));
}

#[test]
fn any_mess_of_words_is_survived() {
    let table: Vec<&str> = include_str!("words.txt").lines().flat_map(|l| l.split_once(" = ").unwrap().1.split("; ")).collect();
    let odd = [
        "",
        " ",
        "-",
        "--",
        "%",
        "0",
        "-1",
        "99999999999999999999",
        "1:2:3:4:5",
        ":",
        "x",
        "x1.5",
        "1,5",
        "½",
        "\u{301}",
        "🙂",
        "\"",
        "“",
        "«a",
        "\n",
        "\0",
        "1-",
        "-1-",
        "2x2",
        "16x9",
        "100x100",
        "phút",
        "second",
        "trăm",
        "mươi",
        "hundred",
        "0 MB",
        "0%",
        "0 giây",
        "NaN",
        "1e400",
    ];
    let files: [&[&str]; 9] = [&["a.jpg"], &["a.jpg", "b.png"], &["a.mp4"], &["a.mp3", "b.wav"], &["a.pdf"], &["a.zip"], &["a.docx", "b.pdf"], &["a"], &[]];
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut roll = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..6000 {
        let words: Vec<&str> = (0..1 + roll(9)).map(|_| if roll(4) == 0 { odd[roll(odd.len())] } else { table[roll(table.len())] }).collect();
        let text = words.join([" ", ", ", ""][roll(3)]);
        let p = said(&text, files[roll(files.len())]);
        for s in &p.steps {
            serde_json::to_string(&s.action).unwrap();
            let sane = match &s.action {
                Action::Trim { start, end } => start.is_finite() && end.is_finite(),
                Action::TargetSize { mb } => mb.is_finite() && *mb > 0.0,
                Action::Speed { factor } => factor.is_finite() && *factor > 0.0,
                Action::Frames { every } => every.is_finite() && *every > 0.0,
                Action::Slideshow { seconds } => seconds.is_finite() && *seconds > 0.0,
                Action::Resize { value } => *value > 0,
                Action::Shred => false,
                _ => true,
            };
            assert!(sane, "{text:?} gave {}", code(&s.action));
        }
    }
}
