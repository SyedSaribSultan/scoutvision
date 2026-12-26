//! Reads the lines mpv shows now, in the notation of ASS subtitles, into the contract's cues.
//! mpv turns every kind of text subtitles into that notation.

use scoutvision_core::{Cue, CueBody, TextRun};

/// `lines` is mpv's `sub-text/ass-full`, `styles` its `sub-ass-extradata`. `shift` is added to every time.
pub fn read(lines: &str, styles: &str, shift: f64) -> Vec<Cue> {
    let mut cues: Vec<Cue> = lines.lines().filter_map(|line| cue(line, styles, shift)).collect();
    // The same line drawn twice, once as its own shadow, is one line here.
    let mut seen = vec![];
    cues.retain(|cue| {
        let text = plain(&cue.body);
        let is_new = !text.trim().is_empty() && !seen.contains(&text);
        seen.push(text);
        is_new
    });
    cues
}

fn plain(body: &CueBody) -> String {
    match body {
        CueBody::Text { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
        CueBody::Picture { .. } => String::new(),
    }
}

/// "Dialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,Hello". Only the text may hold commas.
fn cue(line: &str, styles: &str, shift: f64) -> Option<Cue> {
    let mut parts = line.strip_prefix("Dialogue:")?.trim_start().splitn(10, ',');
    let _layer = parts.next()?;
    let (start, end) = (time(parts.next()?)?, time(parts.next()?)?);
    let style = Style::named(parts.next()?, styles);
    let (runs, align) = text(parts.nth(5)?, style);
    // The same line keeps its number, so the page leaves it alone while others come and go.
    let id = (start * 1000.0).round() as i64 * 1000 + (line.bytes().map(i64::from).sum::<i64>() % 1000);
    Some(Cue { id, start: start + shift, end: end + shift, body: CueBody::Text { runs, align } })
}

/// "0:00:01.50"
fn time(text: &str) -> Option<f64> {
    text.trim().split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?))
}

#[derive(Clone, PartialEq, Debug)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
    color: Option<String>,
    align: u8,
}

impl Style {
    const PLAIN: Style = Style { bold: false, italic: false, underline: false, color: None, align: 2 };

    /// Of a style the lean and the place are kept. Its colour and weight belong to the whole film and give
    /// way to the interface's own look. Those written into a line are kept, because they mean something there.
    fn named(name: &str, styles: &str) -> Style {
        let section = styles.lines().skip_while(|line| !line.trim_start().starts_with("[V4"));
        let mut names = vec![];
        for line in section {
            if let Some(format) = line.strip_prefix("Format:") {
                names = format.split(',').map(str::trim).collect();
            } else if let Some(values) = line.strip_prefix("Style:") {
                let values: Vec<_> = values.split(',').map(str::trim).collect();
                let get = |key: &str| names.iter().position(|name| *name == key).and_then(|at| values.get(at)).copied();
                if get("Name") == Some(name) {
                    return Style {
                        italic: get("Italic").is_some_and(|value| value != "0"),
                        align: get("Alignment").and_then(|value| value.parse().ok()).filter(|n| (1..=9).contains(n)).unwrap_or(2),
                        ..Self::PLAIN
                    };
                }
            }
        }
        Self::PLAIN
    }
}

fn text(source: &str, style: Style) -> (Vec<TextRun>, u8) {
    let mut now = style.clone();
    let mut runs: Vec<TextRun> = vec![];
    let mut drawing = false;
    let mut push = |text: &str, now: &Style| {
        let text = text.replace("\\N", "\n").replace("\\n", "\n").replace("\\h", "\u{a0}");
        if text.is_empty() {
            return;
        }
        match runs.last_mut() {
            Some(last) if (last.bold, last.italic, last.underline, &last.color) == (now.bold, now.italic, now.underline, &now.color) => last.text += &text,
            _ => runs.push(TextRun { text, bold: now.bold, italic: now.italic, underline: now.underline, color: now.color.clone() }),
        }
    };
    let mut rest = source;
    while !rest.is_empty() {
        let Some(open) = rest.find('{') else {
            if !drawing { push(rest, &now) }
            break;
        };
        if !drawing { push(&rest[..open], &now) }
        let Some(close) = rest[open..].find('}').map(|at| open + at) else {
            if !drawing { push(&rest[open..], &now) }
            break;
        };
        for tag in rest[open + 1..close].split('\\').skip(1) {
            apply(tag.trim(), &mut now, &style, &mut drawing);
        }
        rest = &rest[close + 1..];
    }
    let align = now.align;
    if let Some(last) = runs.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    (runs, align)
}

fn apply(tag: &str, now: &mut Style, style: &Style, drawing: &mut bool) {
    let number = |text: &str| text.parse::<i32>().ok();
    let color = |text: &str| {
        // Written blue, green, red.
        let digits = text.trim_matches(|c: char| !c.is_ascii_hexdigit());
        let value = u32::from_str_radix(digits, 16).ok()?;
        Some(format!("#{:02X}{:02X}{:02X}", value & 0xff, value >> 8 & 0xff, value >> 16 & 0xff))
    };
    if let Some(at) = tag.strip_prefix("an") {
        now.align = number(at).filter(|at| (1..=9).contains(at)).map_or(now.align, |at| at as u8);
    } else if let Some(c) = tag.strip_prefix("1c").or(tag.strip_prefix('c').filter(|rest| !rest.starts_with("lip"))) {
        now.color = color(c);
    } else if let Some(on) = tag.strip_prefix('i').filter(|on| on.is_empty() || number(on).is_some()) {
        now.italic = number(on).map_or(style.italic, |on| on != 0);
    } else if let Some(on) = tag.strip_prefix('u').filter(|on| on.is_empty() || number(on).is_some()) {
        now.underline = number(on).is_some_and(|on| on != 0);
    } else if let Some(on) = tag.strip_prefix('b').filter(|on| on.is_empty() || number(on).is_some()) {
        now.bold = number(on).is_some_and(|on| on == 1 || on >= 600);
    } else if let Some(on) = tag.strip_prefix('p').and_then(number) {
        *drawing = on != 0;
    } else if tag.starts_with('r') {
        *now = Style { align: now.align, ..style.clone() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: &str = "[Script Info]\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, Bold, Italic, Alignment\nStyle: Default,Arial,16,&Hffffff,0,0,2\nStyle: Thought,Arial,16,&Hffffff,0,1,8\n";

    fn one(line: &str) -> (f64, f64, Vec<TextRun>, u8) {
        let mut cues = read(line, STYLES, 0.0);
        assert_eq!(cues.len(), 1, "{line}");
        let Cue { start, end, body, .. } = cues.remove(0);
        let CueBody::Text { runs, align } = body else { panic!() };
        (start, end, runs, align)
    }

    #[test]
    fn a_line_with_commas() {
        let (start, end, runs, align) = one("Dialogue: 0,1:02:03.50,1:02:05.00,Default,,0,0,0,,Well, yes,\\Nno");
        assert_eq!((start, end, align), (3723.5, 3725.0, 2));
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "Well, yes,\nno");
    }

    #[test]
    fn styles_in_the_line() {
        let (.., runs, align) = one("Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\an8}{\\i1}Line{\\i0} {\\c&H0080ff&}5{\\c}!");
        assert_eq!(align, 8);
        let texts: Vec<_> = runs.iter().map(|run| (run.text.as_str(), run.italic, run.color.as_deref())).collect();
        assert_eq!(texts, [("Line", true, None), (" ", false, None), ("5", false, Some("#FF8000")), ("!", false, None)]);
    }

    #[test]
    fn a_named_style() {
        let (.., runs, align) = one("Dialogue: 0,0:00:01.00,0:00:02.00,Thought,,0,0,0,,Hm");
        assert!(runs[0].italic && align == 8);
    }

    #[test]
    fn drawings_shadows_and_nothing() {
        let lines = "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\p1}m 0 0 l 1 1{\\p0}\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hi\nDialogue: 1,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\blur2}Hi";
        assert_eq!(read(lines, "", 0.0).len(), 1);
        assert!(read("", "", 0.0).is_empty());
    }

    #[test]
    fn a_delay_moves_the_times_and_not_the_number() {
        let line = "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hi";
        let (now, late) = (read(line, "", 0.0).remove(0), read(line, "", 1.5).remove(0));
        assert_eq!((late.start, late.end, late.id), (2.5, 3.5, now.id));
    }
}
