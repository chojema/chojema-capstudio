//! SubRip (.srt) subtitles: parsing into timed cues and writing cues back.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Cue {
    /// Milliseconds from the start of the timeline.
    pub start: u64,
    pub end: u64,
    pub text: String,
}

pub const MAX_CUES: usize = 2000;
const MAX_TEXT: usize = 500;

fn timestamp(text: &str) -> Option<u64> {
    let (clock, millis) = text.trim().split_once([',', '.'])?;
    let mut parts = clock.split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || millis.len() > 3 {
        return None;
    }
    let field = |value: &str| value.parse::<u64>().ok();
    let (h, m, s) = (field(h)?, field(m)?, field(s)?);
    if m >= 60 || s >= 60 {
        return None;
    }
    let millis = field(millis)? * 10_u64.pow(3 - millis.len() as u32);
    Some(((h * 60 + m) * 60 + s) * 1000 + millis)
}

fn clock(ms: u64) -> String {
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Cues of an SRT document; blocks without a valid time line are skipped. Basic tags are removed.
pub fn parse(document: &str) -> Vec<Cue> {
    let document = document.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    for block in document.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(str::trim_end).filter(|line| !line.trim().is_empty()).collect();
        let Some(at) = lines.iter().position(|line| line.contains("-->")) else { continue };
        let (from, to) = lines[at].split_once("-->").unwrap();
        // Positioning hints such as "X1:..." may follow the end time.
        let to = to.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (timestamp(from), timestamp(to)) else { continue };
        let text: String = lines[at + 1..].join("\n");
        let text = strip_tags(&text);
        if end <= start || text.trim().is_empty() {
            continue;
        }
        cues.push(Cue { start, end, text: text.chars().take(MAX_TEXT).collect() });
        if cues.len() == MAX_CUES {
            break;
        }
    }
    cues.sort_by_key(|cue| cue.start);
    cues
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for character in text.chars() {
        match character {
            '<' => tag = true,
            '>' if tag => tag = false,
            '{' if !tag => tag = true,
            '}' if tag => tag = false,
            _ if !tag => out.push(character),
            _ => {}
        }
    }
    out
}

pub fn format(cues: &[Cue]) -> String {
    cues.iter()
        .filter(|cue| cue.end > cue.start && !cue.text.trim().is_empty())
        .enumerate()
        .map(|(index, cue)| format!("{}\r\n{} --> {}\r\n{}\r\n", index + 1, clock(cue.start), clock(cue.end), cue.text.trim().replace('\n', "\r\n")))
        .collect::<Vec<_>>()
        .join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_writes_srt() {
        let document = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hello</i>\r\nworld\r\n\r\n2\r\n00:00:03.2 --> 00:00:04,000 X1:10\r\n{\\an8}둘째\r\n\r\nbad\r\n00:00:05,000 --> 00:00:04,000\r\nskipped\r\n\r\n3\r\n00:01:00,000 --> 00:01:01,000\r\n\r\n";
        let cues = parse(document);
        assert_eq!(cues, vec![
            Cue { start: 1000, end: 2500, text: "Hello\nworld".into() },
            Cue { start: 3200, end: 4000, text: "둘째".into() },
        ]);
        let written = format(&cues);
        assert_eq!(written, "1\r\n00:00:01,000 --> 00:00:02,500\r\nHello\r\nworld\r\n\r\n2\r\n00:00:03,200 --> 00:00:04,000\r\n둘째\r\n");
        assert_eq!(parse(&written), cues);
        assert_eq!(timestamp("01:02:03,4"), Some(3_723_400));
        assert_eq!(timestamp("00:61:00,000"), None);
        assert_eq!(clock(3_723_004), "01:02:03,004");
    }
}
