//! Minimal RTF to plain text converter, enough for ProPresenter slide text.

const CP1252_HIGH: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn cp1252(b: u8) -> char {
    match b {
        0x80..=0x9f => CP1252_HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

#[derive(Clone, Copy)]
struct State {
    skip: bool,
    uc: usize,
}

fn is_skipped_destination(word: &str) -> bool {
    matches!(
        word,
        "fonttbl"
            | "colortbl"
            | "expandedcolortbl"
            | "stylesheet"
            | "info"
            | "pict"
            | "header"
            | "footer"
            | "listtable"
            | "listoverridetable"
            | "generator"
            | "latentstyles"
            | "themedata"
            | "datastore"
    )
}

pub fn to_text(rtf: &[u8]) -> String {
    let mut out = String::new();
    let mut cur = State { skip: false, uc: 1 };
    let mut stack: Vec<State> = Vec::new();
    let mut skip_chars = 0usize;
    let n = rtf.len();
    let mut i = 0usize;

    while i < n {
        let c = rtf[i];
        match c {
            b'{' => {
                stack.push(cur);
                i += 1;
                if rtf.get(i) == Some(&b'\\') && rtf.get(i + 1) == Some(&b'*') {
                    cur.skip = true;
                }
            }
            b'}' => {
                cur = stack.pop().unwrap_or(State { skip: false, uc: 1 });
                i += 1;
            }
            b'\r' | b'\n' => i += 1,
            b'\\' => {
                i += 1;
                let Some(&d) = rtf.get(i) else { break };
                match d {
                    b'\\' | b'{' | b'}' => {
                        if !cur.skip && skip_chars == 0 {
                            out.push(d as char);
                        }
                        i += 1;
                    }
                    b'\r' | b'\n' => {
                        if !cur.skip {
                            out.push('\n');
                        }
                        i += 1;
                    }
                    b'\'' => {
                        let hex = rtf.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
                        if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                            if skip_chars > 0 {
                                skip_chars -= 1;
                            } else if !cur.skip {
                                out.push(cp1252(v));
                            }
                            i += 3;
                        } else {
                            i += 1;
                        }
                    }
                    b'~' => {
                        if !cur.skip {
                            out.push(' ');
                        }
                        i += 1;
                    }
                    b'_' | b'-' | b'|' | b':' | b'*' => i += 1,
                    b if b.is_ascii_alphabetic() => {
                        let start = i;
                        while i < n && rtf[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let word = std::str::from_utf8(&rtf[start..i]).unwrap_or("");
                        let mut param: Option<i32> = None;
                        let pstart = i;
                        if i < n && (rtf[i] == b'-' || rtf[i].is_ascii_digit()) {
                            i += 1;
                            while i < n && rtf[i].is_ascii_digit() {
                                i += 1;
                            }
                            param = std::str::from_utf8(&rtf[pstart..i]).ok().and_then(|s| s.parse().ok());
                        }
                        if i < n && rtf[i] == b' ' {
                            i += 1;
                        }
                        if is_skipped_destination(word) {
                            cur.skip = true;
                            continue;
                        }
                        if cur.skip {
                            continue;
                        }
                        match word {
                            "par" | "line" | "sect" | "page" => out.push('\n'),
                            "tab" => out.push('\t'),
                            "emdash" => out.push('—'),
                            "endash" => out.push('–'),
                            "lquote" => out.push('‘'),
                            "rquote" => out.push('’'),
                            "ldblquote" => out.push('“'),
                            "rdblquote" => out.push('”'),
                            "bullet" => out.push('•'),
                            "emspace" | "enspace" => out.push(' '),
                            "uc" => cur.uc = param.unwrap_or(1).max(0) as usize,
                            "u" => {
                                if let Some(p) = param {
                                    let code = if p < 0 { (p + 65536) as u32 } else { p as u32 };
                                    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                                    skip_chars = cur.uc;
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => i += 1,
                }
            }
            _ => {
                if skip_chars > 0 {
                    skip_chars -= 1;
                } else if !cur.skip {
                    if c < 0x80 {
                        out.push(c as char);
                    } else {
                        out.push(cp1252(c));
                    }
                }
                i += 1;
            }
        }
    }
    tidy(&out)
}

fn tidy(s: &str) -> String {
    let mut lines: Vec<&str> = s.split('\n').map(|l| l.trim_end()).collect();
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let mut out = String::new();
    let mut blank = false;
    for l in lines {
        if l.trim().is_empty() {
            if !blank {
                out.push('\n');
            }
            blank = true;
        } else {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(l.trim_start());
            blank = false;
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tables_and_formatting() {
        let r = b"{\\rtf1\\ansi\\ansicpg1252\\cocoartf2867\n{\\fonttbl\\f0\\fswiss\\fcharset0 Helvetica-Bold;}\n{\\colortbl;\\red255\\green255\\blue255;}\n{\\*\\expandedcolortbl;;\\cssrgb\\c100000\\c100000\\c100000;}\n\\deftab1680\n\\pard\\pardeftab1680\\pardirnatural\\qc\\partightenfactor0\n\n\\f0\\b\\fs200 \\cf2 Bless the Lord, O my soul, O my soul\\\nWorship His holy name}";
        assert_eq!(to_text(r), "Bless the Lord, O my soul, O my soul\nWorship His holy name");
    }

    #[test]
    fn decodes_escapes() {
        assert_eq!(to_text(b"{\\rtf1\\ansi caf\\'e9 \\u8217? s\\'93x\\'94 \\{ok\\}}"), "café ’ s“x” {ok}");
    }

    #[test]
    fn unicode_fallback_is_skipped() {
        assert_eq!(to_text(b"{\\rtf1 a\\u269\\'e8b}"), "ačb");
    }
}
