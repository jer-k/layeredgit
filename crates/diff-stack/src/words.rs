//! Word spans for a pair of replacement lines.

use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};

/// Returns changed UTF-8 byte ranges on each side of a replacement. Longer
/// lines keep their line-level styling to bound work on minified input.
pub fn changed_words(before: &str, after: &str) -> [Vec<Range<usize>>; 2] {
    if before.len().max(after.len()) > 4096 || before == after {
        return [Vec::new(), Vec::new()];
    }
    let [left, right] = [before, after].map(tokens);
    let mut input = InternedInput::default();
    input.update_before(left.iter().copied());
    input.update_after(right.iter().copied());
    let diff = Diff::compute(Algorithm::Myers, &input);
    [
        spans(&left, |i| diff.is_removed(i)),
        spans(&right, |i| diff.is_added(i)),
    ]
}

fn spans(tokens: &[&str], changed: impl Fn(u32) -> bool) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut start = 0;
    for (index, token) in (0..).zip(tokens) {
        let end = start + token.len();
        if changed(index) {
            if let Some(previous) = ranges.last_mut().filter(|r| r.end == start) {
                previous.end = end;
            } else {
                ranges.push(start..end);
            }
        }
        start = end;
    }
    ranges
}

fn tokens(mut text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let word = |ch: char| ch.is_alphanumeric() || ch == '_';
    while let Some(first) = text.chars().next() {
        let end = if word(first) {
            text.find(|ch| !word(ch))
        } else if first.is_whitespace() {
            text.find(|ch: char| !ch.is_whitespace())
        } else {
            Some(first.len_utf8())
        };
        let (token, rest) = text.split_at(end.unwrap_or(text.len()));
        parts.push(token);
        text = rest;
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_separate_edits_at_character_boundaries() {
        let [old, new] = changed_words("café = 10;", "tea = 20;");
        assert_eq!(old, [0..5, 8..10]);
        assert_eq!(new, [0..3, 6..8]);
        let [old, new] = changed_words("a()", "a(😀)");
        assert_eq!(old, Vec::<Range<usize>>::new());
        assert_eq!(new.first(), Some(&(2..6)));
        assert_eq!(changed_words("a", &"b".repeat(4097)), [vec![], vec![]]);
    }
}
