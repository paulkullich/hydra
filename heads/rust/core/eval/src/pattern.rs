//! Whole-string matching over Unicode scalars. A Thompson machine visits
//! each instruction at most once per character, including nullable loops.
use super::{Fault, Limit, Machine, Result};
use std::{iter::Peekable, str::Chars};

enum Part {
    Class(Vec<(char, char)>, bool),
    Sequence(Vec<Part>),
    Choice(Vec<Part>),
    Repeat(Box<Part>, usize, Option<usize>),
}

struct Parser<'a>(Peekable<Chars<'a>>);
impl Parser<'_> {
    fn eat(&mut self, c: char) -> bool {
        self.0.next_if_eq(&c).is_some()
    }
    fn literal(&mut self) -> Result<char> {
        let c = self.0.next().ok_or(Fault::Type)?;
        if c != '\\' {
            return Ok(c);
        }
        match self.0.next().ok_or(Fault::Type)? {
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            c if !c.is_ascii_alphanumeric() => Ok(c),
            _ => Err(Fault::Unsupported("regex escape".into())),
        }
    }
    fn number(&mut self) -> Result<usize> {
        let mut n: Option<usize> = None;
        while let Some(c) = self.0.next_if(char::is_ascii_digit) {
            let value = n.unwrap_or(0) * 10 + (c as usize - '0' as usize);
            if value > 1024 {
                return Err(Fault::Limit);
            }
            n = Some(value);
        }
        n.ok_or(Fault::Type)
    }
    fn parse(&mut self, depth: usize) -> Result<Part> {
        if depth == 0 {
            return Err(Fault::Limit);
        }
        let mut choices = vec![];
        loop {
            let mut seq = vec![];
            while let Some(&c) = self.0.peek() {
                let part = match c {
                    ')' | '|' => break,
                    '(' => {
                        self.0.next();
                        if self.eat('?') {
                            return Err(Fault::Unsupported("regex group".into()));
                        }
                        let p = self.parse(depth - 1)?;
                        if !self.eat(')') {
                            return Err(Fault::Type);
                        }
                        p
                    }
                    '[' => {
                        self.0.next();
                        let neg = self.eat('^');
                        let mut ranges = vec![];
                        while ranges.is_empty() || !self.eat(']') {
                            let start = self.literal()?;
                            let end = if self.eat('-') {
                                if self.0.peek() == Some(&']') {
                                    ranges.push(('-', '-'));
                                    start
                                } else {
                                    self.literal()?
                                }
                            } else {
                                start
                            };
                            if start > end {
                                return Err(Fault::Type);
                            }
                            ranges.push((start, end));
                        }
                        Part::Class(ranges, neg)
                    }
                    '.' => {
                        self.0.next();
                        Part::Class(vec![('\n', '\n')], true)
                    }
                    '^' | '$' => return Err(Fault::Unsupported("regex assertion".into())),
                    '*' | '+' | '?' => return Err(Fault::Type),
                    _ => {
                        let c = self.literal()?;
                        Part::Class(vec![(c, c)], false)
                    }
                };
                let (min, max) = if self.eat('*') {
                    (0, None)
                } else if self.eat('+') {
                    (1, None)
                } else if self.eat('?') {
                    (0, Some(1))
                } else if self.eat('{') {
                    let min = self.number()?;
                    let max = if self.eat(',') {
                        if self.0.peek() == Some(&'}') {
                            None
                        } else {
                            Some(self.number()?)
                        }
                    } else {
                        Some(min)
                    };
                    if !self.eat('}') || max.is_some_and(|n| n < min) {
                        return Err(Fault::Type);
                    }
                    (min, max)
                } else {
                    seq.push(part);
                    continue;
                };
                seq.push(Part::Repeat(Box::new(part), min, max));
            }
            choices.push(Part::Sequence(seq));
            if !self.eat('|') {
                break;
            }
        }
        Ok(Part::Choice(choices))
    }
}

enum Op<'a> {
    Done,
    Split(usize, usize),
    Read(&'a [(char, char)], bool, usize),
}
fn emit<'a>(
    part: &'a Part,
    mut next: usize,
    ops: &mut Vec<Op<'a>>,
    remaining: &mut usize,
) -> Result<usize> {
    // Bound expansion work even for nested repetitions of empty groups.
    *remaining = remaining.checked_sub(1).ok_or(Fault::Limit)?;
    match part {
        Part::Class(ranges, neg) => {
            ops.push(Op::Read(ranges, *neg, next));
            next = ops.len() - 1;
        }
        Part::Sequence(parts) => {
            for p in parts.iter().rev() {
                next = emit(p, next, ops, remaining)?
            }
        }
        Part::Choice(parts) => {
            let end = next;
            next = emit(&parts[0], end, ops, remaining)?;
            for p in &parts[1..] {
                let alt = emit(p, end, ops, remaining)?;
                ops.push(Op::Split(next, alt));
                next = ops.len() - 1;
            }
        }
        Part::Repeat(p, min, max) => {
            if let Some(max) = max {
                for _ in *min..*max {
                    let start = emit(p, next, ops, remaining)?;
                    ops.push(Op::Split(start, next));
                    next = ops.len() - 1;
                }
            } else {
                let loop_id = ops.len();
                ops.push(Op::Done);
                let start = emit(p, loop_id, ops, remaining)?;
                ops[loop_id] = Op::Split(start, next);
                next = loop_id;
            }
            for _ in 0..*min {
                next = emit(p, next, ops, remaining)?
            }
        }
    }
    Ok(next)
}

impl Machine<'_> {
    pub(super) fn matches(&mut self, pattern: &str, input: &str, d: u32) -> Result<bool> {
        if pattern.len() > 2048 {
            self.usage.limit = Some(Limit::Space);
            return Err(Fault::Limit);
        }
        let budget = pattern.len() * 192 + 4096 * 128;
        self.charge(budget)?;
        let result = self.run_pattern(pattern, input, d);
        self.room += budget;
        match result {
            Err(Fault::Type) => Ok(false), // malformed pattern
            other => other,
        }
    }
    fn run_pattern(&mut self, pattern: &str, input: &str, d: u32) -> Result<bool> {
        let mut parser = Parser(pattern.chars().peekable());
        let root = parser.parse(32)?;
        if parser.0.next().is_some() {
            return Ok(false);
        }
        let mut ops = vec![Op::Done];
        let mut current = vec![emit(&root, 0, &mut ops, &mut 4096)?];
        let mut next = vec![];
        let mut seen = vec![usize::MAX; ops.len()];
        for (i, ch) in input.chars().map(Some).chain([None]).enumerate() {
            while let Some(pc) = current.pop() {
                if seen[pc] == i {
                    continue;
                }
                seen[pc] = i;
                self.tick(d)?;
                match ops[pc] {
                    Op::Done if ch.is_none() => return Ok(true),
                    Op::Done => (),
                    Op::Split(a, b) => current.extend([a, b]),
                    Op::Read(ranges, neg, target) => {
                        if let Some(c) = ch {
                            let mut found = false;
                            for &(a, b) in ranges {
                                self.tick(d)?;
                                if a <= c && c <= b {
                                    found = true;
                                    break;
                                }
                            }
                            if found != neg {
                                next.push(target)
                            }
                        }
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            std::mem::swap(&mut current, &mut next);
        }
        Ok(false)
    }
}
