//! Untracked files that are not ignored, read from disk as new files: git has no diff of them without touching the
//! index.

use std::fs;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

use super::parse::{MAX_DIFF_BYTES, MAX_DIFF_LINES, quoted};
use super::{
    Body, ChangesError, DiffLine, FileChange, Hunk, HunkState, LineKind, Status, SymlinkChange,
    kib_of,
};
use crate::git::path_from;

/// How far git looks for a NUL byte to call a file binary.
const BINARY_PROBE: usize = 8000;

/// `rel` (as `ls-files -z` prints it) under `worktree` as a new file; with `limit`, a big one keeps its counts only.
pub(super) fn untracked_file(
    worktree: &Path,
    rel: &[u8],
    limit: bool,
) -> Result<FileChange, ChangesError> {
    let path = path_from(rel);
    let full = worktree.join(&path);
    let read_error = |source| ChangesError::Read {
        path: full.clone(),
        source,
    };
    let meta = fs::symlink_metadata(&full).map_err(read_error)?;
    let mut change = FileChange {
        path,
        old_path: None,
        status: Status::Untracked,
        mode: None,
        symlink: None,
        body: Body::Text(Vec::new()),
        stamp: None,
    };
    if meta.file_type().is_symlink() {
        let target = fs::read_link(&full).map_err(read_error)?;
        change.symlink = Some(SymlinkChange {
            old_target: None,
            new_target: Some(target.to_string_lossy().into_owned()),
        });
        return Ok(change);
    }
    if meta.is_dir() {
        // A nested repository, listed as one entry.
        return Ok(change);
    }
    let size = meta.len();
    let mut probe = Vec::with_capacity(BINARY_PROBE);
    fs::File::open(&full)
        .and_then(|file| file.take(BINARY_PROBE as u64).read_to_end(&mut probe))
        .map_err(read_error)?;
    if probe.contains(&0) {
        change.body = Body::Binary { kib: kib_of(size) };
        return Ok(change);
    }
    if limit {
        // A big file is never read whole: its lines are counted up to just past the limit.
        let lines = count_lines(&full, MAX_DIFF_LINES as u64 + 1).map_err(read_error)?;
        if size > MAX_DIFF_BYTES as u64 || lines > MAX_DIFF_LINES as u64 {
            change.body = Body::TooLarge {
                added: lines,
                removed: 0,
                bytes: size,
                lines,
            };
            return Ok(change);
        }
    }
    let content = fs::read(&full).map_err(read_error)?;
    let lines: Vec<&[u8]> = content.split_inclusive(|byte| *byte == b'\n').collect();
    if lines.is_empty() {
        return Ok(change);
    }
    let mut patch = b"diff --git ".to_vec();
    patch.extend(quoted("a/", rel));
    patch.push(b' ');
    patch.extend(quoted("b/", rel));
    patch.extend_from_slice(
        format!(
            "\nnew file mode {:o}\n--- /dev/null\n+++ ",
            file_mode(&meta)
        )
        .as_bytes(),
    );
    patch.extend(quoted("b/", rel));
    patch.push(b'\n');
    let header = format!("@@ -0,0 +1,{} @@", lines.len());
    patch.extend_from_slice(header.as_bytes());
    patch.push(b'\n');
    let mut hunk_lines = Vec::new();
    for line in &lines {
        patch.push(b'+');
        patch.extend_from_slice(line);
        let bare = line.strip_suffix(b"\n").unwrap_or(line);
        hunk_lines.push(DiffLine {
            kind: LineKind::Added,
            text: String::from_utf8_lossy(bare.strip_suffix(b"\r").unwrap_or(bare)).into_owned(),
        });
    }
    if !content.ends_with(b"\n") {
        patch.extend_from_slice(b"\n\\ No newline at end of file\n");
        hunk_lines.push(DiffLine {
            kind: LineKind::NoNewline,
            text: " No newline at end of file".to_owned(),
        });
    }
    change.body = Body::Text(vec![Hunk {
        state: HunkState::Pending,
        header,
        lines: hunk_lines,
        patch,
    }]);
    Ok(change)
}

/// The lines of the file at `path`, read in chunks; stops counting at `stop`.
fn count_lines(path: &Path, stop: u64) -> io::Result<u64> {
    let mut reader = BufReader::new(fs::File::open(path)?);
    let mut lines = 0;
    let mut last = b'\n';
    loop {
        let chunk = reader.fill_buf()?;
        let Some(&end) = chunk.last() else {
            break;
        };
        lines += chunk.iter().filter(|byte| **byte == b'\n').count() as u64;
        last = end;
        let read = chunk.len();
        reader.consume(read);
        if lines >= stop {
            return Ok(lines);
        }
    }
    Ok(lines + u64::from(last != b'\n'))
}

#[cfg(unix)]
fn file_mode(meta: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    if meta.permissions().mode() & 0o111 != 0 {
        0o100755
    } else {
        0o100644
    }
}

#[cfg(not(unix))]
fn file_mode(_meta: &fs::Metadata) -> u32 {
    0o100644
}
