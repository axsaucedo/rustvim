//! Characters, screen columns and positions in one line of text.

/// As a wanted column it means the end of every line, as a column of a mark the end of a whole line.
pub(crate) const MAX: usize = i32::MAX as usize;

/// The first of the characters that stand for a single byte from 128 on, which spells a key in a register. A String holds no such byte.
pub(crate) const KEY_BYTE: char = '\u{10ff80}';

/// A line from 1 and a byte offset in it. Line 0 means that a mark is not set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Pos {
    pub line: usize,
    pub col: usize,
}

/// Marks that belong to the character before them.
pub(crate) fn combining(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36f | 0x483..=0x489 | 0x591..=0x5bd | 0x610..=0x61a | 0x64b..=0x65f | 0x1ab0..=0x1aff
        | 0x1dc0..=0x1dff | 0x200d | 0x20d0..=0x20ff | 0x3099..=0x309a | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f | 0x1f3fb..=0x1f3ff)
}

fn wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x115f | 0x231a..=0x231b | 0x23e9..=0x23ec | 0x25fd..=0x25fe | 0x2614..=0x2615 | 0x2648..=0x2653
        | 0x26a1 | 0x26aa..=0x26ab | 0x26bd..=0x26be | 0x26c4..=0x26c5 | 0x26ce | 0x26d4 | 0x26ea | 0x26f2..=0x26f5 | 0x26fa
        | 0x26fd | 0x2705 | 0x270a..=0x270b | 0x2728 | 0x274c | 0x274e | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27b0
        | 0x2b1b..=0x2b1c | 0x2b50 | 0x2b55 | 0x2e80..=0x303e | 0x3041..=0x4dbf | 0x4e00..=0xa4cf | 0xa960..=0xa97f
        | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f004 | 0x1f0cf | 0x1f18e
        | 0x1f191..=0x1f19a | 0x1f200..=0x1f64f | 0x1f680..=0x1f6ff | 0x1f7e0..=0x1f7eb | 0x1f90c..=0x1f9ff
        | 0x1fa70..=0x1faff | 0x20000..=0x3fffd)
}

/// The first character at a byte offset, NUL at the end of the line.
pub(crate) fn char_at(s: &str, i: usize) -> char {
    s.get(i..).and_then(|s| s.chars().next()).unwrap_or('\0')
}

/// How many bytes the character at i has, its combining marks included. 0 at the end of the line.
pub(crate) fn len_at(s: &str, i: usize) -> usize {
    let rest = s.get(i..).unwrap_or("");
    let end = rest.char_indices().skip(1).find(|(_, c)| !combining(*c));
    end.map_or(rest.len(), |(n, _)| n)
}

/// Where the character that holds byte i starts.
pub(crate) fn head(s: &str, i: usize) -> usize {
    if i >= s.len() {
        return s.len();
    }
    s[..s.ceil_char_boundary(i + 1)]
        .char_indices()
        .rev()
        .find(|(n, c)| *n == 0 || !combining(*c))
        .map_or(0, |(n, _)| n)
}

/// Where the character before i starts.
pub(crate) fn before(s: &str, i: usize) -> usize {
    if i == 0 { 0 } else { head(s, i - 1) }
}

/// How many screen columns a character takes when it starts at the given one.
pub(crate) fn width(tab: usize, c: char, column: usize) -> usize {
    match c {
        '\t' => tab - column % tab,
        c if (c as u32) < 32 || c as u32 == 127 => 2,
        c if (0x80..0xa0).contains(&(c as u32)) || c >= KEY_BYTE => 4,
        c if wide(c) => 2,
        _ => 1,
    }
}

/// The first screen column of the character at byte i, and the first one behind it.
pub(crate) fn columns(tab: usize, s: &str, i: usize) -> (usize, usize) {
    let (mut at, mut column) = (0, 0);
    while at < s.len() {
        let w = width(tab, char_at(s, at), column);
        let next = at + len_at(s, at);
        if i < next {
            return (column, column + w);
        }
        (at, column) = (next, column + w);
    }
    (column, column)
}

/// Each character of a line, its combining marks included: its byte offset, its first screen column and how many columns it takes.
pub(crate) fn cells(tab: usize, line: &str) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    let (mut at, mut column) = (0, 0);
    std::iter::from_fn(move || {
        let cell = (
            at,
            column,
            width(tab, line.get(at..)?.chars().next()?, column),
        );
        at += len_at(line, at);
        column += cell.2;
        Some(cell)
    })
}

/// The byte offset of the character that covers a screen column. Behind the end it is the last character, or the end itself.
pub(crate) fn at_column(tab: usize, s: &str, want: usize, past_end: bool) -> usize {
    let (mut at, mut column) = (0, 0);
    while want < MAX && at < s.len() {
        column += width(tab, char_at(s, at), column);
        if column > want {
            return at;
        }
        at += len_at(s, at);
    }
    if past_end {
        s.len()
    } else {
        before(s, s.len())
    }
}

pub(crate) fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// The length of the blanks a line starts with.
pub(crate) fn indent_len(s: &str) -> usize {
    s.len() - s.trim_start_matches(is_blank).len()
}

/// Letters, digits and _, as iskeyword has it for one-byte characters.
pub(crate) fn is_word(c: char) -> bool {
    class(c) >= 2
}

/// Characters of one class make a word: 0 for blanks, 1 for punctuation, 2 for letters, and one for each script without blanks.
pub(crate) fn class(c: char) -> u32 {
    let code = c as u32;
    match if c >= KEY_BYTE { code & 0xff } else { code } {
        0
        | 0x09
        | 0x20
        | 0xa0
        | 0x1680
        | 0x2000..=0x200b
        | 0x2028..=0x2029
        | 0x202f
        | 0x205f
        | 0x3000 => 0,
        n @ 0..=0xff
            if c.is_ascii_alphanumeric()
                || c == '_'
                || matches!(n, 0xaa | 0xb5 | 0xba)
                || n >= 0xc0 =>
        {
            2
        }
        0..=0xff => 1,
        0x2070..=0x207f => 0x2070,
        0x2080..=0x2094 => 0x2080,
        0x2800..=0x28ff => 0x2800,
        0x3040..=0x309f => 0x3040,
        0x30a0..=0x30ff => 0x30a0,
        0x3300..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x2fa1f => 0x4e00,
        0xac00..=0xd7a3 => 0xac00,
        0x1f000..=0x1faff => 3,
        0x37e
        | 0x387
        | 0x55a..=0x55f
        | 0x589
        | 0x5be
        | 0x5c0
        | 0x5c3
        | 0x5f3..=0x5f4
        | 0x60c
        | 0x61b
        | 0x61f
        | 0x66a..=0x66d
        | 0x6d4
        | 0x964..=0x965
        | 0x970
        | 0x200c..=0x2027
        | 0x202a..=0x202e
        | 0x2030..=0x205e
        | 0x2060..=0x2998
        | 0x29d8..=0x29db
        | 0x29fc..=0x29fd
        | 0x2e00..=0x2e7f
        | 0x3001..=0x3020
        | 0x3030
        | 0x303d
        | 0xfd3e..=0xfd3f
        | 0xfe30..=0xfe6b
        | 0xff00..=0xff0f
        | 0xff1a..=0xff20
        | 0xff3b..=0xff40
        | 0xff5b..=0xff65
        | 0x1d000..=0x1d24f => 1,
        _ => 2,
    }
}

/// Blanks as wide as the given number of columns, with as many tabs as fit, or with none.
pub(crate) fn blanks(tab: usize, spaces: bool, columns: usize) -> String {
    let tabs = if spaces { 0 } else { columns / tab };
    "\t".repeat(tabs) + &" ".repeat(columns - tabs * tab)
}

/// What starts a comment, in the order of the default of 'comments', as flags and text. b wants a blank behind it, n may repeat, and m and e
/// are the middle and the end of a comment over several lines.
const COMMENTS: [(&str, &str); 10] = [
    ("", "/*"),
    ("mb", "*"),
    ("e", "*/"),
    ("", "//"),
    ("b", "#"),
    ("", "%"),
    ("", "XCOMM"),
    ("n", ">"),
    ("b", "-"),
    ("b", "\u{2022}"),
];

/// The first kind of comment that starts here.
fn comment(rest: &str, only_nested: bool) -> Option<(&'static str, &'static str)> {
    COMMENTS.into_iter().find(|(flags, lead)| {
        (!only_nested || *flags == "n")
            && rest.strip_prefix(lead).is_some_and(|after| {
                !flags.contains('b') || after.is_empty() || after.starts_with(is_blank)
            })
    })
}

/// Whether a line leaves a comment open: the last comment in it, wherever that starts, is not an end.
fn opens_comment(s: &str) -> bool {
    let start = |i: usize| {
        comment(&s[i..], false).filter(|(flags, _)| !flags.contains('m') || indent_len(s) == i)
    };
    s.char_indices()
        .rev()
        .find_map(|(i, _)| start(i))
        .is_some_and(|(flags, _)| flags != "e")
}

/// How many bytes a join takes off the start of a line that goes on with the comment of the line before.
fn comment_lead(s: &str, with_blanks: bool) -> usize {
    let blank = |i: usize| i + indent_len(&s[i..]);
    let (mut at, mut end, mut nested) = (blank(0), 0, false);
    while at < s.len() {
        let Some((flags, lead)) = comment(&s[at..], nested) else {
            break;
        };
        // The end of a comment stays.
        if flags == "e" {
            return 0;
        }
        end = at + lead.len();
        at = blank(end);
        if with_blanks {
            end = at;
        }
        nested = true;
        if flags != "n" {
            break;
        }
    }
    end
}

/// The start of each line that a join drops, given the lines. A comment that goes on loses its mark.
pub(crate) fn comment_leads(lines: &[String], with_blanks: bool) -> Vec<usize> {
    let mut in_comment = false;
    lines
        .iter()
        .map(|line| {
            let lead = if in_comment {
                comment_lead(line, with_blanks)
            } else {
                0
            };
            in_comment = opens_comment(line);
            lead
        })
        .collect()
}
