//! Pair replacements separately in each adjacent comparison. A line at HEAD
//! can be both the right side of one edit and the left side of the next.

use std::ops::Range;

use super::{Filter, HEAD, Line, WORKTREE};

#[derive(Default)]
pub(super) struct Edits {
    committed: Vec<Range<usize>>,
    uncommitted: Vec<Range<usize>>,
}

impl Line {
    pub(crate) fn words(&self, filter: Filter) -> impl Iterator<Item = (bool, Range<usize>)> + '_ {
        self.words.iter().flat_map(move |edits| {
            [(HEAD, &edits.committed), (WORKTREE, &edits.uncommitted)]
                .into_iter()
                .filter(move |(layer, _)| filter.includes(*layer))
                .flat_map(|(layer, ranges)| {
                    let added = self.number(layer).is_some();
                    ranges.iter().cloned().map(move |range| (added, range))
                })
        })
    }
}

pub(super) fn prepare(lines: &mut [Line]) {
    for filter in [Filter::Committed, Filter::Uncommitted] {
        let (old, new) = filter.columns();
        let mut removed = Vec::new();
        let mut added = Vec::new();
        for index in 0..=lines.len() {
            match lines
                .get(index)
                .map(|line| (line.number(old), line.number(new)))
            {
                Some((Some(_), None)) => removed.push(index),
                Some((None, Some(_))) => added.push(index),
                Some((None, None)) => {}
                Some((Some(_), Some(_))) | None => {
                    for (left, right) in removed.drain(..).zip(added.drain(..)) {
                        let (Some(a), Some(b)) = (lines.get(left), lines.get(right)) else {
                            continue;
                        };
                        let [before, after] = diff_stack::changed_words(&a.text, &b.text);
                        for (i, ranges) in [(left, before), (right, after)] {
                            let Some(line) = lines.get_mut(i) else {
                                continue;
                            };
                            if ranges.is_empty()
                                || (ranges.len() == 1
                                    && ranges.first().is_some_and(|r| r.len() == line.text.len()))
                            {
                                continue;
                            }
                            let edits = line.words.get_or_insert_with(Box::default);
                            if filter == Filter::Committed {
                                edits.committed = ranges;
                            } else {
                                edits.uncommitted = ranges;
                            }
                        }
                    }
                }
            }
        }
    }
}
