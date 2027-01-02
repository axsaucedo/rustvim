//! Patterns: reading one, and finding it in the lines of a text. A backtracking matcher that remembers where it failed.

use crate::fold_case;
use crate::text::{Pos, before, char_at, class, combining, is_blank, len_at};
use std::cell::Cell as Flag;
use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};

/// How many nodes a pattern may have, since a count on a group copies the group.
const MOST_NODES: usize = 20_000;
/// How deep groups may be in each other.
const MOST_DEEP: usize = 50;
/// What one step costs, and one place to come back to, in the units of the budget for a key.
const STEP: usize = 3;
/// What the walk behind a match may cost that looks for circles.
const CIRCLES: usize = 2_000 * STEP;
/// The starts and ends of the match and of nine groups are kept, and behind them what a walk has to know of its way: where a \ze in a look
/// ahead was, and where that look ahead began,
const GROUPS: usize = 20;
const ENDED: usize = 20;
const LOOKED: usize = 21;
/// where a place was tested last in this round, and in the whole pattern,
const TESTED: usize = 22;
const PASSED: usize = 23;
/// where this round began, and how many began there, which is kept as a line.
const BEGAN: usize = 24;
const ROUNDS: usize = 25;
const KEPT: usize = ROUNDS + 1;

#[derive(Clone, Debug)]
enum Item {
    Range(char, char),
    Named(&'static str),
}

/// What one character must be.
#[derive(Clone, Debug)]
enum Kind {
    /// A character, with the marks that belong to it if the pattern has any
    Literal(String),
    Any,
    /// Only a line end will do.
    Nothing,
    /// The letter of \s, \D and the like
    Class(char),
    Set(bool, Vec<Item>),
}

#[derive(Clone, Debug)]
struct Cell {
    kind: Kind,
    /// Whether a line end will do too.
    line_end: bool,
}

/// A step of the matcher. Jumps count from where they stand, so that a group can be copied.
#[derive(Clone, Debug)]
enum Node {
    One(Cell),
    /// One character several times
    Many {
        cell: Cell,
        least: usize,
        most: usize,
        greedy: bool,
    },
    LineStart,
    LineEnd,
    WordStart,
    WordEnd,
    /// Keeps the place, for the ends of groups and of the match.
    Save(usize),
    /// The text of a group again
    Same(usize),
    /// Goes on in the first place, and in the second if that fails.
    Split(isize, isize),
    Jump(isize),
    /// The start of a round that can match nothing, and whether the loop has no last round. It fails where it was before, which ends a loop, and the groups of the empty round count.
    Round(bool),
    /// Looks ahead with the nodes up to the Found at that distance. False if they must not match.
    Look(bool, usize),
    Found,
}

pub(crate) struct Pattern {
    nodes: Vec<Node>,
    /// What \c and \C say.
    ignore_case: Option<bool>,
    /// A group that is matched again makes a failure depend on more than the place.
    has_same: bool,
    /// A round of a loop can match nothing, so a fork may have to be passed twice at 1 place.
    has_empty: bool,
    /// It tests a place and has more than 1 way.
    has_ways: bool,
    /// Such a loop can run in circles in Neovim, as there is a test of the place too.
    may_circle: bool,
    /// It did, so Neovim says E363, and goes on with its other matcher.
    circles: Flag<bool>,
}

pub(crate) struct Match {
    pub start: Pos,
    pub end: Pos,
    /// The groups from 1 to 9
    pub groups: Vec<Option<(Pos, Pos)>>,
}

/// The budget is used up.
pub(crate) struct TooLong;

// --- reading a pattern ---

/// A character of the pattern and whether it means something special there.
type Token = (char, bool);

/// How much is special without a backslash, from \V to \v.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Magic {
    None,
    Little,
    Normal,
    Very,
}

struct Reader<'a> {
    text: Vec<char>,
    at: usize,
    magic: Magic,
    /// Where ^ is special and * is not.
    at_start: bool,
    was_at_start: bool,
    last: Option<Token>,
    before_last: Option<Token>,
    now: Option<Option<Token>>,
    ignore_case: Option<bool>,
    groups: usize,
    closed: Vec<usize>,
    has_same: bool,
    has_empty: bool,
    /// What ~ stands for.
    replacement: Option<&'a str>,
}

type Nodes = Result<Vec<Node>, String>;

fn unsupported(item: &str) -> String {
    format!("The pattern item {item} is not supported")
}

impl Pattern {
    pub fn new(text: &str, replacement: Option<&str>) -> Result<Pattern, String> {
        let mut r = Reader {
            text: text.chars().collect(),
            at: 0,
            magic: Magic::Normal,
            at_start: true,
            was_at_start: false,
            last: None,
            before_last: None,
            now: None,
            ignore_case: None,
            groups: 0,
            closed: Vec::new(),
            has_same: false,
            has_empty: false,
            replacement,
        };
        let mut nodes = r.alternatives(0)?;
        if r.peek().is_some() {
            return Err("Unmatched ) in the pattern".into());
        }
        nodes.push(Node::Found);
        Ok(Pattern {
            circles: Flag::new(false),
            has_ways: nodes.iter().any(is_test)
                && nodes.iter().any(|n| matches!(n, Node::Split(..))),
            may_circle: r.has_empty && nodes.iter().any(is_test),
            nodes,
            ignore_case: r.ignore_case,
            has_same: r.has_same,
            has_empty: r.has_empty,
        })
    }
}

/// Whether nodes can match without a character. What is there again can, since its group can be empty.
fn can_be_empty(nodes: &[Node]) -> bool {
    let mut seen = vec![false; nodes.len() + 1];
    let mut todo = vec![0];
    while let Some(at) = todo.pop() {
        if at >= nodes.len() {
            return true;
        }
        if std::mem::replace(&mut seen[at], true) {
            continue;
        }
        match &nodes[at] {
            Node::One(_) | Node::Many { least: 1.., .. } => {}
            Node::Split(a, b) => todo.extend([a, b].map(|by| at.wrapping_add_signed(*by))),
            Node::Jump(by) => todo.push(at.wrapping_add_signed(*by)),
            Node::Look(_, len) => todo.push(at + 1 + len),
            _ => todo.push(at + 1),
        }
    }
    false
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<Token> {
        if self.now.is_none() {
            self.now = Some(self.read(self.at, false));
        }
        self.now?
    }

    /// Which characters are special depends on \v and its kind, on a backslash and on what stands around them.
    fn read(&mut self, at: usize, after_backslash: bool) -> Option<Token> {
        let c = *self.text.get(at)?;
        let last = self.last;
        let after = |all: &str| last.is_some_and(|(c, special)| special && all.contains(c));
        let special = match c {
            '.' | '[' | '~' => self.magic >= Magic::Normal,
            '(' | ')' | '{' | '%' | '+' | '=' | '?' | '@' | '&' | '|' | '<' | '>' => {
                self.magic == Magic::Very
            }
            '*' => {
                self.magic >= Magic::Normal
                    && !self.at_start
                    && !(self.was_at_start && after("^"))
                    && (after_backslash || !after("(&|"))
            }
            '^' => {
                let special = self.magic >= Magic::Little
                    && (self.at_start
                        || self.magic == Magic::Very
                        || after("(|&n")
                        || (last.is_some_and(|(c, _)| c == '(')
                            && self.before_last == Some(('%', true))));
                if special {
                    (self.at_start, self.was_at_start) = (true, false);
                }
                special
            }
            '$' => self.magic >= Magic::Little && self.ends_branch(at + 1),
            '\\' => {
                let Some(next) = self.text.get(at + 1).copied() else {
                    return Some(('\\', false));
                };
                if "%&()*+.123456789<=>?@ACDFHIKLMOPSUVWXZ[_acdfhiklmnopsuvwxz{|~".contains(next) {
                    (self.was_at_start, self.at_start) = (self.at_start, false);
                    let (c, special) = self.read(at + 1, true)?;
                    return Some((c, !special));
                }
                return Some(match next {
                    'r' => ('\r', false),
                    't' => ('\t', false),
                    'e' => ('\x1b', false),
                    'b' => ('b', true),
                    '$' | '^' => (next, self.magic == Magic::None),
                    _ => (next, false),
                });
            }
            _ => false,
        };
        Some((c, special))
    }

    fn ends_branch(&self, mut at: usize) -> bool {
        let mut very = self.magic == Magic::Very;
        if very {
            return true;
        }
        let get = |i: usize| self.text.get(i).copied().unwrap_or('\0');
        while get(at) == '\\' && "cCmMvVZ".contains(get(at + 1)) {
            match get(at + 1) {
                'v' => very = true,
                'm' | 'M' | 'V' => very = false,
                _ => {}
            }
            at += 2;
        }
        at >= self.text.len()
            || (get(at) == '\\' && "|&)n".contains(get(at + 1)))
            || (very && "|&)".contains(get(at)))
    }

    fn skip(&mut self) {
        let two = self.text.get(self.at) == Some(&'\\') && self.at + 1 < self.text.len();
        self.at += if two { 2 } else { 1 };
        (self.was_at_start, self.at_start) = (self.at_start, false);
        (self.before_last, self.last) = (self.last, self.now.take().flatten());
    }

    /// \c, \v and their kind do not count as what stands in front.
    fn skip_setting(&mut self) {
        let keep = (self.was_at_start, self.last, self.before_last);
        self.skip();
        (self.at_start, self.last, self.before_last) = keep;
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.peek();
        self.skip();
        token
    }

    /// A character as it stands, behind an item that has more to it.
    fn raw(&mut self) -> Option<char> {
        let c = self.text.get(self.at).copied();
        self.at += 1;
        self.now = None;
        c
    }

    fn number(&mut self) -> Option<usize> {
        let mut n = None;
        while let Some(d) = self.text.get(self.at).and_then(|c| c.to_digit(10)) {
            n = Some(
                n.unwrap_or(0usize)
                    .saturating_mul(10)
                    .saturating_add(d as usize),
            );
            self.at += 1;
        }
        n
    }

    fn alternatives(&mut self, deep: usize) -> Nodes {
        let first = self.branch(deep)?;
        if self.peek() != Some(('|', true)) {
            return Ok(first);
        }
        let mut branches = vec![first];
        while self.peek() == Some(('|', true)) {
            self.skip();
            branches.push(self.branch(deep)?);
        }
        let mut all: Vec<Node> = Vec::new();
        for mut nodes in branches.into_iter().rev() {
            if !all.is_empty() {
                nodes.push(Node::Jump(all.len() as isize + 1));
                nodes.insert(0, Node::Split(1, nodes.len() as isize + 1));
            } else if nodes.is_empty() {
                nodes.push(Node::Jump(1));
            }
            nodes.append(&mut all);
            all = nodes;
        }
        Ok(all)
    }

    fn branch(&mut self, deep: usize) -> Nodes {
        let mut all = Vec::new();
        loop {
            match self.peek() {
                None | Some(('|' | ')', true)) => return Ok(all),
                Some(('&', true)) => return Err(unsupported("\\&")),
                Some(('Z', true)) => return Err(unsupported("\\Z")),
                // With both, \c counts.
                Some(('c', true)) => self.ignore_case = Some(true),
                Some(('C', true)) => {
                    self.ignore_case.get_or_insert(false);
                }
                Some(('v', true)) => self.magic = Magic::Very,
                Some(('m', true)) => self.magic = Magic::Normal,
                Some(('M', true)) => self.magic = Magic::Little,
                Some(('V', true)) => self.magic = Magic::None,
                _ => {
                    let atom = self.atom(deep)?;
                    all.extend(self.repeated(atom)?);
                    if all.len() > MOST_NODES {
                        return Err("The pattern is too long".into());
                    }
                    continue;
                }
            }
            self.skip_setting();
        }
    }

    /// Reads how often an atom comes, and what \@ says about it.
    fn repeated(&mut self, atom: Vec<Node>) -> Nodes {
        let (mut least, mut most, mut greedy) = (0, usize::MAX, true);
        match self.peek() {
            Some(('*', true)) => self.skip(),
            Some(('+', true)) => {
                self.skip();
                least = 1;
            }
            Some(('=' | '?', true)) => {
                self.skip();
                most = 1;
            }
            Some(('{', true)) => {
                self.skip();
                let minus = self.text.get(self.at) == Some(&'-');
                self.at += usize::from(minus);
                let first = self.number();
                least = first.unwrap_or(0);
                if self.text.get(self.at) == Some(&',') {
                    self.at += 1;
                    most = self.number().unwrap_or(usize::MAX);
                } else if first.is_some() {
                    most = least;
                }
                self.at += usize::from(self.text.get(self.at) == Some(&'\\'));
                if self.raw() != Some('}') {
                    return Err("Syntax error in \\{ of the pattern".into());
                }
                if least > most {
                    (least, most) = (most, least);
                }
                greedy = !minus;
            }
            Some(('@', true)) => {
                self.skip();
                self.number();
                let ahead = match self.raw() {
                    Some('=') => true,
                    Some('!') => false,
                    Some('>') => return Err(unsupported("\\@>")),
                    Some('<') => return Err(unsupported("\\@<=, which looks behind,")),
                    _ => return Err("Invalid character after \\@ in the pattern".into()),
                };
                self.check_single()?;
                let mut all = vec![Node::Look(ahead, atom.len() + 1)];
                all.extend(atom);
                all.push(Node::Found);
                return Ok(all);
            }
            _ => return Ok(atom),
        }
        self.check_single()?;
        if let [Node::One(cell)] = &atom[..] {
            return Ok(vec![Node::Many {
                cell: cell.clone(),
                least,
                most,
                greedy,
            }]);
        }
        let copies = if most == usize::MAX {
            least.saturating_add(1)
        } else {
            most
        };
        if (atom.len() + 3).saturating_mul(copies) > MOST_NODES {
            return Err("The pattern is too long".into());
        }
        let split = |on: usize, out: usize| {
            if greedy {
                Node::Split(on as isize, out as isize)
            } else {
                Node::Split(out as isize, on as isize)
            }
        };
        let mut all = Vec::new();
        for _ in 0..least {
            all.extend(atom.iter().cloned());
        }
        let empty = can_be_empty(&atom);
        self.has_empty |= empty;
        let mut round = vec![Node::Round(most == usize::MAX); usize::from(empty)];
        round.extend(atom);
        let one = round.len() + 1;
        if most == usize::MAX {
            all.push(split(1, one + 1));
            all.extend(round);
            all.push(Node::Jump(-(one as isize)));
        } else {
            for left in (1..=most - least).rev() {
                all.push(split(1, one * left));
                all.extend(round.iter().cloned());
            }
        }
        Ok(all)
    }

    fn check_single(&mut self) -> Result<(), String> {
        match self.peek() {
            Some(('*' | '+' | '=' | '?' | '{' | '@', true)) => {
                Err("One count follows another in the pattern".into())
            }
            _ => Ok(()),
        }
    }

    fn atom(&mut self, deep: usize) -> Nodes {
        let one = |kind, line_end| Ok(vec![Node::One(Cell { kind, line_end })]);
        let Some((c, special)) = self.next() else {
            return Ok(Vec::new());
        };
        if !special {
            return self.literal(c);
        }
        match c {
            '^' => Ok(vec![Node::LineStart]),
            '$' => Ok(vec![Node::LineEnd]),
            '<' => Ok(vec![Node::WordStart]),
            '>' => Ok(vec![Node::WordEnd]),
            'n' => one(Kind::Nothing, true),
            '.' => one(Kind::Any, false),
            '[' => match self.set(false)? {
                Some(set) => Ok(vec![Node::One(set)]),
                None => self.literal(c),
            },
            '_' => match self.next() {
                Some(('^', _)) => Ok(vec![Node::LineStart]),
                Some(('$', _)) => Ok(vec![Node::LineEnd]),
                Some(('.', _)) => one(Kind::Any, true),
                Some(('[', _)) => match self.set(true)? {
                    Some(set) => Ok(vec![Node::One(set)]),
                    None => Err("Missing ] in the pattern".into()),
                },
                Some((c, _)) if "sSdDwWaAlLuUxXoOhHkK".contains(c) => one(Kind::Class(c), true),
                Some((c @ ('i' | 'I' | 'f' | 'F' | 'p' | 'P'), _)) => {
                    Err(unsupported(&format!("\\_{c}")))
                }
                _ => Err("Invalid use of \\_ in the pattern".into()),
            },
            _ if "sSdDwWaAlLuUxXoOhHkK".contains(c) => one(Kind::Class(c), false),
            '(' => {
                self.groups += 1;
                let n = self.groups;
                if n > 9 {
                    return Err("Too many groups in the pattern".into());
                }
                let mut all = vec![Node::Save(2 * n)];
                all.extend(self.group(deep)?);
                all.push(Node::Save(2 * n + 1));
                self.closed.push(n);
                Ok(all)
            }
            '%' => match self.next() {
                Some(('(', _)) => self.group(deep),
                Some((c, _)) => Err(unsupported(&format!("\\%{c}"))),
                None => Err("Invalid character after \\% in the pattern".into()),
            },
            '1'..='9' => {
                let n = c as usize - '0' as usize;
                if !self.closed.contains(&n) {
                    return Err("Illegal back reference in the pattern".into());
                }
                self.has_same = true;
                Ok(vec![Node::Same(n)])
            }
            'z' => match self.next() {
                Some(('s', _)) => Ok(vec![Node::Save(0)]),
                Some(('e', _)) => Ok(vec![Node::Save(1)]),
                _ => Err("Invalid character after \\z in the pattern".into()),
            },
            '~' => {
                let Some(text) = self.replacement else {
                    return Err("No previous substitute string".into());
                };
                let cell = |c: char| {
                    Node::One(Cell {
                        kind: Kind::Literal(c.into()),
                        line_end: false,
                    })
                };
                Ok(text.chars().map(cell).collect())
            }
            'i' | 'I' | 'f' | 'F' | 'p' | 'P' | 'b' => Err(unsupported(&format!("\\{c}"))),
            '*' | '+' | '=' | '?' | '{' | '@' => Err(format!("{c} follows nothing in the pattern")),
            _ => self.literal(c),
        }
    }

    fn group(&mut self, deep: usize) -> Nodes {
        if deep == MOST_DEEP {
            return Err("Too many groups in each other in the pattern".into());
        }
        let nodes = self.alternatives(deep + 1)?;
        if self.next() != Some((')', true)) {
            return Err("Unmatched ( in the pattern".into());
        }
        Ok(nodes)
    }

    fn literal(&mut self, c: char) -> Nodes {
        let mut text = String::from(c);
        while let Some(mark) = self.text.get(self.at).filter(|c| combining(**c)) {
            text.push(*mark);
            self.at += 1;
        }
        self.now = None;
        Ok(vec![Node::One(Cell {
            kind: Kind::Literal(text),
            line_end: false,
        })])
    }

    /// Reads what stands behind a [. None if no ] ends it, which makes the [ a plain character.
    fn set(&mut self, mut line_end: bool) -> Result<Option<Cell>, String> {
        let Some(end) = set_end(&self.text, self.at) else {
            return Ok(None);
        };
        let mut items = Vec::new();
        let negated = self.text[self.at] == '^';
        self.at += usize::from(negated);
        // The character that a - behind it makes the start of a range.
        let mut from: Option<char> = None;
        let mut in_range = false;
        while self.at < end {
            let c = self.text[self.at];
            if c == '['
                && let Some((name, len)) = class_name(&self.text, self.at)
            {
                if name.is_empty() {
                    return Err(unsupported("[=a=] or [.a.]"));
                }
                items.push(Item::Named(name));
                self.at += len;
                (from, in_range) = (None, false);
                continue;
            }
            self.at += 1;
            if c == '-' && from.is_some() && !in_range && self.at < end {
                in_range = true;
                continue;
            }
            let mut c = c;
            let next = self.text[self.at];
            if c == '\\' && "]^-n\\etrbdoxuU".contains(next) {
                self.at += 1;
                c = match next {
                    'n' => {
                        line_end |= !negated;
                        from = None;
                        continue;
                    }
                    'e' => '\x1b',
                    't' => '\t',
                    'r' => '\r',
                    'b' => '\x08',
                    'd' | 'o' | 'x' | 'u' | 'U' => match self.code(next) {
                        Some(c) => c,
                        None => {
                            self.at -= 1;
                            '\\'
                        }
                    },
                    c => c,
                };
            }
            match from.filter(|_| in_range) {
                Some(first) if first > c => {
                    return Err("Reverse range in a set of the pattern".into());
                }
                Some(first) => {
                    items.push(Item::Range(first, c));
                    (from, in_range) = (None, false);
                }
                None => {
                    items.push(Item::Range(c, c));
                    from = Some(c);
                }
            }
        }
        self.at = end + 1;
        self.now = None;
        Ok(Some(Cell {
            kind: Kind::Set(negated, items),
            line_end,
        }))
    }

    /// The character that \d123 and its kind stand for in a set.
    fn code(&mut self, how: char) -> Option<char> {
        let (base, most) = match how {
            'd' => (10, 10),
            'o' => (8, 4),
            'x' => (16, 2),
            'u' => (16, 4),
            _ => (16, 8),
        };
        let digits: Vec<u32> = self.text[self.at..]
            .iter()
            .map_while(|c| c.to_digit(base))
            .take(most)
            .collect();
        if digits.is_empty() {
            return None;
        }
        self.at += digits.len();
        let value = digits
            .iter()
            .fold(0u32, |n, d| n.saturating_mul(base).saturating_add(*d));
        Some(char::from_u32(value).unwrap_or('\u{fffd}'))
    }
}

/// Where the ] of a set is.
fn set_end(text: &[char], mut at: usize) -> Option<usize> {
    let get = |i: usize| text.get(i).copied();
    at += usize::from(get(at) == Some('^'));
    at += usize::from(matches!(get(at), Some(']' | '-')));
    loop {
        at += match get(at)? {
            ']' => return Some(at),
            '-' if get(at + 1) != Some(']') => 2,
            '\\' if get(at + 1).is_some_and(|c| "]^-n\\etrbdoxuU".contains(c)) => 2,
            '[' => class_name(text, at).map_or(1, |(_, len)| len),
            _ => 1,
        };
    }
}

/// The name in [:name:] and how long all of that is. The name is empty for [=a=] and [.a.].
fn class_name(text: &[char], at: usize) -> Option<(&'static str, usize)> {
    const NAMES: [&str; 18] = [
        "alnum",
        "alpha",
        "blank",
        "cntrl",
        "digit",
        "graph",
        "lower",
        "print",
        "punct",
        "space",
        "upper",
        "xdigit",
        "tab",
        "return",
        "backspace",
        "escape",
        "keyword",
        "ident",
    ];
    let kind = *text.get(at + 1)?;
    if matches!(kind, '=' | '.') {
        let rest = [*text.get(at + 3)?, *text.get(at + 4)?];
        return (rest == [kind, ']']).then_some(("", 5));
    }
    NAMES.into_iter().find_map(|name| {
        let whole = format!("[:{name}:]");
        let len = whole.chars().count();
        let here = text.get(at..at + len)?;
        here.iter()
            .copied()
            .eq(whole.chars())
            .then_some((name, len))
    })
}

/// How many bytes a set has in front of its ], given what stands behind the [.
pub(crate) fn set_len(text: &str) -> Option<usize> {
    let chars: Vec<char> = text.chars().collect();
    let end = set_end(&chars, 0)?;
    Some(chars[..end].iter().map(|c| c.len_utf8()).sum())
}

// --- matching ---

fn named(name: &str, c: char) -> bool {
    match name {
        "alnum" => c.is_ascii_alphanumeric(),
        "alpha" => c.is_ascii_alphabetic(),
        "blank" => is_blank(c),
        "cntrl" => c.is_ascii_control(),
        "digit" => c.is_ascii_digit(),
        "graph" => c.is_ascii_graphic(),
        "lower" => c.is_lowercase() && !matches!(c, 'ª' | 'º'),
        "print" => !c.is_control(),
        "punct" => c.is_ascii_punctuation(),
        "space" => c == ' ' || ('\t'..='\r').contains(&c),
        "upper" => c.is_uppercase(),
        "xdigit" => c.is_ascii_hexdigit(),
        "tab" => c == '\t',
        "return" => c == '\r',
        "backspace" => c == '\x08',
        "escape" => c == '\x1b',
        "ident" => c.is_ascii_alphanumeric() || c == '_' || ('À'..='ÿ').contains(&c),
        _ => class(c) >= 2,
    }
}

fn in_class(letter: char, c: char) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    match letter {
        'k' => return class(c) >= 2,
        'K' => return class(c) >= 2 && !c.is_ascii_digit(),
        _ => {}
    }
    let is = match letter.to_ascii_lowercase() {
        's' => is_blank(c),
        'd' => c.is_ascii_digit(),
        'w' => word(c),
        'h' => word(c) && !c.is_ascii_digit(),
        'a' => c.is_ascii_alphabetic(),
        'l' => c.is_ascii_lowercase(),
        'u' => c.is_ascii_uppercase(),
        'x' => c.is_ascii_hexdigit(),
        _ => ('0'..='7').contains(&c),
    };
    is != letter.is_ascii_uppercase()
}

fn same(a: char, b: char, ignore_case: bool) -> bool {
    a == b || (ignore_case && fold_case(a, 'u') == fold_case(b, 'u'))
}

/// A place to go back to when the matcher fails.
enum Later {
    Try(usize, Pos),
    /// A loop over one character may take one less, or one more, so many times.
    Less(usize, Pos, usize),
    More(usize, Pos, usize),
    /// A place that was kept has to be as it was.
    Keep(usize, Pos),
}

struct Run<'a> {
    pattern: &'a Pattern,
    lines: &'a [String],
    ignore_case: bool,
    steps: &'a mut usize,
    /// The places of the first match, while what comes before its end is walked only to see whether Neovim runs in circles there.
    first: Option<Vec<Pos>>,
    /// How many steps have to be left. That walk may take a part of them only.
    least: usize,
}

/// A hash for small numbers, several times as fast as the usual one, which also withstands an attack.
#[derive(Default)]
struct Quick(u64);

impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_usize(usize::from(*b));
        }
    }

    fn write_usize(&mut self, n: usize) {
        let mixed = (self.0 ^ n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = mixed ^ (mixed >> 32);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

type Set<T> = HashSet<T, BuildHasherDefault<Quick>>;

/// Nodes and places from where nothing was found, or where the matcher is on its way.
type Failed = Set<(usize, Pos)>;

/// What else a walk remembers in a pattern with empty rounds or tests.
#[derive(Default)]
struct Seen {
    /// Where rounds began, with the groups as they were.
    rounds: Set<(usize, Pos, Vec<Pos>)>,
    /// Rounds that began 1 character behind another one, without a test.
    clean: Set<(usize, Pos)>,
    /// What ways without a test get to.
    plain: Set<(usize, Pos, [Pos; 11])>,
}

fn is_test(node: &Node) -> bool {
    matches!(
        node,
        Node::LineStart | Node::LineEnd | Node::WordStart | Node::WordEnd | Node::Look(..)
    )
}

/// Where the match and its groups start, and where \ze ended it.
fn starts(kept: &[Pos]) -> [Pos; 11] {
    std::array::from_fn(|n| kept[if n == 10 { 1 } else { 2 * n }])
}

impl Run<'_> {
    /// The nodes that the ways which are left get to from a place without a character and without a test.
    fn find_plain(&mut self, later: &[Later], kept: &[Pos], p: Pos, found: &mut Option<Box<Seen>>) {
        let is_here = |way: &&Later| matches!(way, Later::Try(_, place) if *place == p);
        let last = later.iter().rev().find(|w| !matches!(w, Later::Keep(..)));
        if last.filter(is_here).is_none() {
            return;
        }
        let nodes = &self.pattern.nodes;
        let mut old = kept.to_vec();
        for way in later.iter().rev() {
            *self.steps = self.steps.saturating_sub(1);
            let first = match way {
                Later::Keep(slot, place) => {
                    old[*slot] = *place;
                    continue;
                }
                Later::Try(..) if old[PASSED] == p => continue,
                Later::Try(node, place) if *place == p => *node,
                _ => break,
            };
            let mut todo = vec![(first, starts(&old))];
            while let Some((at, mut starts)) = todo.pop() {
                *self.steps = self.steps.saturating_sub(2 * STEP);
                if *self.steps < self.least {
                    return;
                }
                let plain = &mut found.get_or_insert_default().plain;
                if !plain.insert((at, p, starts)) {
                    continue;
                }
                match &nodes[at] {
                    Node::Split(a, b) => {
                        todo.extend([b, a].map(|by| (at.wrapping_add_signed(*by), starts)));
                    }
                    Node::Jump(by) => todo.push((at.wrapping_add_signed(*by), starts)),
                    Node::Round(_) | Node::Many { least: 0, .. } => todo.push((at + 1, starts)),
                    Node::Save(slot) => {
                        match slot {
                            1 => starts[10] = p,
                            _ if slot % 2 == 0 => starts[slot / 2] = p,
                            _ => {}
                        }
                        todo.push((at + 1, starts));
                    }
                    _ => {}
                }
            }
        }
    }

    /// Behind the last line there is one more place, which a line end at the end of the text leads to.
    fn line(&self, p: Pos) -> &str {
        self.lines.get(p.line - 1).map_or("", |l| l)
    }

    /// The place behind a character, if it is the right one.
    fn step(&self, cell: &Cell, p: Pos) -> Option<Pos> {
        let line = self.line(p);
        if p.col >= line.len() {
            let next = Pos {
                line: p.line + 1,
                col: 0,
            };
            return (cell.line_end && p.line <= self.lines.len()).then_some(next);
        }
        let c = char_at(line, p.col);
        let mut len = len_at(line, p.col);
        let ignore = self.ignore_case;
        let fits = match &cell.kind {
            Kind::Nothing => false,
            Kind::Any => true,
            Kind::Class(letter) => in_class(*letter, c),
            Kind::Set(negated, items) => {
                let (low, high) = (fold_case(c, 'u'), fold_case(c, 'U'));
                let is = items.iter().any(|i| match i {
                    Item::Range(a, b) => {
                        let has = |c: char| (*a..=*b).contains(&c);
                        has(c) || (ignore && (has(low) || has(high)))
                    }
                    Item::Named(name) => named(name, c),
                });
                is != *negated
            }
            Kind::Literal(text) => {
                let first = char_at(text, 0);
                let marks = &text[first.len_utf8()..];
                let here = &line[p.col + c.len_utf8()..p.col + len];
                if combining(first) {
                    // Marks alone match any character that has them.
                    here == text
                } else if marks.is_empty() {
                    len = c.len_utf8();
                    same(first, c, ignore)
                } else {
                    same(first, c, ignore) && here == marks
                }
            }
        };
        fits.then_some(Pos {
            col: p.col + len,
            ..p
        })
    }

    fn step_back(&self, p: Pos) -> Pos {
        if p.col > 0 {
            let col = before(self.line(p), p.col);
            return Pos { col, ..p };
        }
        let line = p.line - 1;
        let col = self.lines[line - 1].len();
        Pos { line, col }
    }

    /// The place behind the text of a group, if that is here again.
    fn step_same(&self, from: Pos, to: Pos, mut p: Pos, used: &mut usize) -> Option<Pos> {
        for line in from.line..=to.line {
            let text = self.line(Pos { line, col: 0 });
            let start = if line == from.line { from.col } else { 0 };
            let end = if line == to.line { to.col } else { text.len() };
            let mut here = self.line(p)[p.col..].chars();
            for c in text.get(start..end)?.chars() {
                *used += 1;
                let other = here.next().filter(|o| same(c, *o, self.ignore_case))?;
                p.col += other.len_utf8();
            }
            if line < to.line {
                *used += STEP;
                // The line end of the last line is not there a second time.
                if p.col < self.line(p).len() || p.line >= self.lines.len() {
                    return None;
                }
                p = Pos {
                    line: p.line + 1,
                    col: 0,
                };
            }
        }
        Some(p)
    }

    /// Whether a place is behind the first match, where only what comes before its end still matters.
    fn is_behind(&self, p: Pos) -> bool {
        let first = self.first.as_ref();
        first.is_some_and(|m| p > m[1] || self.pattern.circles.get())
    }

    /// Whether the nodes from one on match from a place on. The kept places are those of the match then.
    fn run(
        &mut self,
        mut at: usize,
        mut p: Pos,
        kept: &mut [Pos],
        failed: &mut Failed,
    ) -> Result<bool, TooLong> {
        let pattern = self.pattern;
        let mut later: Vec<Later> = Vec::new();
        // Most patterns need none of it, so it is made when it is needed.
        let mut seen: Option<Box<Seen>> = None;
        let has_ways = pattern.has_ways;
        let visits_once = pattern.has_empty && !pattern.has_same;
        loop {
            if *self.steps < self.least {
                if self.first.is_some() {
                    return Ok(false);
                }
                *self.steps = 0;
                return Err(TooLong);
            }
            *self.steps -= STEP;
            let go = |on: bool| on.then_some((at + 1, p));
            let yields = has_ways
                && seen
                    .as_ref()
                    .is_some_and(|s| kept[PASSED] == p && s.plain.contains(&(at, p, starts(kept))));
            let next = match &pattern.nodes[at] {
                _ if has_ways && self.is_behind(p) => None,
                // A way through a test gives way to a later one that gets to the same node here without, as in Neovim.
                Node::Many { least: 0, .. } if yields => go(true),
                _ if yields => None,
                // A loop comes to a test only once at a place.
                node if visits_once && is_test(node) && !failed.insert((at, p)) => None,
                Node::Found
                    if at + 1 == pattern.nodes.len()
                        && p.col > 0
                        && combining(char_at(self.line(p), p.col)) =>
                {
                    // A match does not end between a character and its marks.
                    None
                }
                Node::Found if at + 1 < pattern.nodes.len() => return Ok(true),
                Node::Found => {
                    // A \ze in a look ahead counts if no character was taken behind that.
                    if kept[ENDED].line > 0 && kept[LOOKED] == p {
                        kept[1] = kept[ENDED];
                    } else if kept[1].line == 0 {
                        kept[1] = p;
                    }
                    if !pattern.looks_for_circles() {
                        return Ok(true);
                    }
                    if self.first.is_none() {
                        self.first = Some(kept.to_vec());
                        self.least = self.steps.saturating_sub(CIRCLES).max(2 * STEP);
                    }
                    None
                }
                Node::LineStart => go(p.col == 0),
                Node::LineEnd => go(p.col >= self.line(p).len()),
                Node::WordStart | Node::WordEnd => {
                    let line = self.line(p);
                    let left = if p.col == 0 {
                        0
                    } else {
                        class(char_at(line, before(line, p.col)))
                    };
                    let right = class(char_at(line, p.col));
                    let word = if matches!(pattern.nodes[at], Node::WordStart) {
                        right
                    } else {
                        left
                    };
                    go(word >= 2 && left != right)
                }
                Node::One(cell) => self
                    .step(cell, p)
                    .filter(|_| !visits_once || failed.insert((at, p)))
                    .map(|p| (at + 1, p)),
                Node::Many {
                    cell,
                    least,
                    most,
                    greedy,
                } => {
                    // Whatever ends a run of characters was tried from the character before too.
                    let known = !pattern.has_same && *greedy && *most == usize::MAX && {
                        p.line <= self.lines.len() && p > (Pos { line: 1, col: 0 }) && {
                            let left = self.step_back(p);
                            failed.contains(&(at, left)) && self.step(cell, left) == Some(p)
                        }
                    };
                    let mut end = p;
                    let mut count = 0;
                    let enough = if *greedy { *most } else { *least };
                    while !known && count < enough {
                        let Some(next) = self.step(cell, end) else {
                            break;
                        };
                        end = next;
                        count += 1;
                        *self.steps = self.steps.saturating_sub(1);
                    }
                    if known || count < *least || (!pattern.has_same && !failed.insert((at, p))) {
                        // No character is taken twice, but a loop may pass here with none.
                        (pattern.has_empty && *least == 0).then_some((at + 1, p))
                    } else {
                        if *greedy && count > *least {
                            later.push(Later::Less(at + 1, end, count - least));
                        } else if !*greedy && most > least {
                            later.push(Later::More(at, end, most - least));
                        }
                        Some((at + 1, end))
                    }
                }
                Node::Save(slot) => {
                    later.push(Later::Keep(*slot, kept[*slot]));
                    kept[*slot] = p;
                    go(true)
                }
                Node::Same(n) => match (kept[2 * n], kept[2 * n + 1]) {
                    (from, to) if from.line > 0 && to.line > 0 => {
                        // A long group costs as much as it has characters.
                        let mut used = 0;
                        let next = self.step_same(from, to, p, &mut used);
                        *self.steps = self.steps.saturating_sub(used);
                        next.map(|p| (at + 1, p))
                    }
                    _ => go(true),
                },
                Node::Split(first, second) => {
                    // An empty round may pass a fork once more, as its groups differ then. A fork in front of a round leaves that to the round.
                    let rounds = if kept[BEGAN] == p {
                        kept[ROUNDS].line
                    } else {
                        0
                    };
                    let way = at + rounds * pattern.nodes.len();
                    if pattern.has_same
                        || matches!(pattern.nodes[at + 1], Node::Round(_))
                        || failed.insert((way, p))
                    {
                        later.push(Later::Try(at.wrapping_add_signed(*second), p));
                        Some((at.wrapping_add_signed(*first), p))
                    } else {
                        None
                    }
                }
                Node::Jump(by) => Some((at.wrapping_add_signed(*by), p)),
                Node::Round(endless) => {
                    let mut new = failed.insert((at, p));
                    if *endless && pattern.looks_for_circles() {
                        let line = self.line(p);
                        // Neovim runs in circles if a round took a character here without a test, and a test leads to the same round now.
                        if p.col > 0 && kept[BEGAN] == self.step_back(p) && kept[TESTED].line == 0 {
                            seen.get_or_insert_default().clean.insert((at, p));
                        }
                        if !new && p.col < line.len() {
                            let col = p.col + len_at(line, p.col);
                            // One that got here with nothing and without a test ends the loop before that.
                            if seen
                                .as_mut()
                                .is_some_and(|s| s.clean.remove(&(at, Pos { col, ..p })))
                                && kept[TESTED] == p
                            {
                                pattern.circles.set(true);
                            }
                        }
                    }
                    if pattern.has_same {
                        // The groups are copied, which costs more than a step.
                        *self.steps = self.steps.saturating_sub(GROUPS * STEP);
                        new = seen.get_or_insert_default().rounds.insert((
                            at,
                            p,
                            kept[..GROUPS].to_vec(),
                        ));
                    }
                    let before = if kept[BEGAN] == p {
                        kept[ROUNDS].line
                    } else {
                        0
                    };
                    let rounds = Pos {
                        line: before + 1,
                        col: 0,
                    };
                    for (slot, place) in [(TESTED, Pos::default()), (BEGAN, p), (ROUNDS, rounds)] {
                        later.push(Later::Keep(slot, kept[slot]));
                        kept[slot] = place;
                    }
                    go(new)
                }
                Node::Look(ahead, len) => {
                    let mut inside = kept.to_vec();
                    let end = std::mem::take(&mut inside[1]);
                    let found = self.run(at + 1, p, &mut inside, &mut Failed::default())?;
                    if found && *ahead {
                        if inside[1].line > 0 {
                            (inside[ENDED], inside[LOOKED]) = (inside[1], p);
                        }
                        inside[1] = end;
                        // A \zs in there does not move the start of the match.
                        for slot in 1..TESTED {
                            if kept[slot] != inside[slot] {
                                later.push(Later::Keep(slot, kept[slot]));
                                kept[slot] = inside[slot];
                            }
                        }
                    }
                    (found == *ahead).then_some((at + 1 + len, p))
                }
            };
            if let Some(next) = next {
                if has_ways && is_test(&pattern.nodes[at]) {
                    for slot in [TESTED, PASSED] {
                        later.push(Later::Keep(slot, kept[slot]));
                        kept[slot] = p;
                    }
                    self.find_plain(&later, kept, p, &mut seen);
                }
                (at, p) = next;
                continue;
            }
            loop {
                match later.pop() {
                    None => return Ok(false),
                    Some(Later::Keep(slot, old)) => {
                        kept[slot] = old;
                        continue;
                    }
                    Some(Later::Try(node, place)) => (at, p) = (node, place),
                    Some(Later::Less(node, place, left)) => {
                        (at, p) = (node, self.step_back(place));
                        if left > 1 {
                            later.push(Later::Less(node, p, left - 1));
                        }
                    }
                    Some(Later::More(node, place, left)) => {
                        let Node::Many { cell, .. } = &pattern.nodes[node] else {
                            continue;
                        };
                        let Some(next) = self.step(cell, place) else {
                            continue;
                        };
                        (at, p) = (node + 1, next);
                        if left > 1 {
                            later.push(Later::More(node, p, left - 1));
                        }
                    }
                }
                break;
            }
        }
    }
}

impl Pattern {
    /// Whether the memory that Neovim gives a pattern was not enough. It is an error there, and a search ends with it.
    pub fn is_full(&self) -> bool {
        self.circles.get()
    }

    fn looks_for_circles(&self) -> bool {
        self.may_circle && !self.circles.get()
    }

    /// Whether a line end can be a part of a match. As in the reference editor, one in a set does not count.
    pub fn crosses_lines(&self) -> bool {
        let crosses = |c: &Cell| c.line_end && !matches!(c.kind, Kind::Set(..));
        self.nodes
            .iter()
            .any(|n| matches!(n, Node::One(cell) | Node::Many { cell, .. } if crosses(cell)))
    }

    /// The first match that starts in a line, from a byte on. It may end in a later line.
    pub fn find(
        &self,
        lines: &[String],
        line: usize,
        from: usize,
        ignore_case: bool,
        steps: &mut usize,
    ) -> Result<Option<Match>, TooLong> {
        let mut run = Run {
            pattern: self,
            lines,
            ignore_case: self.ignore_case.unwrap_or(ignore_case),
            steps,
            first: None,
            least: 2 * STEP,
        };
        let text = lines.get(line - 1).map_or("", |l| l);
        let mut failed = Failed::default();
        let mut col = from;
        let mut kept = [Pos::default(); KEPT];
        while col <= text.len() {
            let start = Pos { line, col };
            if run
                .first
                .as_ref()
                .is_some_and(|m| start >= m[1] || self.circles.get())
            {
                break;
            }
            kept.fill(Pos::default());
            kept[0] = start;
            if run.run(0, start, &mut kept, &mut failed)? {
                run.first = Some(kept.to_vec());
                break;
            }
            col += len_at(text, col).max(1);
        }
        Ok(run.first.map(|kept| {
            let group = |n: usize| {
                Some((kept[2 * n], kept[2 * n + 1])).filter(|(a, b)| a.line > 0 && b.line > 0)
            };
            Match {
                start: kept[0],
                end: kept[1].max(kept[0]),
                groups: (1..10).map(group).collect(),
            }
        }))
    }
}
