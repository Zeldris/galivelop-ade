//! Parsing `git diff --raw -z` and the unified patch of the same call, paired file by file.

use super::{
    Body, DiffLine, FileChange, Hunk, HunkState, LineKind, ModeChange, Status, SymlinkChange,
};
use crate::git::path_from;

/// A diff past either of these comes back with its counts only (Q-256).
pub const MAX_DIFF_BYTES: usize = 2 * 1024 * 1024;
/// See [`MAX_DIFF_BYTES`].
pub const MAX_DIFF_LINES: usize = 5000;

const SYMLINK_MODE: u32 = 0o120000;

/// Added, removed, bytes and lines of a diff.
pub(super) type Counts = (u64, u64, u64, u64);

/// One file pair of `git diff --raw -z --no-abbrev`.
#[derive(Debug, Clone)]
pub(super) struct RawEntry {
    pub old_mode: u32,
    pub new_mode: u32,
    pub old_sha: String,
    pub new_sha: String,
    pub status: u8,
    pub old_path: Option<Vec<u8>>,
    pub path: Vec<u8>,
}

/// The entries of `git diff --raw -z`; unmerged and combined entries are left out, as their patch sections are.
pub(super) fn parse_raw(output: &[u8]) -> Result<Vec<RawEntry>, String> {
    let mut parts = output.split(|byte| *byte == 0);
    let mut entries = Vec::new();
    while let Some(meta) = parts.next() {
        if meta.is_empty() {
            continue;
        }
        let meta =
            std::str::from_utf8(meta).map_err(|_| "raw diff: a non-UTF-8 entry".to_owned())?;
        if meta.starts_with("::") {
            // A combined entry of an unmerged path: one path follows.
            parts.next();
            continue;
        }
        let fields: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
        let [old_mode, new_mode, old_sha, new_sha, status] = fields[..] else {
            return Err(format!("raw diff: unexpected entry `{meta}`"));
        };
        let mode = |text: &str| {
            u32::from_str_radix(text, 8).map_err(|_| format!("raw diff: bad mode `{text}`"))
        };
        let status = *status
            .as_bytes()
            .first()
            .ok_or("raw diff: an empty status")?;
        let first = parts.next().ok_or("raw diff: a missing path")?.to_vec();
        let (old_path, path) = if matches!(status, b'R' | b'C') {
            let second = parts
                .next()
                .ok_or("raw diff: a missing second path")?
                .to_vec();
            (Some(first), second)
        } else {
            (None, first)
        };
        entries.push(RawEntry {
            old_mode: mode(old_mode)?,
            new_mode: mode(new_mode)?,
            old_sha: old_sha.to_owned(),
            new_sha: new_sha.to_owned(),
            status,
            old_path,
            path,
        });
    }
    Ok(entries)
}

/// Splits off the unmerged paths: git lists one with a `U` entry, maybe a second entry of the same path, and a
/// combined (`diff --cc`) patch that is not paired; each unmerged path is returned once, in order.
pub(super) fn split_unmerged(entries: Vec<RawEntry>) -> (Vec<RawEntry>, Vec<Vec<u8>>) {
    let mut unmerged: Vec<Vec<u8>> = Vec::new();
    for entry in &entries {
        if entry.status == b'U' && !unmerged.contains(&entry.path) {
            unmerged.push(entry.path.clone());
        }
    }
    let entries = entries
        .into_iter()
        .filter(|entry| !unmerged.contains(&entry.path))
        .collect();
    (entries, unmerged)
}

/// Where [`split_sections`] stands.
#[derive(Clone, Copy)]
enum At {
    /// Between sections, or in one that is not paired (`diff --cc`): lines are dropped.
    Outside,
    /// The extended header of a `diff --git` section.
    Header,
    /// Inside a hunk, with the old and new lines still to come.
    Hunk { old: u64, new: u64 },
    /// After a hunk's last line: a `\ No newline` line or the next hunk may follow.
    AfterHunk,
}

/// The lines git writes in a `diff --git` header before its first hunk.
const HEADER_LINES: [&[u8]; 15] = [
    b"index ",
    b"old mode ",
    b"new mode ",
    b"deleted file mode ",
    b"new file mode ",
    b"similarity index ",
    b"dissimilarity index ",
    b"rename from ",
    b"rename to ",
    b"copy from ",
    b"copy to ",
    b"--- ",
    b"+++ ",
    b"Binary files ",
    b"GIT binary patch",
];

/// The old and new line counts of a `@@ -a[,b] +c[,d] @@` line.
fn hunk_counts(line: &[u8]) -> Option<(u64, u64)> {
    let line = std::str::from_utf8(line).ok()?;
    let mut ranges = line.strip_prefix("@@ ")?.split(' ');
    let count = |range: &str| -> Option<u64> {
        match range.split_once(',') {
            Some((_, count)) => count.parse().ok(),
            None => Some(1),
        }
    };
    let old = count(ranges.next()?.strip_prefix('-')?)?;
    let new = count(ranges.next()?.strip_prefix('+')?)?;
    Some((old, new))
}

/// The patch split into one section per `diff --git` header. A hunk ends when its line counts are used up, so any
/// other line git writes between sections (`* Unmerged path`, a `Submodule` log, a combined `diff --cc` section)
/// ends the section and is dropped instead of joining the last hunk.
pub(super) fn split_sections(patch: &[u8]) -> Vec<Vec<&[u8]>> {
    let mut sections: Vec<Vec<&[u8]>> = Vec::new();
    let mut at = At::Outside;
    let body = patch.strip_suffix(b"\n").unwrap_or(patch);
    if body.is_empty() {
        return sections;
    }
    for line in body.split(|byte| *byte == b'\n') {
        if line.starts_with(b"diff --git ") {
            sections.push(vec![line]);
            at = At::Header;
            continue;
        }
        let keep = match at {
            At::Outside => false,
            At::Header | At::AfterHunk if line.starts_with(b"@@ ") => match hunk_counts(line) {
                Some((old, new)) => {
                    at = if old == 0 && new == 0 {
                        At::AfterHunk
                    } else {
                        At::Hunk { old, new }
                    };
                    true
                }
                None => false,
            },
            At::Header => HEADER_LINES.iter().any(|prefix| line.starts_with(prefix)),
            At::AfterHunk => line.starts_with(b"\\"),
            At::Hunk { old, new } => {
                let left = match line.first() {
                    // `diff.suppressBlankEmpty` prints an empty context line without its space.
                    Some(b' ') | None => Some((old.saturating_sub(1), new.saturating_sub(1))),
                    Some(b'-') => Some((old.saturating_sub(1), new)),
                    Some(b'+') => Some((old, new.saturating_sub(1))),
                    Some(b'\\') => Some((old, new)),
                    _ => None,
                };
                if let Some((old, new)) = left {
                    at = if old == 0 && new == 0 {
                        At::AfterHunk
                    } else {
                        At::Hunk { old, new }
                    };
                }
                left.is_some()
            }
        };
        if !keep {
            at = At::Outside;
        } else if let Some(section) = sections.last_mut() {
            section.push(line);
        }
    }
    sections
}

/// The patch sections git writes for one raw entry: a type change is a deletion plus a creation.
pub(super) fn sections_for(entry: &RawEntry) -> usize {
    if entry.status == b'T' { 2 } else { 1 }
}

/// `prefix` + `path` the way git writes it in a header with `core.quotepath=off`.
pub(super) fn quoted(prefix: &str, path: &[u8]) -> Vec<u8> {
    let mut name = prefix.as_bytes().to_vec();
    name.extend_from_slice(path);
    if !name
        .iter()
        .any(|&byte| byte < 0x20 || byte == b'"' || byte == b'\\' || byte == 0x7f)
    {
        return name;
    }
    let mut out = vec![b'"'];
    for byte in name {
        match byte {
            0x07 => out.extend_from_slice(b"\\a"),
            0x08 => out.extend_from_slice(b"\\b"),
            b'\t' => out.extend_from_slice(b"\\t"),
            b'\n' => out.extend_from_slice(b"\\n"),
            0x0b => out.extend_from_slice(b"\\v"),
            0x0c => out.extend_from_slice(b"\\f"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            byte if byte < 0x20 || byte == 0x7f => {
                out.extend_from_slice(format!("\\{byte:03o}").as_bytes());
            }
            byte => out.push(byte),
        }
    }
    out.push(b'"');
    out
}

/// The `diff --git` line git writes for `entry`.
pub(super) fn expected_header(entry: &RawEntry) -> Vec<u8> {
    let old = entry.old_path.as_deref().unwrap_or(&entry.path);
    let mut line = b"diff --git ".to_vec();
    line.extend(quoted("a/", old));
    line.push(b' ');
    line.extend(quoted("b/", &entry.path));
    line
}

/// What one patch section holds.
#[derive(Debug, Default)]
pub(super) struct Section {
    pub binary: bool,
    pub hunks: Vec<Hunk>,
    pub too_large: bool,
    pub added: u64,
    pub removed: u64,
    pub bytes: u64,
    pub lines: u64,
    /// The text of the `-` and `+` lines, for a symlink's targets.
    pub minus: Option<String>,
    pub plus: Option<String>,
}

fn is_hunk_start(line: &[u8]) -> bool {
    line.starts_with(b"@@ ")
}

/// Reads one section; with `limit`, a section past the limits keeps its counts and no hunks.
pub(super) fn parse_section(lines: &[&[u8]], state: HunkState, limit: bool) -> Section {
    let mut section = Section::default();
    let start = lines
        .iter()
        .position(|line| is_hunk_start(line))
        .unwrap_or(lines.len());
    let header = &lines[..start];
    section.binary = header
        .iter()
        .any(|line| line.starts_with(b"Binary files ") || line.starts_with(b"GIT binary patch"));
    for line in lines {
        section.bytes += line.len() as u64 + 1;
    }
    for line in &lines[start..] {
        if is_hunk_start(line) {
            continue;
        }
        section.lines += 1;
        match line.first() {
            Some(b'+') => {
                section.added += 1;
                section.plus = Some(text(&line[1..]));
            }
            Some(b'-') => {
                section.removed += 1;
                section.minus = Some(text(&line[1..]));
            }
            _ => {}
        }
    }
    section.too_large =
        limit && (section.bytes > MAX_DIFF_BYTES as u64 || section.lines > MAX_DIFF_LINES as u64);
    if section.binary || section.too_large {
        return section;
    }
    let mut file_header = Vec::new();
    // A mode change is a file-level item: a hunk's patch must not stage or revert it with the hunk.
    for line in header
        .iter()
        .filter(|line| !line.starts_with(b"old mode ") && !line.starts_with(b"new mode "))
    {
        file_header.extend_from_slice(line);
        file_header.push(b'\n');
    }
    for line in &lines[start..] {
        if is_hunk_start(line) {
            section.hunks.push(Hunk {
                state,
                header: text(line),
                lines: Vec::new(),
                patch: file_header.clone(),
            });
        }
        let Some(hunk) = section.hunks.last_mut() else {
            continue;
        };
        hunk.patch.extend_from_slice(line);
        hunk.patch.push(b'\n');
        if is_hunk_start(line) {
            continue;
        }
        let (kind, rest) = match line.first() {
            Some(b'+') => (LineKind::Added, &line[1..]),
            Some(b'-') => (LineKind::Removed, &line[1..]),
            Some(b'\\') => (LineKind::NoNewline, &line[1..]),
            Some(b' ') => (LineKind::Context, &line[1..]),
            // `diff.suppressBlankEmpty` prints an empty context line without its space.
            _ => (LineKind::Context, *line),
        };
        hunk.lines.push(DiffLine {
            kind,
            text: text(rest),
        });
    }
    section
}

/// A line for display: lossy UTF-8 without a CR of a CRLF file.
fn text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn status_of(code: u8) -> Status {
    match code {
        b'A' => Status::Added,
        b'D' => Status::Deleted,
        b'R' => Status::Renamed,
        b'C' => Status::Copied,
        b'T' => Status::TypeChanged,
        _ => Status::Modified,
    }
}

/// A file from its raw entry and its sections; `kib` gives a binary file's size when it is one.
pub(super) fn file_change(
    entry: &RawEntry,
    sections: Vec<Section>,
    kib: impl FnOnce() -> u64,
) -> FileChange {
    let symlink = (entry.old_mode == SYMLINK_MODE || entry.new_mode == SYMLINK_MODE).then(|| {
        // A type change has the old side in its first section and the new side in its last.
        let old_target = (entry.old_mode == SYMLINK_MODE)
            .then(|| sections.first().and_then(|section| section.minus.clone()))
            .flatten();
        let new_target = (entry.new_mode == SYMLINK_MODE)
            .then(|| sections.last().and_then(|section| section.plus.clone()))
            .flatten();
        SymlinkChange {
            old_target,
            new_target,
        }
    });
    let mode = (entry.status != b'T'
        && entry.old_mode != 0
        && entry.new_mode != 0
        && entry.old_mode != entry.new_mode)
        .then_some(ModeChange {
            old: entry.old_mode,
            new: entry.new_mode,
        });
    let (added, removed, bytes, lines) = sections.iter().fold(Counts::default(), |acc, s| {
        (
            acc.0 + s.added,
            acc.1 + s.removed,
            acc.2 + s.bytes,
            acc.3 + s.lines,
        )
    });
    let body = if symlink.is_some() {
        Body::Text(Vec::new())
    } else if sections.iter().any(|section| section.binary) {
        Body::Binary { kib: kib() }
    } else if sections.iter().any(|section| section.too_large) {
        Body::TooLarge {
            added,
            removed,
            bytes,
            lines,
        }
    } else {
        Body::Text(
            sections
                .into_iter()
                .flat_map(|section| section.hunks)
                .collect(),
        )
    };
    FileChange {
        path: path_from(&entry.path),
        old_path: entry.old_path.as_deref().map(path_from),
        status: status_of(entry.status),
        mode,
        symlink,
        body,
        stamp: None,
    }
}
