//! Use Git's own clean conversion to distinguish normalized and literal CRLF.

use std::{ffi::OsString, path::Path};

use crate::{ChangedFile, Contents, Error, FileKind, Layer, Repo, Revisions, git};

impl Repo {
    /// Reads a version for alignment, folding CRLF only when Git confirms the
    /// resulting bytes match the blob it would stage. Does not write objects.
    ///
    /// # Errors
    ///
    /// Returns an error if the read or Git conversion fails.
    pub fn read_for_diff(
        &mut self,
        revisions: &Revisions,
        file: &ChangedFile,
        layer: Layer,
    ) -> Result<Contents, Error> {
        let contents = self.read(revisions, file, layer)?;
        if layer != Layer::Worktree || file.head.is_none() {
            return Ok(contents);
        }
        let (Some(root), Some(version), Contents::Bytes(bytes)) =
            (revisions.worktree(), file.worktree.as_ref(), &contents)
        else {
            return Ok(contents);
        };
        if version.kind != FileKind::Regular
            || !bytes.windows(2).any(|pair| pair == b"\r\n")
            || crate::decode_text(bytes).is_err()
        {
            return Ok(contents);
        }
        // Respect attributes, core.autocrlf and the index in the selected
        // linked checkout. Never strip literal CRs in files marked -text.
        let mut path = OsString::from("--path=");
        path.push(&version.path);
        let clean = hash(root, &path, bytes)?;
        let lf: Vec<_> = bytes
            .iter()
            .enumerate()
            .filter_map(|(i, &byte)| {
                (byte != b'\r' || bytes.get(i + 1) != Some(&b'\n')).then_some(byte)
            })
            .collect();
        if clean == hash(root, std::ffi::OsStr::new("--no-filters"), &lf)? {
            return Ok(Contents::Bytes(lf));
        }
        Ok(contents)
    }
}

fn hash(root: &Path, option: &std::ffi::OsStr, bytes: &[u8]) -> Result<String, Error> {
    let operation = "hash-object --stdin";
    let output = git::run_input(
        git::command(root)
            .args(["hash-object", "--stdin"])
            .arg(option),
        bytes,
        operation,
    )?;
    git::oid(&git::success(output, operation)?, operation)
}
