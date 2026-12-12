//! Literal text matching in review order, independent of the mounted rows.

use std::{collections::HashMap, ops::Range};

use rune_kit::search::Fold;

use super::{FileBody, Filter, Review};

type LineId = (usize, usize);

/// A match's aligned line and byte range in the displayed text.
pub(crate) struct Match {
    pub(crate) line: LineId,
    pub(crate) bytes: Range<usize>,
}

/// Matches in file, line, and byte order, with an index for mounted rows.
#[derive(Default)]
pub(crate) struct Matches {
    pub(crate) ordered: Vec<Match>,
    by_line: HashMap<LineId, Range<usize>>,
}

impl Matches {
    #[cfg(test)]
    pub(crate) fn find(review: &Review, filter: Filter, query: &str) -> Self {
        Self::excluding(review, filter, query, None)
    }

    pub(crate) fn excluding(
        review: &Review,
        filter: Filter,
        query: &str,
        hidden: Option<&std::collections::HashSet<usize>>,
    ) -> Self {
        let mut results = Self::default();
        if query.is_empty() {
            return results;
        }
        let fold = Fold::default();
        for file in review.visible_files(filter, hidden) {
            let Some(FileBody::Text(diff)) = review.files.get(file).map(|f| f.body(filter)) else {
                continue;
            };
            if diff.hunks(filter).is_empty() {
                continue;
            }
            for (index, line) in diff.lines.iter().enumerate() {
                if filter.change(line).is_none() {
                    continue;
                }
                let start = results.ordered.len();
                let id = (file, index);
                results.ordered.extend(
                    fold.find(&line.text, query)
                        .into_iter()
                        .map(|bytes| Match { line: id, bytes }),
                );
                let end = results.ordered.len();
                if start < end {
                    results.by_line.insert(id, start..end);
                }
            }
        }
        results
    }

    pub(crate) fn line(&self, id: LineId) -> Option<Range<usize>> {
        self.by_line.get(&id).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{ChangeKind, FileVersion, InputFile, ReviewInput};
    use ChangeKind::{Modified, Unchanged};

    fn review() -> Review {
        let file = |path: &str, texts: [&str; 3], kinds: [ChangeKind; 2]| {
            let [base, head, worktree] = texts.map(|text| {
                Some(FileVersion {
                    binary_hash: None,
                    path: path.into(),
                    text: Some(text.into()),
                })
            });
            let [committed, uncommitted] = kinds;
            InputFile {
                base,
                head,
                worktree,
                placeholders: [None; 2],
                committed,
                uncommitted,
            }
        };
        Review::new(ReviewInput {
            base_label: "main".into(),
            base_revision: [None, None],
            divergent_staged: Vec::new(),
            head_label: "branch".into(),
            files: vec![
                file(
                    "z",
                    ["base", "Straße STRASSE", "work"],
                    [Modified, Modified],
                ),
                file("a", ["base", "base", "😀 Straße"], [Unchanged, Modified]),
            ],
        })
    }

    #[test]
    fn returns_every_match_in_review_order_with_utf8_display_ranges() {
        let review = review();
        let results = Matches::find(&review, Filter::All, "sTrAsSe");
        let found: Vec<_> = results
            .ordered
            .iter()
            .map(|hit| (hit.line.0, hit.bytes.clone()))
            .collect();
        assert_eq!(found, [(1, 5..12), (0, 0..7), (0, 8..15)]);
        let first = results.ordered.first().map(|hit| hit.line);
        assert_eq!(first.and_then(|id| results.line(id)), Some(0..1));
        let last = results.ordered.last().map(|hit| hit.line);
        assert_eq!(last.and_then(|id| results.line(id)), Some(1..3));
    }

    #[test]
    fn follows_the_selected_diff_and_treats_spaces_as_literal() {
        let review = review();
        let committed = Matches::find(&review, Filter::Committed, "strasse");
        assert_eq!(committed.ordered.len(), 2);
        assert!(committed.ordered.iter().all(|hit| hit.line.0 == 0));
        assert_eq!(Matches::find(&review, Filter::All, " ").ordered.len(), 2);
        assert!(Matches::find(&review, Filter::All, "").ordered.is_empty());
        assert!(
            Matches::find(&review, Filter::All, " STRASSE ")
                .ordered
                .is_empty()
        );
    }
}
