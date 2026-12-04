//! The folder dialog, behind a seam so that headless tests answer it themselves.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;

use crate::strings;

/// A dialog being answered: the folder chosen, or `None` when cancelled.
pub type Picking = Pin<Box<dyn Future<Output = Option<PathBuf>>>>;

/// Asks the person for a folder without blocking the UI thread.
#[derive(Clone)]
pub struct FolderPicker(Rc<dyn Fn(&str) -> Picking>);

impl FolderPicker {
    /// A picker that answers with what `ask` gives for the title of the dialog.
    pub fn new(ask: impl Fn(&str) -> Picking + 'static) -> Self {
        Self(Rc::new(ask))
    }

    /// The system's dialog; `rfd` waits for it on a thread of its own.
    pub fn native() -> Self {
        Self::new(|title| {
            let dialog = rfd::AsyncFileDialog::new().set_title(title).pick_folder();
            Box::pin(async move { dialog.await.map(|folder| folder.path().to_path_buf()) })
        })
    }

    pub fn pick(&self) -> Picking {
        (self.0)(strings::DIALOG_TITLE)
    }
}
