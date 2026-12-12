//! Owned input for a review, independent of where the versions came from.

use std::{borrow::Cow, path::PathBuf};

/// A branch comparison with working-tree changes layered on top.
#[derive(Clone)]
pub(crate) struct ReviewInput {
    /// Label for the merge-base side of the comparison.
    pub base_label: String,
    /// Resolved base ref tip and merge base, to identify comparison changes.
    pub base_revision: [Option<String>; 2],
    /// Label for the checked-out branch or commit.
    pub head_label: String,
    /// Staged changes not fully reflected on disk.
    pub divergent_staged: Vec<PathBuf>,
    /// Files in review order.
    pub files: Vec<InputFile>,
}

/// One logical file across the merge base, HEAD, and working tree.
#[derive(Clone, Hash)]
pub(crate) struct InputFile {
    /// Version at the merge base, if the file exists there.
    pub base: Option<FileVersion>,
    /// Version at HEAD, if the file exists there.
    pub head: Option<FileVersion>,
    /// Version in the working tree, if the file exists there.
    pub worktree: Option<FileVersion>,
    /// Why each transition's text diff cannot be displayed, if applicable.
    pub placeholders: [Option<Placeholder>; 2],
    /// Change from the merge base to HEAD.
    pub committed: ChangeKind,
    /// Change from HEAD to the working tree.
    pub uncommitted: ChangeKind,
}

/// The path and content of an existing version of a file.
#[derive(Clone, Hash)]
pub(crate) struct FileVersion {
    /// Repository-relative path at this version.
    pub path: PathBuf,
    /// Content identity for non-text blobs whose bytes are discarded.
    pub binary_hash: Option<u64>,
    /// UTF-8 content when available.
    pub text: Option<String>,
}

/// The message shown when a file's contents cannot be aligned as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Placeholder {
    Binary,
    NotUtf8,
    TooLarge(u64),
    Submodule,
    TooManyLines,
}

impl Placeholder {
    pub(crate) fn message(self) -> Cow<'static, str> {
        match self {
            Self::Binary => "Binary file".into(),
            Self::NotUtf8 => "Not UTF-8".into(),
            Self::TooLarge(bytes) => {
                let tenths = bytes.saturating_add(50_000) / 100_000;
                format!("File too large ({}.{:01} MB)", tenths / 10, tenths % 10).into()
            }
            Self::Submodule => "Submodule".into(),
            Self::TooManyLines => "File exceeds the text diff line limit".into(),
        }
    }
}

/// The file-level change in one layer of the review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ChangeKind {
    /// No file change in this layer.
    Unchanged,
    /// The file contents or metadata changed.
    Modified,
    /// The file permissions or type changed.
    ModeChanged,
    /// The file did not exist in the previous version.
    Added,
    /// The file no longer exists.
    Deleted,
    /// The file moved to a different path, possibly with content changes.
    Renamed,
}
