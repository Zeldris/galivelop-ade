//! The file tree of a workspace, built from git's file list, and its keyboard moves (Q-84, Q-85).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Folder or file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
}

/// One path of the tree, relative to the workspace root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: Kind,
}

/// Looks on disk at what [`Git::files`](crate::git::Git::files) listed in the workspace at `root`: a nested repository
/// or a submodule is a folder, whose contents git does not list; a symlink is a file, wherever it points; what is no
/// longer there (deleted but not staged) is left out. It asks the disk once per path: call it off the UI thread.
pub fn entries(root: &Path, files: &[PathBuf]) -> Vec<Entry> {
    files
        .iter()
        .filter_map(|file| {
            // Git ends a nested repository with a slash; its components drop it.
            let path: PathBuf = file.components().collect();
            let kind = match fs::symlink_metadata(root.join(&path)) {
                Ok(found) if found.is_dir() => Kind::Folder,
                Ok(_) => Kind::File,
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                    ) =>
                {
                    return None;
                }
                // It is there but cannot be looked at: reading it will say why.
                Err(_) => Kind::File,
            };
            Some(Entry { path, kind })
        })
        .collect()
}

/// The node of the root folder, which is never a row.
const ROOT: usize = 0;

#[derive(Debug, Clone)]
struct Node {
    path: PathBuf,
    name: String,
    kind: Kind,
    children: Vec<usize>,
}

impl Node {
    fn new(path: PathBuf, name: String, kind: Kind) -> Self {
        Self {
            path,
            name,
            kind,
            children: Vec::new(),
        }
    }
}

/// The folders and files of a workspace: in each folder, folders first, then files, each group in alphabetical order
/// ignoring case.
#[derive(Debug, Clone)]
pub struct Tree {
    nodes: Vec<Node>,
    index: HashMap<PathBuf, usize>,
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            nodes: vec![Node::new(PathBuf::new(), String::new(), Kind::Folder)],
            index: HashMap::new(),
        }
    }
}

impl Tree {
    /// The tree holding `entries` and the folders above each of them.
    pub fn new(entries: impl IntoIterator<Item = Entry>) -> Self {
        let mut tree = Self::default();
        for entry in entries {
            tree.insert(&entry);
        }
        tree.sort();
        tree
    }

    fn insert(&mut self, entry: &Entry) {
        let mut parent = ROOT;
        let mut path = PathBuf::new();
        let mut components = entry.path.components().peekable();
        while let Some(component) = components.next() {
            path.push(component);
            let kind = if components.peek().is_some() {
                Kind::Folder
            } else {
                entry.kind
            };
            parent = match self.index.get(&path) {
                Some(&node) => {
                    // Something below it, or a second listing, says it is a folder.
                    if kind == Kind::Folder {
                        self.nodes[node].kind = Kind::Folder;
                    }
                    node
                }
                None => {
                    let node = self.nodes.len();
                    let name = component.as_os_str().to_string_lossy().into_owned();
                    self.nodes.push(Node::new(path.clone(), name, kind));
                    self.nodes[parent].children.push(node);
                    self.index.insert(path.clone(), node);
                    node
                }
            };
        }
    }

    fn sort(&mut self) {
        for parent in 0..self.nodes.len() {
            let mut children = std::mem::take(&mut self.nodes[parent].children);
            children.sort_by_cached_key(|&child| {
                let node = &self.nodes[child];
                (
                    node.kind == Kind::File,
                    node.name.to_lowercase(),
                    // Names that differ only in case still have one order.
                    node.path.clone(),
                )
            });
            self.nodes[parent].children = children;
        }
    }

    fn is_folder(&self, path: &Path) -> bool {
        self.index
            .get(path)
            .is_some_and(|&node| self.nodes[node].kind == Kind::Folder)
    }
}

/// A visible line of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Relative to the workspace root.
    pub path: PathBuf,
    pub name: String,
    /// 0 for what is in the root.
    pub depth: usize,
    pub kind: Kind,
    /// Always `false` for a file.
    pub expanded: bool,
}

/// A keyboard move in the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    /// Expands the selected folder.
    Right,
    /// Collapses the selected folder, or goes to the parent folder.
    Left,
    /// Opens the selected file.
    Enter,
}

/// A tree with its expanded folders and selection.
#[derive(Debug, Clone, Default)]
pub struct TreeState {
    tree: Tree,
    expanded: HashSet<PathBuf>,
    rows: Vec<Row>,
    /// The node of each row, to find one without comparing paths.
    nodes: Vec<usize>,
    /// The index of the selected row: the selection is always visible.
    selected: Option<usize>,
}

impl TreeState {
    /// All folders collapsed and nothing selected.
    pub fn new(tree: Tree) -> Self {
        let mut state = Self::default();
        state.refresh(tree);
        state
    }

    /// The visible lines, from top to bottom.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The path of the selected row.
    pub fn selected(&self) -> Option<&Path> {
        self.selected.map(|row| self.rows[row].path.as_path())
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.selected
    }

    /// Selects the visible row of `path`; `false`, changing nothing, when there is none.
    pub fn select(&mut self, path: &Path) -> bool {
        let row = self.row_of(path);
        if row.is_some() {
            self.selected = row;
        }
        row.is_some()
    }

    /// Expands or collapses the folder at `path`; anything else is left alone. A selection that gets hidden moves to
    /// the folder.
    pub fn toggle(&mut self, path: &Path) {
        if !self.tree.is_folder(path) {
            return;
        }
        let open = !self.expanded.contains(path);
        match self.row_of(path) {
            Some(row) if open => self.expand(row),
            Some(row) => self.collapse(row),
            // Inside a collapsed folder: it will show this way when its parents open.
            None if open => {
                self.expanded.insert(path.to_path_buf());
            }
            None => {
                self.expanded.remove(path);
            }
        }
    }

    /// Applies a keyboard move; returns the file to open, if the move opens one.
    pub fn apply(&mut self, movement: Move) -> Option<PathBuf> {
        let last = self.rows.len().checked_sub(1)?;
        let Some(row) = self.selected else {
            self.selected = match movement {
                Move::Down => Some(0),
                Move::Up => Some(last),
                _ => None,
            };
            return None;
        };
        let (kind, expanded, depth) = {
            let row = &self.rows[row];
            (row.kind, row.expanded, row.depth)
        };
        match movement {
            Move::Up => self.selected = Some(row.saturating_sub(1)),
            Move::Down => self.selected = Some(last.min(row + 1)),
            Move::Right if kind == Kind::Folder && !expanded => self.expand(row),
            Move::Left if expanded => self.collapse(row),
            Move::Left => {
                if let Some(parent) = self.rows[..row].iter().rposition(|r| r.depth < depth) {
                    self.selected = Some(parent);
                }
            }
            Move::Enter if kind == Kind::File => return Some(self.rows[row].path.clone()),
            Move::Right | Move::Enter => {}
        }
        None
    }

    /// Shows `tree` instead, keeping the expanded folders and the selection that are still in it.
    pub fn refresh(&mut self, tree: Tree) {
        let selected = self.selected().map(Path::to_path_buf);
        self.tree = tree;
        self.expanded.retain(|path| self.tree.is_folder(path));
        (self.rows, self.nodes) = self.below(ROOT, 0);
        self.selected = selected.and_then(|path| self.row_of(&path));
    }

    fn row_of(&self, path: &Path) -> Option<usize> {
        let node = *self.tree.index.get(path)?;
        self.nodes.iter().position(|&other| other == node)
    }

    /// The visible rows under the folder `node`, the first of them at `depth`, and their nodes.
    fn below(&self, node: usize, depth: usize) -> (Vec<Row>, Vec<usize>) {
        let (mut rows, mut nodes) = (Vec::new(), Vec::new());
        // A stack of what is left to show, the next one last: a deep tree must not exhaust the call stack.
        let children = |node: usize, depth| {
            let children = self.tree.nodes[node].children.iter().rev();
            children.map(move |&child| (child, depth))
        };
        let mut left: Vec<(usize, usize)> = children(node, depth).collect();
        while let Some((index, depth)) = left.pop() {
            let node = &self.tree.nodes[index];
            let expanded = node.kind == Kind::Folder && self.expanded.contains(&node.path);
            rows.push(Row {
                path: node.path.clone(),
                name: node.name.clone(),
                depth,
                kind: node.kind,
                expanded,
            });
            nodes.push(index);
            if expanded {
                left.extend(children(index, depth + 1));
            }
        }
        (rows, nodes)
    }

    /// Opens the collapsed folder at `row`, inserting only what appears under it.
    fn expand(&mut self, row: usize) {
        self.expanded.insert(self.rows[row].path.clone());
        self.rows[row].expanded = true;
        let (rows, nodes) = self.below(self.nodes[row], self.rows[row].depth + 1);
        let added = rows.len();
        self.rows.splice(row + 1..row + 1, rows);
        self.nodes.splice(row + 1..row + 1, nodes);
        if let Some(selected) = &mut self.selected
            && *selected > row
        {
            *selected += added;
        }
    }

    /// Closes the expanded folder at `row`, removing only what was under it.
    fn collapse(&mut self, row: usize) {
        self.expanded.remove(&self.rows[row].path);
        self.rows[row].expanded = false;
        let depth = self.rows[row].depth;
        let end = self.rows[row + 1..]
            .iter()
            .position(|r| r.depth <= depth)
            .map_or(self.rows.len(), |under| row + 1 + under);
        self.rows.drain(row + 1..end);
        self.nodes.drain(row + 1..end);
        if let Some(selected) = &mut self.selected {
            if *selected >= end {
                *selected -= end - row - 1;
            } else if *selected > row {
                *selected = row;
            }
        }
    }
}
