//! The shortcuts of the window (Q-85, Q-96, Q-101) and the refresh when it gets the focus of the system. The arrows of
//! the tree belong to its rows.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use freya::prelude::*;

use super::dialog::FolderPicker;
use super::welcome;
use crate::model::{Model, Screen};

/// What a key asks of the window, whatever has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// Ctrl+O.
    OpenFolder,
    /// Ctrl+Tab.
    NextWorkspace,
    /// Ctrl+Shift+Tab.
    PreviousWorkspace,
    /// Ctrl+W.
    CloseWorkspace,
    /// F5.
    Refresh,
    /// Ctrl+B.
    ToggleTree,
    /// Ctrl+I.
    ToggleWorkflowBand,
    /// Ctrl+`: opens or closes the terminal panel.
    ToggleTerminal,
    /// Ctrl+N: the new-session dialog of the active workspace.
    NewSession,
    /// Esc: closes the open session's pane.
    CloseSessionPane,
}

/// The shortcut that `key` with `modifiers` is, if any. The letters are held with Ctrl (Cmd on macOS) and neither Alt
/// nor Shift: on Windows AltGr arrives as Ctrl+Alt, and what it types is not a shortcut.
pub fn shortcut(key: &Key, modifiers: Modifiers) -> Option<Shortcut> {
    match key {
        Key::Named(NamedKey::Escape) if modifiers.is_empty() => Some(Shortcut::CloseSessionPane),
        Key::Named(NamedKey::F5) if modifiers.is_empty() => Some(Shortcut::Refresh),
        Key::Named(NamedKey::Tab)
            if modifiers.contains(Modifiers::CONTROL)
                && !modifiers.intersects(Modifiers::ALT | Modifiers::META) =>
        {
            Some(if modifiers.contains(Modifiers::SHIFT) {
                Shortcut::PreviousWorkspace
            } else {
                Shortcut::NextWorkspace
            })
        }
        Key::Character(letter)
            if modifiers.contains(Modifiers::ctrl_or_meta())
                && !modifiers.intersects(Modifiers::ALT | Modifiers::SHIFT) =>
        {
            [
                ("o", Shortcut::OpenFolder),
                ("w", Shortcut::CloseWorkspace),
                ("b", Shortcut::ToggleTree),
                ("i", Shortcut::ToggleWorkflowBand),
                ("n", Shortcut::NewSession),
                ("`", Shortcut::ToggleTerminal),
            ]
            .into_iter()
            .find_map(|(wanted, found)| letter.eq_ignore_ascii_case(wanted).then_some(found))
        }
        _ => None,
    }
}

/// Is `key` the backquote, by the character it types or by the physical key (a dead-key layout types nothing: Q-303)?
fn is_backquote(key: &Key, code: Code) -> bool {
    code == Code::Backquote || matches!(key, Key::Character(letter) if letter == "`")
}

/// What a key asks of the window. With the terminal focused (`in_terminal`) every key is the shell's, but Ctrl+`
/// (by character or by `Code::Backquote`), Ctrl+Tab and Ctrl+Shift+Tab (Q-295).
pub fn window_key(
    key: &Key,
    code: Code,
    modifiers: Modifiers,
    in_terminal: bool,
) -> Option<Shortcut> {
    if is_backquote(key, code)
        && modifiers.contains(Modifiers::ctrl_or_meta())
        && !modifiers.intersects(Modifiers::ALT | Modifiers::SHIFT)
    {
        return Some(Shortcut::ToggleTerminal);
    }
    shortcut(key, modifiers).filter(|wanted| {
        !in_terminal
            || matches!(
                wanted,
                Shortcut::NextWorkspace | Shortcut::PreviousWorkspace | Shortcut::ToggleTerminal
            )
    })
}

/// What a key does in the session pane's input box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKey {
    /// Enter: sends the text.
    Send,
    /// Enter while a turn runs: does nothing, the text stays.
    Wait,
    /// Shift+Enter: breaks the line.
    NewLine,
    /// Ctrl+C with nothing selected: cancels the turn.
    Cancel,
    /// Anything else belongs to the editor (Ctrl+C with a selection copies).
    Edit,
}

/// What `key` with `modifiers` does in the input box, given whether text is selected there and whether a turn runs.
pub fn input_key(key: &Key, modifiers: Modifiers, selected: bool, busy: bool) -> InputKey {
    match key {
        Key::Named(NamedKey::Enter) if modifiers.contains(Modifiers::SHIFT) => InputKey::NewLine,
        Key::Named(NamedKey::Enter) if busy => InputKey::Wait,
        Key::Named(NamedKey::Enter) => InputKey::Send,
        Key::Character(letter)
            if letter.eq_ignore_ascii_case("c")
                && modifiers.contains(Modifiers::ctrl_or_meta())
                && !modifiers.intersects(Modifiers::ALT | Modifiers::SHIFT)
                && !selected =>
        {
            InputKey::Cancel
        }
        _ => InputKey::Edit,
    }
}

/// The option a key picks while the agent waits for a permission answer: `1`..`9` pick option 1..9 (index from 0), with no
/// modifier. An out-of-range digit picks nothing. While a request is pending the input box is disabled, so the digits
/// go to the request and nowhere else; with none pending this is never asked and the box types its digits.
/// Only while the permission box has the focus (`focused`): a digit typed in another field is not an answer.
pub fn permission_key(
    key: &Key,
    modifiers: Modifiers,
    options: usize,
    focused: bool,
) -> Option<usize> {
    if !focused || !modifiers.is_empty() {
        return None;
    }
    let Key::Character(text) = key else {
        return None;
    };
    let digit = text.parse::<usize>().ok().filter(|n| (1..=9).contains(n))?;
    (digit <= options).then_some(digit - 1)
}

/// Does what `wanted` asks. Closing, hiding the tree and folding the band are of the workspace screen: elsewhere they do nothing.
pub fn run(
    wanted: Shortcut,
    mut model: State<Model>,
    picker: &FolderPicker,
    mut tree_hidden: State<bool>,
) {
    // The new-session dialog is modal: Escape (its own) is the only key that acts while it is open. The branch menu,
    // the Git menu and the divergence question are overlays of the same kind: their own Escape closes them alone.
    let overlay = model.peek().active().is_some_and(|open| {
        open.actions.menu_open || open.actions.git_menu_open || open.actions.diverged.is_some()
    });
    if model.peek().new_session().is_some()
        || model.peek().cleanup().is_some()
        || model.peek().trust_dialog().is_some()
        || model.peek().gpu().is_some()
        || model.peek().traces().is_some()
        || overlay
    {
        return;
    }
    let in_workspace = model.peek().screen() == Screen::Workspace;
    match wanted {
        Shortcut::OpenFolder => welcome::open_folder(model, picker),
        Shortcut::NextWorkspace => model.write().activate_next(),
        Shortcut::PreviousWorkspace => model.write().activate_previous(),
        Shortcut::Refresh => model.write().refresh(),
        Shortcut::CloseWorkspace if in_workspace => {
            let active = model
                .peek()
                .state()
                .active_workspace()
                .map(Path::to_path_buf);
            if let Some(root) = active {
                {
                    model.write().request_close(&root);
                };
            }
        }
        Shortcut::ToggleTree if in_workspace => {
            let hidden = *tree_hidden.peek();
            tree_hidden.set(!hidden);
        }
        Shortcut::ToggleWorkflowBand
            if in_workspace && super::workflow_band::is_shown(&model.peek()) =>
        {
            model.write().toggle_band();
        }
        Shortcut::ToggleTerminal if in_workspace => model.write().toggle_terminal(),
        Shortcut::NewSession if in_workspace => {
            let active = model
                .peek()
                .state()
                .active_workspace()
                .map(Path::to_path_buf);
            if let Some(root) = active {
                model.write().open_new_session(&root);
            }
        }
        Shortcut::CloseSessionPane => model.write().close_session_pane(),
        Shortcut::CloseWorkspace
        | Shortcut::ToggleTree
        | Shortcut::ToggleWorkflowBand
        | Shortcut::ToggleTerminal
        | Shortcut::NewSession => {}
    }
}

/// Looks again at the active workspace each time the window gets the focus of the system.
pub(crate) fn use_refresh_on_focus(mut model: State<Model>) {
    let focused = Platform::get().current_window().is_app_focused;
    let before = use_hook(|| Rc::new(Cell::new(*focused.peek())));
    use_side_effect(move || {
        let now = *focused.read();
        if !before.replace(now) && now {
            model.write().refresh();
        }
    });
}
