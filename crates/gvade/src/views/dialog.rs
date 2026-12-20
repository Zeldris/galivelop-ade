//! The folder dialog, behind a seam so that headless tests answer it themselves.

use std::cell::Cell;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;

use crate::strings;

/// A dialog being answered: the folder chosen, or `None` when cancelled.
pub type Picking = Pin<Box<dyn Future<Output = Option<PathBuf>>>>;

/// Asks the person for a folder without blocking the UI thread.
#[derive(Clone)]
pub struct FolderPicker {
    ask: Rc<dyn Fn(&str) -> Picking>,
    /// Whether a dialog is waiting for its answer, from this picker or a clone of it.
    open: Rc<Cell<bool>>,
}

/// Marks the dialog of a picker as open for as long as it lives.
struct Open(Rc<Cell<bool>>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl FolderPicker {
    /// A picker that answers with what `ask` gives for the title of the dialog.
    pub fn new(ask: impl Fn(&str) -> Picking + 'static) -> Self {
        Self {
            ask: Rc::new(ask),
            open: Rc::default(),
        }
    }

    /// The system's dialog; `rfd` waits for it on a thread of its own.
    pub fn native() -> Self {
        Self::new(|title| {
            let dialog = rfd::AsyncFileDialog::new().set_title(title).pick_folder();
            Box::pin(async move { dialog.await.map(|folder| folder.path().to_path_buf()) })
        })
    }

    /// Asks for a folder; `None`, asking nothing, while a dialog is still open.
    pub fn pick(&self) -> Option<Picking> {
        if self.open.replace(true) {
            return None;
        }
        let open = Open(self.open.clone());
        let picking = (self.ask)(strings::DIALOG_TITLE());
        Some(Box::pin(async move {
            let _open = open;
            picking.await
        }))
    }
}
