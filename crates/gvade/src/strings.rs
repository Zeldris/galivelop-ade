//! Every interface string, in English, in this module alone (Q-89), ready for translation. What git, the system or
//! the core's state file say about a failure goes through as they say it.

#![allow(non_snake_case)]

use crate::lang::{self, Lang};
use crate::model::{GitAction, GitResult};
use std::io::ErrorKind;
use std::path::Path;

use crate::model::TracesError;
use gvade_core::content::ReadError;
use gvade_core::git::status::Mark;
use gvade_core::git::{GitError, Head};
use gvade_core::gpu::{Holder, Unreadable as GpuUnreadable, Wait, Warning};
use gvade_core::providers::Unreadable;
use gvade_core::questions::AnswerError;
use gvade_core::repos::{BrokenRepo, ReposError};
use gvade_core::state::{SetAside, StateError};
use gvade_core::time::{RelativeTime, TimeUnit};
use gvade_core::traces::{End, ReadError as TraceReadError};
use gvade_core::workflow::{Notice, Problem, SOURCE_LIMIT, Source};
use gvade_core::workspace::OpenError;

fn tr(en: &'static str, es: &'static str) -> &'static str {
    match lang::current() {
        Lang::En => en,
        Lang::Es => es,
    }
}

/// Start of the notice of a state file that was renamed.
pub fn STATE_SET_ASIDE() -> &'static str {
    tr(
        "The saved state could not be used",
        "No se pudo usar el estado guardado",
    )
}
/// Start of the notice of a state file that could not be loaded nor renamed.
pub fn STATE_NOT_LOADED() -> &'static str {
    tr(
        "The saved state could not be loaded",
        "No se pudo cargar el estado guardado",
    )
}
/// Start of the notice of a failed save.
pub fn STATE_NOT_SAVED() -> &'static str {
    tr(
        "Your changes could not be saved",
        "No se pudieron guardar tus cambios",
    )
}
/// The system names no folder for the state file.
pub fn NO_CONFIG_FOLDER() -> &'static str {
    tr(
        "No config folder was found: what you open will not be remembered.",
        "No se encontró ninguna carpeta de configuración: lo que abras no se recordará.",
    )
}

/// The notice of a state file that was renamed.
pub fn state_set_aside(report: &SetAside) -> String {
    let (set_aside, reason, moved_to) =
        (STATE_SET_ASIDE(), &report.reason, report.moved_to.display());
    match lang::current() {
        Lang::En => format!("{set_aside} ({reason}). The file was kept as {moved_to}."),
        Lang::Es => format!("{set_aside} ({reason}). El archivo se conservó como {moved_to}."),
    }
}

/// The notice of a state file that could not be loaded.
pub fn state_not_loaded(error: &StateError) -> String {
    format!("{}: {}", STATE_NOT_LOADED(), state_error(error))
}

/// The notice of a failed save.
pub fn state_not_saved(error: &StateError) -> String {
    format!("{}: {}", STATE_NOT_SAVED(), state_error(error))
}

fn state_error(error: &StateError) -> String {
    match error {
        StateError::SetAside {
            path,
            reason,
            source,
        } => {
            let path = path.display();
            match lang::current() {
                Lang::En => format!(
                    "{path} could not be used ({reason}) and could not be renamed to keep it: {source}"
                ),
                Lang::Es => format!(
                    "No se pudo usar {path} ({reason}) y no se pudo renombrar para conservarlo: {source}"
                ),
            }
        }
        StateError::Write {
            path,
            source,
            set_aside,
        } => {
            let path = path.display();
            let failed = match lang::current() {
                Lang::En => format!("{path} could not be written: {source}"),
                Lang::Es => format!("No se pudo escribir {path}: {source}"),
            };
            match set_aside {
                Some(report) => format!("{failed}. {}", state_set_aside(report)),
                None => failed,
            }
        }
    }
}

/// Opening a path where there is nothing.
pub fn path_not_found(path: &Path) -> String {
    let path = path.display();
    match lang::current() {
        Lang::En => format!("{path} does not exist."),
        Lang::Es => format!("{path} no existe."),
    }
}

/// Opening a path outside git.
pub fn not_a_repository(path: &Path) -> String {
    let path = path.display();
    match lang::current() {
        Lang::En => format!("{path} is not inside a git repository."),
        Lang::Es => format!("{path} no está dentro de un repositorio git."),
    }
}

/// Opening a bare repository.
pub fn bare_repository(path: &Path) -> String {
    let path = path.display();
    match lang::current() {
        Lang::En => format!("{path} belongs to a bare repository, which has no files to show."),
        Lang::Es => {
            format!("{path} pertenece a un repositorio bare, que no tiene archivos que mostrar.")
        }
    }
}

/// Opening a known repository that is no longer there.
pub fn repository_missing(path: &Path) -> String {
    let path = path.display();
    match lang::current() {
        Lang::En => format!("{path} is missing: it is gone or is no longer a git repository."),
        Lang::Es => format!("{path} no se encuentra: ya no está o ya no es un repositorio git."),
    }
}

/// Opening a known repository that git or the filesystem could not answer for.
pub fn repository_unverified(path: &Path, reason: &str) -> String {
    let path = path.display();
    match lang::current() {
        Lang::En => format!("{path} could not be checked: {reason}"),
        Lang::Es => format!("No se pudo comprobar {path}: {reason}"),
    }
}

/// There is no git to run.
pub fn git_missing(program: &Path) -> String {
    let program = program.display();
    match lang::current() {
        Lang::En => {
            format!("git was not found (tried to run {program}). Install git or check the PATH.")
        }
        Lang::Es => format!(
            "No se encontró git (se intentó ejecutar {program}). Instala git o revisa el PATH."
        ),
    }
}

/// Why git gave no answer.
pub fn git_error(error: &GitError) -> String {
    match error {
        GitError::Missing { program } => git_missing(program),
        GitError::Spawn { program, source } => {
            let program = program.display();
            match lang::current() {
                Lang::En => format!("{program} could not be run: {source}"),
                Lang::Es => format!("No se pudo ejecutar {program}: {source}"),
            }
        }
        GitError::NotAWorkTree { path } => not_a_repository(path),
        GitError::Bare { path } => bare_repository(path),
        GitError::Failed { command, stderr } => match lang::current() {
            Lang::En => format!("{command} failed: {stderr}"),
            Lang::Es => format!("{command} falló: {stderr}"),
        },
        GitError::Untrusted { .. } | GitError::RunsChanged { .. } => error.to_string(),
    }
}

/// Why a path was not opened.
pub fn open_error(error: &OpenError) -> String {
    match error {
        OpenError::PathNotFound { path } => path_not_found(path),
        OpenError::NotARepository { path } => not_a_repository(path),
        OpenError::BareRepository { path } => bare_repository(path),
        OpenError::Git(error) => git_error(error),
    }
}

/// Reading a file that is gone.
pub fn file_not_found(path: &Path) -> String {
    let path = path.display();
    match lang::current() {
        Lang::En => format!("{path} no longer exists."),
        Lang::Es => format!("{path} ya no existe."),
    }
}

/// Why a file is not shown.
pub fn read_error(error: &ReadError) -> String {
    match error {
        ReadError::NotFound { path } => file_not_found(path),
        ReadError::IsFolder { path } => {
            let path = path.display();
            match lang::current() {
                Lang::En => format!("{path} is a folder."),
                Lang::Es => format!("{path} es una carpeta."),
            }
        }
        ReadError::NotARegularFile { path } => {
            let path = path.display();
            match lang::current() {
                Lang::En => format!("{path} is not a regular file."),
                Lang::Es => format!("{path} no es un archivo normal."),
            }
        }
        ReadError::OutsideWorkspace { path } => {
            let path = path.display();
            match lang::current() {
                Lang::En => format!("{path} points outside the workspace and is not read."),
                Lang::Es => format!("{path} apunta fuera del espacio de trabajo y no se lee."),
            }
        }
        ReadError::Unreadable { path, source } => {
            let path = path.display();
            match lang::current() {
                Lang::En => format!("{path} could not be read: {source}"),
                Lang::Es => format!("No se pudo leer {path}: {source}"),
            }
        }
    }
}

/// A repos folder that cannot be read.
pub fn folder_unreadable(folder: &Path, reason: &str) -> String {
    let folder = folder.display();
    match lang::current() {
        Lang::En => format!("{folder} could not be read: {reason}"),
        Lang::Es => format!("No se pudo leer {folder}: {reason}"),
    }
}

/// Why a repos folder has no listing.
pub fn repos_error(error: &ReposError) -> String {
    match error {
        ReposError::Folder { path, source } => folder_unreadable(path, &source.to_string()),
        ReposError::Git(error) => git_error(error),
    }
}

/// A repository of a repos folder that git could not answer for.
pub fn broken_repo(repo: &BrokenRepo) -> String {
    let (name, why) = (&repo.name, git_error(&repo.error));
    match lang::current() {
        Lang::En => format!("{name} could not be read: {why}"),
        Lang::Es => format!("No se pudo leer {name}: {why}"),
    }
}

/// The workspaces sidebar.
pub fn SIDEBAR() -> &'static str {
    tr("Workspaces", "Espacios de trabajo")
}
/// The workspace header.
pub fn HEADER() -> &'static str {
    tr("Workspace", "Espacio de trabajo")
}
/// The tree pane.
pub fn TREE() -> &'static str {
    tr("Files", "Archivos")
}
/// The file view.
pub fn FILE_VIEW() -> &'static str {
    tr("File", "Archivo")
}
/// The handle that resizes the tree pane.
pub fn RESIZE_TREE() -> &'static str {
    tr(
        "Resize the file tree",
        "Cambiar el tamaño del árbol de archivos",
    )
}
/// The terminal panel's button and title.
pub fn TERMINAL() -> &'static str {
    tr("Terminal", "Terminal")
}
/// The terminal panel.
pub fn TERMINAL_PANEL() -> &'static str {
    tr("Terminal panel", "Panel de terminal")
}
/// The title of the panel with no workspace to start a terminal in.
pub fn NO_TERMINAL_PLACE() -> &'static str {
    tr("No workspace open", "Ningún espacio de trabajo abierto")
}
/// Before the reason why a terminal did not start.
pub fn TERMINAL_FAILED() -> &'static str {
    tr("The terminal did not start:", "La terminal no arrancó:")
}
/// The line under the last screen of a shell that ended.
pub fn SHELL_ENDED() -> &'static str {
    tr("The shell ended", "El intérprete de comandos terminó")
}
/// The action that starts the shell of a place again.
pub fn RESTART() -> &'static str {
    tr("Restart", "Reiniciar")
}
/// The handle that resizes the terminal panel.
pub fn RESIZE_TERMINAL() -> &'static str {
    tr(
        "Resize the terminal panel",
        "Cambiar el tamaño del panel de terminal",
    )
}

/// The section of what was opened before.
pub fn RECENT() -> &'static str {
    tr("Recent", "Recientes")
}
/// The button that asks for a folder to open.
pub fn OPEN_FOLDER() -> &'static str {
    tr("Open folder", "Abrir carpeta")
}
/// The title of the folder dialog.
pub fn DIALOG_TITLE() -> &'static str {
    tr("Choose a folder", "Elige una carpeta")
}
/// The path field.
pub fn PATH_FIELD() -> &'static str {
    tr("Path of a repository", "Ruta de un repositorio")
}
/// The button that opens the typed path.
pub fn OPEN() -> &'static str {
    tr("Open", "Abrir")
}
/// The filter over the lists.
pub fn FILTER_FIELD() -> &'static str {
    tr("Filter by name", "Filtrar por nombre")
}
/// The button that adds a repos folder.
pub fn ADD_REPOS_FOLDER() -> &'static str {
    tr("Add a repos folder", "Añadir una carpeta de repos")
}
/// The notice for a folder that was added as a repos folder because it holds repositories (T46).
pub fn folder_added(folder: &std::path::Path) -> String {
    let folder = folder.display();
    match lang::current() {
        Lang::En => {
            format!("`{folder}` is not a repository but holds some: added as a repos folder.")
        }
        Lang::Es => format!(
            "`{folder}` no es un repositorio pero contiene varios: añadida como carpeta de repos."
        ),
    }
}
/// The button that takes a repos folder out.
pub fn REMOVE_REPOS_FOLDER() -> &'static str {
    tr("Remove folder", "Quitar carpeta")
}
/// The button that takes a missing repository out of the recent list.
pub fn REMOVE() -> &'static str {
    tr("Remove", "Quitar")
}
/// The button that closes a notice.
pub fn DISMISS() -> &'static str {
    tr("Dismiss", "Descartar")
}
/// The mark of a repository that uses Galivelop-workflow (Q-88).
pub fn WORKFLOW() -> &'static str {
    tr("workflow", "workflow")
}
/// The name, for assistive technology, of the bar that marks the active workspace.
pub fn ACTIVE_WORKSPACE() -> &'static str {
    tr("Active workspace", "Espacio de trabajo activo")
}
/// The name, for assistive technology, of the sidebar's entry that reads [`OPEN`].
pub fn OPEN_ENTRY() -> &'static str {
    tr("Open a workspace", "Abrir un espacio de trabajo")
}
/// The item of a workspace's context menu.
pub fn CLOSE_WORKSPACE() -> &'static str {
    tr("Close workspace", "Cerrar espacio de trabajo")
}
/// The sign on the close button of a workspace.
pub fn CLOSE_SIGN() -> &'static str {
    "\u{d7}"
}
/// The button of the workspace header that scans it again.
pub fn REFRESH() -> &'static str {
    tr("Refresh", "Actualizar")
}
/// The header's note of a merge waiting to be committed or aborted.
pub fn MERGE_IN_PROGRESS() -> &'static str {
    tr("merge in progress", "fusión en curso")
}

/// The header's button that reads GitHub again (pull requests and CI).
pub fn REFRESH_GITHUB() -> &'static str {
    tr("Refresh GitHub", "Actualizar GitHub")
}
/// The same button while a read runs: it ends it.
pub fn CANCEL_GITHUB() -> &'static str {
    tr("Cancel GitHub read", "Cancelar lectura de GitHub")
}
/// What the refresh button shows, short because the header is tight; the long text is its name.
pub fn REFRESH_GITHUB_SHORT() -> &'static str {
    tr("GitHub", "GitHub")
}
/// What the cancel button shows.
pub fn CANCEL_GITHUB_SHORT() -> &'static str {
    tr("Stop", "Parar")
}
/// The name of the list of the CI's checks.
pub fn CI_LIST() -> &'static str {
    tr("CI checks", "Comprobaciones de CI")
}
/// A check of the list that `ciIgnore` leaves out of the verdict.
pub fn CI_IGNORED() -> &'static str {
    tr("ignored", "ignorada")
}
/// The CI list's note when the commit has no check.
pub fn CI_NO_CHECKS() -> &'static str {
    tr("No checks", "Sin comprobaciones")
}
/// The CI list's note when nothing was read yet.
pub fn CI_NOT_READ() -> &'static str {
    tr("Not read yet", "Aún sin leer")
}
/// The CI list's note when it has no check to list: why, when it is not known.
pub fn ci_list_empty(shown: &crate::github::CiShown) -> String {
    use crate::github::CiShown;
    match shown {
        CiShown::NotRead => CI_NOT_READ().to_owned(),
        CiShown::Unknown(why) => match lang::current() {
            Lang::En => format!("CI unknown: {why}"),
            Lang::Es => format!("CI desconocido: {why}"),
        },
        _ => CI_NO_CHECKS().to_owned(),
    }
}
/// The CI list's note when the last read failed and what is listed is the one before.
pub fn ci_read_failed(why: &str) -> String {
    match lang::current() {
        Lang::En => format!("The last read failed: {why}"),
        Lang::Es => format!("La última lectura falló: {why}"),
    }
}
/// The button of a check's link.
pub fn CI_OPEN_LINK() -> &'static str {
    tr("Open", "Abrir")
}
/// What the header's CI mark says, as glyph and word, never colour alone (Q-309, Q-316).
pub fn ci_mark(shown: &crate::github::CiShown) -> String {
    use crate::github::CiShown;
    match shown {
        CiShown::NotRead => "\u{2026} CI".to_owned(),
        CiShown::Passing => tr("\u{2713} CI passing", "\u{2713} CI correcto").to_owned(),
        CiShown::Failing => tr("\u{2717} CI failing", "\u{2717} CI fallando").to_owned(),
        CiShown::Pending => tr("\u{25cb} CI pending", "\u{25cb} CI pendiente").to_owned(),
        CiShown::NoCi => tr("\u{2013} no CI", "\u{2013} sin CI").to_owned(),
        CiShown::Unknown(_) => tr("? CI unknown", "? CI desconocido").to_owned(),
    }
}
/// The spoken form of the CI mark, with the reason when it is not known.
pub fn ci_spoken(shown: &crate::github::CiShown) -> String {
    use crate::github::CiShown;
    match shown {
        CiShown::Unknown(why) => format!("{}: {why}", ci_mark(shown)),
        _ => ci_mark(shown),
    }
}
/// A check's state as a word.
pub fn check_state(state: gvade_core::github::pulls::CheckState) -> &'static str {
    use gvade_core::github::pulls::CheckState;
    match state {
        CheckState::Passed => tr("passing", "correcta"),
        CheckState::Failed => tr("failing", "fallando"),
        CheckState::Pending => tr("pending", "pendiente"),
        CheckState::Skipped => tr("skipped", "omitida"),
    }
}

/// The GitHub dialog's name.
pub fn GITHUB_DIALOG() -> &'static str {
    tr("GitHub", "GitHub")
}
/// The header's short label when `gh` is not installed; the long text is its name.
pub fn GH_CHIP_MISSING() -> &'static str {
    tr("No gh", "Sin gh")
}
pub fn GH_CHIP_MISSING_NAME() -> &'static str {
    tr(
        "GitHub CLI not installed: show how to get it",
        "GitHub CLI no instalado: ver cómo obtenerlo",
    )
}
/// The header's short label when nobody is signed in.
pub fn GH_CHIP_SIGNED_OUT() -> &'static str {
    tr("Sign in", "Iniciar sesión")
}
pub fn GH_CHIP_SIGNED_OUT_NAME() -> &'static str {
    tr(
        "Not signed in to GitHub: sign in",
        "Sin sesión en GitHub: iniciar sesión",
    )
}
/// The header's short label when the workspace has no repo on github.com.
pub fn GH_CHIP_NO_REPO() -> &'static str {
    tr("No GitHub", "Sin GitHub")
}
pub fn GH_CHIP_NO_REPO_NAME() -> &'static str {
    tr(
        "This workspace has no repo on github.com: why",
        "Este espacio de trabajo no tiene repo en github.com: por qué",
    )
}
/// `gh` is missing: what it is and the next step.
pub fn GH_MISSING_TEXT() -> &'static str {
    tr(
        "GitHub features use the GitHub CLI (`gh`), which is not installed. Install it, sign in once with it, and press Refresh.",
        "Las funciones de GitHub usan la CLI de GitHub (`gh`), que no está instalada. Instálala, inicia sesión una vez con ella y pulsa Actualizar.",
    )
}
pub fn GH_INSTALL() -> &'static str {
    tr("Open the install page", "Abrir la página de instalación")
}
/// Not signed in: what it is and the next step.
pub fn GH_SIGNED_OUT_TEXT() -> &'static str {
    tr(
        "You are not signed in to github.com. Sign in to see pull requests and CI for this repo.",
        "No has iniciado sesión en github.com. Inicia sesión para ver las pull requests y el CI de este repo.",
    )
}
pub fn GH_SIGN_IN() -> &'static str {
    tr("Sign in", "Iniciar sesión")
}
/// No repo on github.com: what it is and the next step; the reason follows.
pub fn GH_NO_REPO_TEXT() -> &'static str {
    tr(
        "This workspace has no repo on github.com, so there is nothing to read from GitHub. To use it, give the repo an `origin` remote on github.com.",
        "Este espacio de trabajo no tiene repo en github.com, así que no hay nada que leer de GitHub. Para usarlo, da al repo un remoto `origin` en github.com.",
    )
}
/// The workspace is not trusted: the workflow's own CI verdict is not used.
pub fn GH_UNTRUSTED_NOTE() -> &'static str {
    tr(
        "This workspace is not trusted: the CI shown comes from GitHub's checks, not from the repo's own script. Trust the workspace to use the script.",
        "Este espacio de trabajo no es de confianza: el CI mostrado viene de las comprobaciones de GitHub, no del script propio del repo. Confía en el espacio de trabajo para usar el script.",
    )
}
/// Signed in: who and where the token is kept.
pub fn gh_signed_in(login: &str) -> String {
    match lang::current() {
        Lang::En => format!("Signed in to github.com as {login}."),
        Lang::Es => format!("Sesión iniciada en github.com como {login}."),
    }
}
/// A read of GitHub failed: the reason follows.
pub fn GH_READ_FAILED() -> &'static str {
    tr("GitHub could not be read:", "No se pudo leer GitHub:")
}
/// The one-time code's label and the steps around it.
pub fn LOGIN_CODE() -> &'static str {
    tr("One-time code", "Código de un solo uso")
}
pub fn LOGIN_WAITING() -> &'static str {
    tr(
        "Starting the sign-in\u{2026}",
        "Iniciando la sesión\u{2026}",
    )
}
pub fn LOGIN_STEPS() -> &'static str {
    tr(
        "Copy the code, open GitHub, type it there and approve. This window waits up to 10 minutes.",
        "Copia el código, abre GitHub, escríbelo allí y aprueba. Esta ventana espera hasta 10 minutos.",
    )
}
pub fn LOGIN_COPY() -> &'static str {
    tr("Copy code", "Copiar código")
}
pub fn LOGIN_OPEN_BROWSER() -> &'static str {
    tr("Open browser", "Abrir navegador")
}
pub fn LOGIN_GIT_ON() -> &'static str {
    tr(
        "\u{2611} Use this login for git push and fetch too",
        "\u{2611} Usar este acceso también para git push y fetch",
    )
}
pub fn LOGIN_GIT_OFF() -> &'static str {
    tr(
        "\u{2610} Use this login for git push and fetch too",
        "\u{2610} Usar este acceso también para git push y fetch",
    )
}
pub fn LOGIN_GIT_NAME_ON() -> &'static str {
    tr(
        "Use this login for git push and fetch too, ticked",
        "Usar este acceso también para git push y fetch, marcado",
    )
}
pub fn LOGIN_GIT_NAME_OFF() -> &'static str {
    tr(
        "Use this login for git push and fetch too, not ticked",
        "Usar este acceso también para git push y fetch, sin marcar",
    )
}
pub fn LOGIN_SIGNED() -> &'static str {
    tr("Signed in.", "Sesión iniciada.")
}
pub fn LOGIN_PLAIN_FILE() -> &'static str {
    tr(
        "Warning: gh kept the token in a plain file (hosts.yml), not in the system keyring.",
        "Aviso: gh guardó el token en un archivo de texto plano (hosts.yml), no en el llavero del sistema.",
    )
}
pub fn LOGIN_NO_GIT() -> &'static str {
    tr(
        "Signed in, but git was not set up with this login:",
        "Sesión iniciada, pero git no se configuró con este acceso:",
    )
}
pub fn login_failed(why: &str) -> String {
    match lang::current() {
        Lang::En => format!("Sign-in failed: {why}"),
        Lang::Es => format!("Falló el inicio de sesión: {why}"),
    }
}

pub fn FETCH() -> &'static str {
    tr("Fetch", "Traer")
}
pub fn BRING_IN() -> &'static str {
    tr("Bring in", "Incorporar")
}
pub fn PUSH() -> &'static str {
    tr("Push", "Subir")
}
pub fn ABORT_MERGE() -> &'static str {
    tr("Abort merge", "Abortar fusión")
}
/// The header's button that holds Fetch, Bring in and Push when the window is narrow, and the menu's own name.
pub fn GIT_MENU() -> &'static str {
    tr("Git", "Git")
}
pub fn GIT_MENU_DIALOG() -> &'static str {
    tr("Git menu", "Menú de git")
}
/// Why the git buttons of an untrusted workspace take nothing.
pub fn TRUST_FIRST() -> &'static str {
    tr("trust this repo first", "confía antes en este repo")
}
/// The header's button that opens the trust dialog.
pub fn TRUST_REPO() -> &'static str {
    tr("Trust\u{2026}", "Confiar\u{2026}")
}
/// The trust dialog's yes when no session waits for it.
pub fn TRUST_ONLY() -> &'static str {
    tr("Trust", "Confiar")
}
/// The workflow band's button that runs the repo's check as a job.
pub fn RUN_CHECK() -> &'static str {
    tr("Run check", "Ejecutar comprobación")
}
/// Why the band's Run check takes nothing while a git job runs.
pub fn GIT_JOB_RUNNING() -> &'static str {
    tr(
        "another git job is running",
        "hay otra tarea de git en curso",
    )
}
/// The band's line for the last check that ran: its commit and its closing line.
pub fn last_check(commit: &str, line: &str) -> String {
    match lang::current() {
        Lang::En => format!("Last check on {commit}: {line}"),
        Lang::Es => format!("Última comprobación en {commit}: {line}"),
    }
}
pub fn UNDO_MERGE() -> &'static str {
    tr("Undo merge", "Deshacer fusión")
}
pub fn JOB_CANCELLED() -> &'static str {
    tr("cancelled", "cancelada")
}
pub fn JOB_STRIP() -> &'static str {
    tr("Git job", "Tarea de git")
}
pub fn JOB_OUTPUT() -> &'static str {
    tr("Git job output", "Salida de la tarea de git")
}
pub fn SHOW_OUTPUT() -> &'static str {
    tr("Show output", "Mostrar salida")
}
pub fn HIDE_OUTPUT() -> &'static str {
    tr("Hide output", "Ocultar salida")
}
pub fn CANCEL_JOB() -> &'static str {
    tr("Cancel job", "Cancelar tarea")
}
pub fn NO_OUTPUT() -> &'static str {
    tr("No output yet.", "Aún sin salida.")
}
pub fn MERGE_DIALOG() -> &'static str {
    tr("Merge the upstream?", "¿Fusionar el upstream?")
}
/// The header's branch menu: the group titles, the items and the field.
pub fn BRANCH_MENU() -> &'static str {
    tr("Branches", "Ramas")
}
/// The menu's own name, apart from the header button that opens it.
pub fn BRANCH_MENU_DIALOG() -> &'static str {
    tr("Branch menu", "Menú de ramas")
}
pub fn BRANCHES_LOCAL() -> &'static str {
    tr("Local", "Locales")
}
pub fn BRANCHES_REMOTE() -> &'static str {
    tr("Remote only", "Solo remotas")
}
pub fn BRANCHES_SESSIONS() -> &'static str {
    tr("Sessions and worktrees", "Sesiones y worktrees")
}
pub fn BRANCH_NAME_FIELD() -> &'static str {
    tr("New branch name", "Nombre de la rama nueva")
}
pub fn SWITCH() -> &'static str {
    tr("Switch", "Cambiar")
}
pub fn CREATE_BRANCH() -> &'static str {
    tr("Create and switch", "Crear y cambiar")
}
pub fn DELETE_BRANCH() -> &'static str {
    tr("Delete merged", "Borrar fusionada")
}
pub fn BRING_IN_PROTECTED() -> &'static str {
    tr(
        "Bring in the protected branch",
        "Incorporar la rama protegida",
    )
}
/// The menu's note on a session or worktree branch: the cleanup view owns it.
pub fn SESSION_BRANCH_NOTE() -> &'static str {
    tr(
        "managed in the cleanup view",
        "se gestiona en la vista de limpieza",
    )
}

pub fn switch_to(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Switch to {name}"),
        Lang::Es => format!("Cambiar a {name}"),
    }
}

pub fn delete_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Delete {name}"),
        Lang::Es => format!("Borrar {name}"),
    }
}

pub fn MERGE_YES() -> &'static str {
    tr("Merge", "Fusionar")
}

/// Merging an ended session (T11 done-when 17): the button, the box and the notes.
pub fn MERGE_SESSION() -> &'static str {
    tr("Merge", "Fusionar")
}
pub fn CANCEL_MERGE() -> &'static str {
    tr("Cancel merge", "Cancelar fusión")
}
pub fn MERGE_MESSAGE() -> &'static str {
    tr("Merge message", "Mensaje de fusión")
}
/// The merge box's action when the metrics ledger is the only uncommitted path; the person presses Merge afterwards.
pub fn COMMIT_LEDGER() -> &'static str {
    tr("Commit the ledger", "Hacer commit del registro")
}
pub fn MERGE_BOX() -> &'static str {
    tr("Merge the session", "Fusionar la sesión")
}
/// Why a merge could not find the session it was asked for.
pub fn MERGE_NO_SESSION() -> &'static str {
    tr(
        "the session is not in this workspace",
        "la sesión no está en este espacio de trabajo",
    )
}

pub fn merge_row_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Merge {name}"),
        Lang::Es => format!("Fusionar {name}"),
    }
}

pub fn merge_now_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Confirm merge of {name}"),
        Lang::Es => format!("Confirmar la fusión de {name}"),
    }
}

pub fn commit_ledger_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Commit the metrics ledger before merging {name}"),
        Lang::Es => format!("Hacer commit del registro de métricas antes de fusionar {name}"),
    }
}

pub fn merge_box_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Merge session {name}"),
        Lang::Es => format!("Fusionar la sesión {name}"),
    }
}

/// What the confirmation of a diverged bring in says.
pub fn merge_diverged(ahead: usize, behind: usize) -> String {
    match lang::current() {
        Lang::En => format!(
            "The branch and its upstream diverged: {ahead} ahead and {behind} behind. Bringing it in makes a merge commit."
        ),
        Lang::Es => format!(
            "La rama y su upstream han divergido: {ahead} por delante y {behind} por detrás. Incorporarla crea un commit de fusión."
        ),
    }
}

fn git_action(action: Option<&GitAction>) -> &'static str {
    match action {
        Some(GitAction::Fetch) => FETCH(),
        Some(GitAction::BringIn | GitAction::MergeDiverged) => BRING_IN(),
        Some(GitAction::Push) => PUSH(),
        Some(GitAction::AbortMerge) => ABORT_MERGE(),
        Some(GitAction::Switch(_) | GitAction::SwitchRemote { .. }) => SWITCH(),
        Some(GitAction::CreateBranch(_)) => CREATE_BRANCH(),
        Some(GitAction::DeleteBranch(_)) => DELETE_BRANCH(),
        Some(GitAction::BringInProtected) => BRING_IN_PROTECTED(),
        Some(GitAction::UndoMerge) => UNDO_MERGE(),
        Some(GitAction::Check) => RUN_CHECK(),
        Some(GitAction::MergeSession { .. }) => MERGE_SESSION(),
        Some(GitAction::CommitLedger { .. }) => COMMIT_LEDGER(),
        None => tr("Trust", "Confiar"),
    }
}

pub fn git_running(action: &GitAction) -> String {
    let name = git_action(Some(action));
    match lang::current() {
        Lang::En => format!("{name} running\u{2026}"),
        Lang::Es => format!("{name} en curso\u{2026}"),
    }
}

pub fn git_result(result: &GitResult) -> String {
    let name = git_action(result.action.as_ref());
    match &result.failure {
        None => match lang::current() {
            Lang::En => format!("{name} done"),
            Lang::Es => format!("{name} hecho"),
        },
        Some(why) => match lang::current() {
            Lang::En => format!("{name} failed: {why}"),
            Lang::Es => format!("{name} falló: {why}"),
        },
    }
}

/// Why a git job failed, from the last lines it printed, hints apart.
pub fn job_failed(lines: &[String]) -> String {
    let mut said: Vec<&str> = lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty() && !line.starts_with("hint:"))
        .collect();
    let first = said.len().saturating_sub(4);
    said.drain(..first);
    if said.is_empty() {
        tr("git said nothing", "git no dijo nada").to_owned()
    } else {
        said.join(" \u{b7} ")
    }
}

/// The header's button that opens the workspace's changes.
pub fn change_count(count: usize) -> String {
    match (lang::current(), count) {
        (Lang::En, 1) => "1 change".to_owned(),
        (Lang::En, _) => format!("{count} changes"),
        (Lang::Es, 1) => "1 cambio".to_owned(),
        (Lang::Es, _) => format!("{count} cambios"),
    }
}

/// The workspace Changes view's button back to the file view, and the region's name (T11 done-when 13).
pub fn CLOSE_CHANGES() -> &'static str {
    tr("Back to the file", "Volver al archivo")
}
pub fn WORKSPACE_CHANGES() -> &'static str {
    tr("Workspace changes", "Cambios del espacio de trabajo")
}

/// The Pull requests view (T12 B3a): the header's button, the view's name, the switch, the rows and their words.
pub fn PULLS_BUTTON() -> &'static str {
    tr("Pull requests", "Pull requests")
}
/// The same, cut short where the header has no room (untrusted, merge in progress).
pub fn PULLS_BUTTON_SHORT() -> &'static str {
    tr("PRs", "PRs")
}
/// The header's button when the branch has an open pull request.
pub fn pulls_button_branch(number: u64) -> String {
    format!("PR #{number}")
}
pub fn PULLS_VIEW() -> &'static str {
    tr("Pull requests", "Pull requests")
}
pub fn PULLS_BACK() -> &'static str {
    tr("Back to the file", "Volver al archivo")
}
pub fn PULLS_OPEN() -> &'static str {
    tr("Open", "Abiertas")
}
pub fn PULLS_CLOSED() -> &'static str {
    tr("Closed", "Cerradas")
}
pub fn PULLS_OPEN_NAME() -> &'static str {
    tr(
        "Show the open pull requests",
        "Mostrar las pull requests abiertas",
    )
}
pub fn PULLS_CLOSED_NAME() -> &'static str {
    tr(
        "Show the closed and merged pull requests",
        "Mostrar las pull requests cerradas y fusionadas",
    )
}
pub fn PULLS_REFRESH() -> &'static str {
    tr("Refresh", "Actualizar")
}
pub fn PULLS_REFRESH_NAME() -> &'static str {
    tr("Refresh the pull requests", "Actualizar las pull requests")
}
pub fn PULLS_SELECT() -> &'static str {
    tr("Select a pull request", "Elige una pull request")
}
pub fn PULLS_DETAIL() -> &'static str {
    tr("Pull request detail", "Detalle de la pull request")
}
pub fn PULLS_READING() -> &'static str {
    tr(
        "Reading pull requests\u{2026}",
        "Leyendo pull requests\u{2026}",
    )
}
pub fn PULLS_NONE_OPEN() -> &'static str {
    tr("No open pull requests", "Sin pull requests abiertas")
}
pub fn PULLS_NONE_CLOSED() -> &'static str {
    tr(
        "No closed or merged pull requests",
        "Sin pull requests cerradas ni fusionadas",
    )
}
/// The row of the current branch's pull request.
pub fn PULLS_CURRENT() -> &'static str {
    tr("\u{25c6} current branch", "\u{25c6} rama actual")
}
pub fn PULLS_DRAFT() -> &'static str {
    tr("draft", "borrador")
}
pub fn PULLS_BROWSER() -> &'static str {
    tr("Open in browser", "Abrir en el navegador")
}
/// The list's note when the last read failed and what is listed is the one before (or nothing).
pub fn pulls_read_failed(why: &str) -> String {
    match lang::current() {
        Lang::En => format!("The last read failed: {why}"),
        Lang::Es => format!("La última lectura falló: {why}"),
    }
}
pub fn pull_number(number: u64) -> String {
    format!("#{number}")
}
pub fn pull_by(author: &str) -> String {
    match lang::current() {
        Lang::En => format!("by {author}"),
        Lang::Es => format!("por {author}"),
    }
}
pub fn pull_branches(head: &str, base: &str) -> String {
    format!("{head} \u{2192} {base}")
}
pub fn pull_state(state: gvade_core::github::pulls::PullState) -> &'static str {
    use gvade_core::github::pulls::PullState;
    match state {
        PullState::Open => tr("open", "abierta"),
        PullState::Closed => tr("closed", "cerrada"),
        PullState::Merged => tr("merged", "fusionada"),
    }
}
/// The checks of a pull request as glyph and words, never colour alone.
pub fn pull_checks(checks: &gvade_core::github::pulls::CheckSummary) -> String {
    let es = lang::current() == Lang::Es;
    if checks.total() == 0 {
        tr("\u{2013} no checks", "\u{2013} sin comprobaciones").to_owned()
    } else if checks.failed > 0 {
        let (failed, total) = (checks.failed, checks.total());
        if es {
            format!("\u{2717} {failed} de {total} fallando")
        } else {
            format!("\u{2717} {failed} of {total} failing")
        }
    } else if checks.pending > 0 {
        let (pending, total) = (checks.pending, checks.total());
        if es {
            format!("\u{25cb} {pending} de {total} pendientes")
        } else {
            format!("\u{25cb} {pending} of {total} pending")
        }
    } else {
        let passed = checks.passed + checks.skipped;
        if es {
            format!("\u{2713} {passed} correctas")
        } else {
            format!("\u{2713} {passed} passing")
        }
    }
}
/// The review decision as glyph and words.
pub fn pull_review(review: gvade_core::github::pulls::ReviewDecision) -> &'static str {
    use gvade_core::github::pulls::ReviewDecision;
    match review {
        ReviewDecision::Approved => tr("\u{2713} approved", "\u{2713} aprobada"),
        ReviewDecision::ChangesRequested => {
            tr("\u{2717} changes requested", "\u{2717} cambios solicitados")
        }
        ReviewDecision::ReviewRequired => {
            tr("\u{25cb} review required", "\u{25cb} revisión requerida")
        }
        ReviewDecision::None => tr(
            "\u{2013} no review decision",
            "\u{2013} sin decisión de revisión",
        ),
    }
}
/// The spoken name of a row, which shows its detail.
pub fn pull_row_name(number: u64) -> String {
    match lang::current() {
        Lang::En => format!("Show pull request #{number}"),
        Lang::Es => format!("Mostrar la pull request #{number}"),
    }
}
pub fn PULLS_DETAIL_BACK() -> &'static str {
    tr("Back to the list", "Volver a la lista")
}
pub fn PULLS_DETAIL_READING() -> &'static str {
    tr(
        "Reading the pull request\u{2026}",
        "Leyendo la pull request\u{2026}",
    )
}
pub fn PULLS_NO_DESCRIPTION() -> &'static str {
    tr("No description", "Sin descripción")
}
pub fn PULLS_DESCRIPTION() -> &'static str {
    tr("Description", "Descripción")
}
pub fn PULLS_NO_CHECKS() -> &'static str {
    tr("No checks", "Sin comprobaciones")
}
pub fn pull_checks_title(count: usize) -> String {
    match lang::current() {
        Lang::En => format!("Checks ({count})"),
        Lang::Es => format!("Comprobaciones ({count})"),
    }
}
pub fn pull_commits_title(count: usize) -> String {
    format!("Commits ({count})")
}
pub fn pull_files_title(count: usize) -> String {
    match lang::current() {
        Lang::En => format!("Changed files ({count})"),
        Lang::Es => format!("Archivos cambiados ({count})"),
    }
}
/// One check: glyph, name, state in words and how long it took.
pub fn pull_check_line(check: &gvade_core::github::pulls::Check) -> String {
    use gvade_core::github::pulls::CheckState;
    let glyph = match check.state {
        CheckState::Passed => "\u{2713}",
        CheckState::Failed => "\u{2717}",
        CheckState::Pending => "\u{25cb}",
        CheckState::Skipped => "\u{2013}",
    };
    let took = check
        .seconds
        .map(|seconds| format!(", {}", pull_duration(seconds)))
        .unwrap_or_default();
    format!("{glyph} {}: {}{took}", check.name, check_state(check.state))
}
pub fn pull_duration(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{}h {}m", seconds / 3600, seconds % 3600 / 60)
    } else if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
}
pub fn pull_commit_line(commit: &gvade_core::github::pulls::Commit) -> String {
    let short: String = commit.sha.chars().take(7).collect();
    format!("{short} {}", commit.headline)
}
pub fn pull_file_line(file: &gvade_core::github::pulls::ChangedFile) -> String {
    format!(
        "{} +{} \u{2212}{}",
        file.path, file.additions, file.deletions
    )
}
/// Whether the pull request conflicts with its base, as glyph and words.
pub fn pull_mergeable(mergeable: gvade_core::github::pulls::Mergeable) -> &'static str {
    use gvade_core::github::pulls::Mergeable;
    match mergeable {
        Mergeable::Clean => tr(
            "\u{2713} no conflicts with the base",
            "\u{2713} sin conflictos con la base",
        ),
        Mergeable::Conflicting => tr(
            "\u{2717} conflicts with the base",
            "\u{2717} conflictos con la base",
        ),
        Mergeable::Unknown => tr(
            "\u{25cb} conflicts not known yet",
            "\u{25cb} conflictos aún desconocidos",
        ),
    }
}
/// The detail's note when its last read failed and what is shown is the one before (or nothing), with its time.
pub fn pull_detail_failed(why: &str, last_read: Option<&str>) -> String {
    match (lang::current(), last_read) {
        (Lang::En, Some(at)) => format!("The last read failed: {why}. Shown as read at {at}."),
        (Lang::En, None) => format!("The last read failed: {why}"),
        (Lang::Es, Some(at)) => {
            format!("La última lectura falló: {why}. Se muestra lo leído a las {at}.")
        }
        (Lang::Es, None) => format!("La última lectura falló: {why}"),
    }
}
/// The spoken name of a row's Open in browser button.
pub fn pull_browser_name(number: u64) -> String {
    match lang::current() {
        Lang::En => format!("Open pull request #{number} in the browser"),
        Lang::Es => format!("Abrir la pull request #{number} en el navegador"),
    }
}

/// The commits to push and to bring in.
pub fn ahead_behind(ahead: usize, behind: usize) -> String {
    format!("\u{2191}{ahead} \u{2193}{behind}")
}

/// [`ahead_behind`] in words, for assistive technology.
pub fn ahead_behind_spoken(upstream: &str, ahead: usize, behind: usize) -> String {
    match lang::current() {
        Lang::En => format!("{ahead} ahead and {behind} behind {upstream}"),
        Lang::Es => format!("{ahead} por delante y {behind} por detrás de {upstream}"),
    }
}

/// A workspace still being scanned.
pub fn LOADING() -> &'static str {
    tr("loading", "cargando")
}
/// A workspace `git` could not check.
pub fn UNVERIFIED() -> &'static str {
    tr("not verified", "sin verificar")
}

/// The name of the button that closes the workspace `name`.
pub fn close_workspace(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Close {name}"),
        Lang::Es => format!("Cerrar {name}"),
    }
}

/// The mark of a recent repository that is gone.
pub fn MISSING() -> &'static str {
    tr("missing", "no encontrado")
}
/// A recent list with nothing in it.
pub fn NO_RECENT() -> &'static str {
    tr("Nothing opened yet.", "Aún no se ha abierto nada.")
}
/// A repos folder still being listed.
pub fn READING() -> &'static str {
    tr("Reading the folder\u{2026}", "Leyendo la carpeta\u{2026}")
}
/// A repos folder with nothing to list.
pub fn NO_REPOS() -> &'static str {
    tr(
        "No other repositories here.",
        "No hay otros repositorios aquí.",
    )
}
/// A filter that leaves a section empty.
pub fn NO_MATCH() -> &'static str {
    tr(
        "No name matches the filter.",
        "Ningún nombre coincide con el filtro.",
    )
}
/// A repository with no commits.
pub fn NO_COMMITS() -> &'static str {
    tr("no commits", "sin commits")
}

/// The header of the section of a repos folder.
pub fn repos_in(folder: &Path) -> String {
    let folder = folder.display();
    match lang::current() {
        Lang::En => format!("Repos in {folder}"),
        Lang::Es => format!("Repos en {folder}"),
    }
}

/// The branch, or the short sha of a detached `HEAD`.
pub fn head(head: &Head) -> String {
    match head {
        Head::Branch(name) => name.clone(),
        Head::Detached(sha) => match lang::current() {
            Lang::En => format!("detached at {sha}"),
            Lang::Es => format!("desacoplado en {sha}"),
        },
    }
}

/// How long ago, with its unit.
pub fn ago(time: RelativeTime) -> String {
    let es = lang::current() == Lang::Es;
    let (one, many) = match (time.unit, es) {
        (TimeUnit::Second, _) => ("s", "s"),
        (TimeUnit::Minute, _) => ("min", "min"),
        (TimeUnit::Hour, _) => ("h", "h"),
        (TimeUnit::Day, false) => ("day", "days"),
        (TimeUnit::Day, true) => ("día", "días"),
        (TimeUnit::Week, false) => ("week", "weeks"),
        (TimeUnit::Week, true) => ("semana", "semanas"),
        (TimeUnit::Month, false) => ("month", "months"),
        (TimeUnit::Month, true) => ("mes", "meses"),
        (TimeUnit::Year, false) => ("year", "years"),
        (TimeUnit::Year, true) => ("año", "años"),
    };
    let unit = if time.count == 1 { one } else { many };
    if es {
        format!("hace {} {unit}", time.count)
    } else {
        format!("{} {unit} ago", time.count)
    }
}

// The tree and the file view.
pub fn FOLDER_OPEN_MARK() -> &'static str {
    "▾"
}
pub fn FOLDER_CLOSED_MARK() -> &'static str {
    "▸"
}
pub fn NO_FILES() -> &'static str {
    tr("No files", "Sin archivos")
}

/// The glyph beside a changed row's letter, so that the mark never rests on colour alone (T11 done-when 15).
pub fn mark_glyph(mark: Mark) -> &'static str {
    match mark {
        Mark::Modified => "●",
        Mark::Added => "+",
        Mark::Deleted => "−",
        Mark::Renamed => "→",
        Mark::Untracked => "◌",
        Mark::Conflicted => "!",
    }
}

/// What a screen reader says of a mark.
pub fn mark_word(mark: Mark) -> &'static str {
    match mark {
        Mark::Modified => tr("modified", "modificado"),
        Mark::Added => tr("added", "añadido"),
        Mark::Deleted => tr("deleted", "borrado"),
        Mark::Renamed => tr("renamed", "renombrado"),
        Mark::Untracked => tr("untracked", "sin seguimiento"),
        Mark::Conflicted => tr("conflicted", "en conflicto"),
    }
}

/// The name of a tree row for assistive technology: a folder says what it holds, a file how it changed.
pub fn tree_row_name(name: &str, mark: Option<Mark>, folder: bool) -> String {
    match (mark, folder) {
        (None, _) => name.to_owned(),
        (Some(mark), false) => format!("{name}, {}", mark_word(mark)),
        (Some(mark), true) => match lang::current() {
            Lang::En => format!("{name}, holds changes ({})", mark_word(mark)),
            Lang::Es => format!("{name}, contiene cambios ({})", mark_word(mark)),
        },
    }
}
pub fn NOTHING_OPEN() -> &'static str {
    tr(
        "Choose a file in the tree to see it here.",
        "Elige un archivo del árbol para verlo aquí.",
    )
}
pub fn TRUNCATED() -> &'static str {
    tr(
        "This file is too large: only its beginning is shown.",
        "Este archivo es demasiado grande: solo se muestra el principio.",
    )
}
pub fn LOSSY() -> &'static str {
    tr(
        "This file is not valid UTF-8: some characters are replaced.",
        "Este archivo no es UTF-8 válido: algunos caracteres están sustituidos.",
    )
}
pub fn FILE_TEXT() -> &'static str {
    tr("File contents", "Contenido del archivo")
}
pub fn CLOSE() -> &'static str {
    tr("Close", "Cerrar")
}
pub fn REMOVE_FROM_RECENT() -> &'static str {
    tr("Remove from recent", "Quitar de recientes")
}

/// What a binary file of `size` bytes shows.
pub fn binary_file(size: u64) -> String {
    let unit = if size == 1 { "byte" } else { "bytes" };
    match lang::current() {
        Lang::En => format!("Binary file of {size} {unit}: its contents are not shown."),
        Lang::Es => format!("Archivo binario de {size} {unit}: no se muestra su contenido."),
    }
}

// The workflow band (T5).
/// The workflow band, for assistive technology.
pub fn WORKFLOW_BAND() -> &'static str {
    tr("Workflow state", "Estado del workflow")
}
/// The button that opens the band to every field.
pub fn BAND_OPEN() -> &'static str {
    tr("Show details", "Mostrar detalles")
}
/// The button that folds the band to one line.
pub fn BAND_FOLD() -> &'static str {
    tr("Hide details", "Ocultar detalles")
}
/// The band of a repository whose log has nothing to show on the line.
pub fn BAND_EMPTY() -> &'static str {
    tr("Workflow", "Workflow")
}
/// The part of the band that holds every field, with its own scroll.
pub fn BAND_DETAILS() -> &'static str {
    tr("Workflow details", "Detalles del workflow")
}
pub fn TASK() -> &'static str {
    tr("Task", "Tarea")
}
pub fn NEXT_STEP() -> &'static str {
    tr("Next step", "Siguiente paso")
}
pub fn CHECK() -> &'static str {
    tr("Check", "Comprobación")
}
pub fn LAST_STABLE_POINT() -> &'static str {
    tr("Last stable point", "Último punto estable")
}
pub fn BRANCHES() -> &'static str {
    tr("Branches", "Ramas")
}
pub fn OPEN_QUESTIONS() -> &'static str {
    tr("Open questions", "Preguntas abiertas")
}
pub fn NOTICES() -> &'static str {
    tr("Notices", "Avisos")
}
pub fn PENDING() -> &'static str {
    tr("Pending", "Pendientes")
}

/// "1 open question", "3 open questions".
pub fn open_questions(count: usize) -> String {
    match (lang::current(), count) {
        (Lang::En, 1) => "1 open question".to_owned(),
        (Lang::En, _) => format!("{count} open questions"),
        (Lang::Es, 1) => "1 pregunta abierta".to_owned(),
        (Lang::Es, _) => format!("{count} preguntas abiertas"),
    }
}

/// "4 pending".
pub fn pending(count: usize) -> String {
    match (lang::current(), count) {
        (Lang::Es, 1) => "1 pendiente".to_owned(),
        (Lang::Es, _) => format!("{count} pendientes"),
        (Lang::En, _) => format!("{count} pending"),
    }
}

/// The button that answers a question with `ok`.
pub fn ANSWER_OK() -> &'static str {
    tr("ok", "ok")
}
/// The button that answers a question with what its field holds.
pub fn ANSWER() -> &'static str {
    tr("Answer", "Responder")
}
/// What the empty field of a question reads.
pub fn ANSWER_FIELD() -> &'static str {
    tr("Your answer", "Tu respuesta")
}

/// The name, for assistive technology, of the `ok` button of the question `id`.
pub fn answer_ok(id: &str) -> String {
    format!("{} {id}", ANSWER_OK())
}

/// The name, for assistive technology, of the answer field of the question `id`.
pub fn answer_field(id: &str) -> String {
    match lang::current() {
        Lang::En => format!("{} to {id}", ANSWER_FIELD()),
        Lang::Es => format!("{} a {id}", ANSWER_FIELD()),
    }
}

/// The name, for assistive technology, of the `Answer` button of the question `id`.
pub fn answer_button(id: &str) -> String {
    format!("{} {id}", ANSWER())
}

/// The notice of a refused answer to the question `number` of the workspace `name`.
pub fn not_answered(name: &str, number: u64, error: &AnswerError) -> String {
    let why = answer_error(error);
    match lang::current() {
        Lang::En => format!("Q-{number} of {name} was not answered: {why}."),
        Lang::Es => format!("Q-{number} de {name} no se respondió: {why}."),
    }
}

/// Why an answer was refused, as plain text on one line.
pub fn answer_error(error: &AnswerError) -> String {
    let file = |path: &str, problem: Problem| {
        let notice = Notice {
            source: Source::Questions,
            path: path.to_owned(),
            problem,
        };
        workflow_notice(&notice, &one_line(path))
    };
    match error {
        AnswerError::BadDate { date } => match lang::current() {
            Lang::En => format!("{date:?} is not a date written YYYY-MM-DD"),
            Lang::Es => format!("{date:?} no es una fecha escrita AAAA-MM-DD"),
        },
        AnswerError::EmptyAnswer => {
            tr("the answer is empty", "la respuesta está vacía").to_string()
        }
        AnswerError::Config(notice) => workflow_notice(notice, &one_line(&notice.path)),
        AnswerError::OutsideRoot { path } => file(path, Problem::OutsideRoot),
        AnswerError::Missing { path } => file(path, Problem::Missing),
        AnswerError::Unreadable { path, why } => file(path, Problem::Unreadable(why.clone())),
        AnswerError::NotUtf8 { path } => file(path, Problem::NotUtf8),
        AnswerError::TooLarge { path } => file(path, Problem::TooLarge),
        AnswerError::RepeatedId { id } => match lang::current() {
            Lang::En => format!("{id} appears twice in the questions file"),
            Lang::Es => format!("{id} aparece dos veces en el archivo de preguntas"),
        },
        AnswerError::BadStatus { id, status } => {
            let status = one_line(status);
            match lang::current() {
                Lang::En => format!(
                    "{id} has the status \"{status}\", which is not open, answered or accepted-risk"
                ),
                Lang::Es => format!(
                    "{id} tiene el estado \"{status}\", que no es open, answered ni accepted-risk"
                ),
            }
        }
        AnswerError::UnknownQuestion { id } => match lang::current() {
            Lang::En => format!("{id} does not exist"),
            Lang::Es => format!("{id} no existe"),
        },
        AnswerError::NotOpen { id, status } => match lang::current() {
            Lang::En => format!("{id} is already {status}"),
            Lang::Es => format!("{id} ya está {status}"),
        },
        AnswerError::Locked { seconds } => match lang::current() {
            Lang::En => format!("another writer held the questions lock for {seconds} s"),
            Lang::Es => {
                format!("otro proceso mantuvo el bloqueo de las preguntas durante {seconds} s")
            }
        },
        AnswerError::Write { path, why } => {
            let path = one_line(path);
            match lang::current() {
                Lang::En => format!("{path} could not be written: {why}"),
                Lang::Es => format!("No se pudo escribir {path}: {why}"),
            }
        }
    }
}

/// A text that is shown on one line: every control character, the line breaks and tabs among them, is a space.
pub(crate) fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// A workflow source that gave nothing, as plain text: "Log docs/handoff.md: does not exist". `path` is the configured
/// path already made one line by the caller.
pub fn workflow_notice(notice: &Notice, path: &str) -> String {
    let source = match notice.source {
        Source::Config => tr("Workflow settings", "Ajustes del workflow"),
        Source::Log => tr("Log", "Registro"),
        Source::Questions => tr("Questions", "Preguntas"),
        Source::Pending => tr("Pending", "Pendientes"),
    };
    // The reasons come from the system or from serde, which quotes with backticks.
    let problem = match &notice.problem {
        Problem::Missing => tr("does not exist", "no existe").to_string(),
        Problem::Unreadable(why) => {
            let why = why.replace('`', "");
            match lang::current() {
                Lang::En => format!("could not be read: {why}"),
                Lang::Es => format!("no se pudo leer: {why}"),
            }
        }
        Problem::NotUtf8 => tr("is not UTF-8 text", "no es texto UTF-8").to_string(),
        Problem::TooLarge => match lang::current() {
            Lang::En => format!("is over the {SOURCE_LIMIT} byte limit"),
            Lang::Es => format!("supera el límite de {SOURCE_LIMIT} bytes"),
        },
        Problem::OutsideRoot => tr(
            "is outside the workspace and is not read",
            "está fuera del espacio de trabajo y no se lee",
        )
        .to_string(),
        Problem::Unparseable(why) => {
            let why = why.replace('`', "");
            match lang::current() {
                Lang::En => format!("cannot be used: {why}"),
                Lang::Es => format!("no se puede usar: {why}"),
            }
        }
        Problem::NoStateSection => tr(
            "has no state section (Current state, Estado actual or Status)",
            "no tiene sección de estado (Current state, Estado actual o Status)",
        )
        .to_string(),
        Problem::NoStateTable => tr(
            "has a state section but no table in it",
            "tiene una sección de estado pero sin tabla",
        )
        .to_string(),
    };
    format!("{source} {path}: {problem}")
}

/// The window's title: the app's name, and how many sessions wait for the person when some do.
pub fn window_title(app: &str, needing_input: usize) -> String {
    if needing_input == 0 {
        app.to_owned()
    } else {
        format!("({needing_input}) {app}")
    }
}

/// The accessible name of a session's state in the sidebar; the icon is never the only sign.
pub fn session_state(shown: crate::sessions::Shown) -> &'static str {
    use crate::sessions::Shown;
    match shown {
        Shown::Working => tr("working", "trabajando"),
        Shown::NeedsInput => tr("needs input", "necesita respuesta"),
        Shown::Idle => tr("idle", "inactiva"),
        Shown::Ended => tr("ended", "terminada"),
        Shown::Failed => tr("failed", "fallida"),
    }
}

/// How many sessions of a workspace run.
pub fn running_sessions(count: usize) -> String {
    match lang::current() {
        Lang::En => format!("{count} running"),
        Lang::Es => format!("{count} en ejecución"),
    }
}

/// The sidebar entry that opens the new-session dialog of a workspace.
pub fn new_session_in(workspace: &str) -> String {
    match lang::current() {
        Lang::En => format!("New session in {workspace}"),
        Lang::Es => format!("Nueva sesión en {workspace}"),
    }
}

pub fn CLEANUP_SIGN() -> &'static str {
    tr("Clean up sessions", "Limpiar sesiones")
}
pub fn CLEANUP_DIALOG() -> &'static str {
    tr("Clean up sessions", "Limpiar sesiones")
}
pub fn CLEANUP_LOADING() -> &'static str {
    tr(
        "Reading the sessions\u{2026}",
        "Leyendo las sesiones\u{2026}",
    )
}
pub fn CLEANUP_NONE() -> &'static str {
    tr("No ended sessions.", "No hay sesiones terminadas.")
}
pub fn CLEANUP_UNRECORDED() -> &'static str {
    tr(
        "Worktrees no session recorded",
        "Worktrees que ninguna sesión registró",
    )
}
pub fn CLEANUP_CLOSE() -> &'static str {
    tr("Close", "Cerrar")
}
pub fn CLEANUP_REMOVE() -> &'static str {
    tr("Remove", "Quitar")
}
pub fn CLEANUP_CHANGES() -> &'static str {
    tr("View changes", "Ver cambios")
}
pub fn CLEANUP_FORCE() -> &'static str {
    tr("Remove anyway", "Quitar de todos modos")
}
pub fn CLEANUP_FORGET() -> &'static str {
    tr("Forget", "Olvidar")
}
pub fn CLEANUP_UNLOCK() -> &'static str {
    tr("Unlock", "Desbloquear")
}
pub fn CLEANUP_STALE() -> &'static str {
    tr(
        "Locks left by a gvade that is no longer running",
        "Bloqueos dejados por un gvade que ya no se ejecuta",
    )
}

/// The Forget button of one session whose worktree is gone, for assistive technology.
pub fn cleanup_forget_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Forget {name}"),
        Lang::Es => format!("Olvidar {name}"),
    }
}

/// A Forget that did not happen: the worktree is there again, or cannot be told.
pub fn cleanup_not_forgotten(name: &str) -> String {
    match lang::current() {
        Lang::En => {
            format!("{name} was not forgotten: its worktree is there, or it cannot be told.")
        }
        Lang::Es => format!("{name} no se olvidó: su worktree sigue ahí o no se puede saber."),
    }
}

/// A Forget refused because git's entry is locked; a stale `gvade` lock is unlocked first, from the list below.
pub fn cleanup_forget_locked(name: &str, reason: Option<&str>, stale: bool) -> String {
    let reason = reason.unwrap_or(tr("no reason given", "sin motivo indicado"));
    match (lang::current(), stale) {
        (Lang::En, true) => format!(
            "{name} was not forgotten: its worktree is locked ({reason}); unlock that stale lock first."
        ),
        (Lang::En, false) => {
            format!("{name} was not forgotten: its worktree is locked ({reason}).")
        }
        (Lang::Es, true) => format!(
            "{name} no se olvidó: su worktree está bloqueado ({reason}); desbloquea antes ese bloqueo obsoleto."
        ),
        (Lang::Es, false) => format!("{name} no se olvidó: su worktree está bloqueado ({reason})."),
    }
}

/// One stale lock: the worktree and the pid of which no gvade is seen running here (another pid namespace, such as a
/// container, is not seen).
pub fn cleanup_stale(worktree: &std::path::Path, pid: u32) -> String {
    let worktree = worktree.display();
    match lang::current() {
        Lang::En => format!(
            "{worktree} \u{2014} locked by gvade pid {pid}; no gvade with that pid is seen running here"
        ),
        Lang::Es => format!(
            "{worktree} \u{2014} bloqueado por gvade pid {pid}; aquí no se ve en ejecución ningún gvade con ese pid"
        ),
    }
}

/// The Unlock button of one stale lock, for assistive technology.
pub fn cleanup_unlock_named(worktree: &std::path::Path) -> String {
    let worktree = worktree.display();
    match lang::current() {
        Lang::En => format!("Unlock {worktree}"),
        Lang::Es => format!("Desbloquear {worktree}"),
    }
}

/// An unlock that did not happen: the `gvade` the lock names is running again.
pub fn cleanup_holder_running(pid: u32) -> String {
    match lang::current() {
        Lang::En => format!("Not unlocked: gvade pid {pid} is running again."),
        Lang::Es => format!("No se desbloqueó: gvade pid {pid} se está ejecutando de nuevo."),
    }
}

/// An unlock that did not happen: the lock is not the one listed any more.
pub fn cleanup_unlock_refused(reason: Option<&str>) -> String {
    let reason = reason.unwrap_or(tr("no reason given", "sin motivo indicado"));
    match lang::current() {
        Lang::En => format!("Not unlocked: the worktree is locked by another now ({reason})."),
        Lang::Es => {
            format!("No se desbloqueó: el worktree está ahora bloqueado por otro ({reason}).")
        }
    }
}

/// The View changes button of one session, for assistive technology.
pub fn cleanup_changes_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("View changes of {name}"),
        Lang::Es => format!("Ver los cambios de {name}"),
    }
}

/// The Remove button of one session, for assistive technology.
pub fn cleanup_remove_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Remove {name}"),
        Lang::Es => format!("Quitar {name}"),
    }
}

/// Why a session cannot be removed or forgotten while an action on its changes or a commit runs.
pub fn cleanup_busy(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("{name} cannot be removed until the work on its changes ends."),
        Lang::Es => {
            format!("{name} no se puede quitar hasta que termine el trabajo sobre sus cambios.")
        }
    }
}

/// One line under a session of the cleanup view whose terminal is running.
pub fn cleanup_terminal_ends(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("The terminal of {name} is running: it ends first."),
        Lang::Es => format!("La terminal de {name} se está ejecutando: termina primero."),
    }
}

/// The disabled Remove button of a busy session, for assistive technology.
pub fn cleanup_remove_busy_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Remove {name}: off until the work on its changes ends"),
        Lang::Es => {
            format!("Quitar {name}: desactivado hasta que termine el trabajo sobre sus cambios")
        }
    }
}

/// The disabled Remove anyway button of a busy session, for assistive technology.
pub fn cleanup_force_busy_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Remove {name} anyway: off until the work on its changes ends"),
        Lang::Es => format!(
            "Quitar {name} de todos modos: desactivado hasta que termine el trabajo sobre sus cambios"
        ),
    }
}

/// The disabled Forget button of a busy session, for assistive technology.
pub fn cleanup_forget_busy_named(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Forget {name}: off until the work on its changes ends"),
        Lang::Es => {
            format!("Olvidar {name}: desactivado hasta que termine el trabajo sobre sus cambios")
        }
    }
}

fn refusals(reasons: &[gvade_core::session::cleanup::Refusal]) -> String {
    use gvade_core::session::cleanup::Refusal;
    let told: Vec<String> = reasons
        .iter()
        .map(|reason| match reason {
            Refusal::NotMerged => tr(
                "commits that are not in its base",
                "commits que no están en su base",
            )
            .to_owned(),
            Refusal::BaseMissing => tr(
                "its base is gone, so its commits may be nowhere else",
                "su base ya no existe, así que sus commits pueden no estar en ningún otro sitio",
            )
            .to_owned(),
            Refusal::Uncommitted { files } => match lang::current() {
                Lang::En => format!("{files} uncommitted file(s)"),
                Lang::Es => format!("{files} archivo(s) sin commit"),
            },
            Refusal::Unreadable => tr(
                "the worktree cannot be read",
                "el worktree no se puede leer",
            )
            .to_owned(),
            Refusal::Unpushed { commits } => match lang::current() {
                Lang::En => format!("{commits} commit(s) not pushed"),
                Lang::Es => format!("{commits} commit(s) sin subir"),
            },
            Refusal::HeadOnNoBranch => tr(
                "commits in the worktree that no branch has",
                "commits en el worktree que ninguna rama tiene",
            )
            .to_owned(),
            Refusal::BranchNotInHead => tr(
                "a branch that is not in its upstream or the current commit",
                "una rama que no está en su upstream ni en el commit actual",
            )
            .to_owned(),
            Refusal::Locked { reason } => {
                let reason = reason
                    .as_deref()
                    .unwrap_or(tr("no reason given", "sin motivo indicado"));
                match lang::current() {
                    Lang::En => format!("the worktree is locked: {reason}"),
                    Lang::Es => format!("el worktree está bloqueado: {reason}"),
                }
            }
            Refusal::OutsideWorktrees => tr(
                "it is not under .claude/worktrees",
                "no está bajo .claude/worktrees",
            )
            .to_owned(),
            Refusal::NotAGoneWorktree => tr(
                "it is not a worktree whose gitdir is gone",
                "no es un worktree cuyo gitdir ya no existe",
            )
            .to_owned(),
            Refusal::Recorded => {
                tr("a session records it", "una sesión lo tiene registrado").to_owned()
            }
        })
        .collect();
    told.join("; ")
}

/// A removal that did not happen and cannot be forced.
pub fn cleanup_refused(name: &str, reasons: &[gvade_core::session::cleanup::Refusal]) -> String {
    let told = refusals(reasons);
    match lang::current() {
        Lang::En => format!("{name} was not removed: {told}."),
        Lang::Es => format!("{name} no se quitó: {told}."),
    }
}

/// The second confirmation: what would be lost, and where core keeps it (`refs/gvade/removed/`).
pub fn cleanup_confirm(name: &str, reasons: &[gvade_core::session::cleanup::Refusal]) -> String {
    let told = refusals(reasons);
    match lang::current() {
        Lang::En => format!(
            "Removing {name} would lose: {told}. Before removing, git keeps them as refs/gvade/removed/{name} (the \
             branch), {name}-wip (uncommitted changes) and {name}-head (what the worktree has checked out, when it is \
             not the branch tip); if any of those names is taken, they are {name}-2, {name}-2-wip and {name}-2-head, \
             then -3 and so on."
        ),
        Lang::Es => format!(
            "Quitar {name} perdería: {told}. Antes de quitarlo, git los conserva como refs/gvade/removed/{name} (la \
             rama), {name}-wip (cambios sin commit) y {name}-head (lo que el worktree tiene activo, cuando no es la \
             punta de la rama); si alguno de esos nombres está ocupado, son {name}-2, {name}-2-wip y {name}-2-head, \
             luego -3 y así sucesivamente."
        ),
    }
}

/// The sidebar entry that opens the cleanup view of a workspace.
pub fn cleanup_in(workspace: &str) -> String {
    match lang::current() {
        Lang::En => format!("Clean up sessions in {workspace}"),
        Lang::Es => format!("Limpiar sesiones en {workspace}"),
    }
}

/// One ended session in the cleanup view: its branch, base and the three states.
pub fn cleanup_row(name: &str, branch: &str, base: &str, state: &str) -> String {
    match lang::current() {
        Lang::En => format!("{name}: {branch} (base {base}) \u{2014} {state}"),
        Lang::Es => format!("{name}: {branch} (base {base}) \u{2014} {state}"),
    }
}

/// [`cleanup_state`] of a branch that counts as merged through pull request `number` (T12 B5).
pub fn cleanup_state_pulled(
    status: &gvade_core::session::cleanup::CleanupStatus,
    number: u64,
) -> String {
    let plain = cleanup_state(status);
    let (word, by) = match lang::current() {
        Lang::En => ("merged", "merged by PR #"),
        Lang::Es => ("fusionada", "fusionada por la PR #"),
    };
    match plain.strip_prefix(word) {
        Some(rest) => format!("{by}{number}{rest}"),
        None => plain,
    }
}

/// What the cleanup view says when the worktree went but `git branch -d` refused, so the branch stays.
pub fn cleanup_branch_kept(name: &str, reason: &str) -> String {
    match lang::current() {
        Lang::En => format!(
            "{name}: the worktree was removed but the branch was kept, git refused to delete it: {reason}"
        ),
        Lang::Es => format!(
            "{name}: el worktree se quitó pero la rama se conservó, git se negó a borrarla: {reason}"
        ),
    }
}

/// The three states of an ended session, in words.
pub fn cleanup_state(status: &gvade_core::session::cleanup::CleanupStatus) -> String {
    use gvade_core::session::cleanup::{Merged, Uncommitted, Unpushed};
    let merged = match status.merged {
        Merged::Yes => tr("merged", "fusionada").to_owned(),
        Merged::No => tr("not merged", "sin fusionar").to_owned(),
        Merged::BranchMissing => tr("branch gone", "rama desaparecida").to_owned(),
        Merged::BaseMissing => tr("base gone", "base desaparecida").to_owned(),
    };
    let uncommitted = match status.uncommitted {
        Uncommitted::Clean => tr("clean", "limpia").to_owned(),
        Uncommitted::Dirty(n) => match lang::current() {
            Lang::En => format!("{n} uncommitted"),
            Lang::Es => format!("{n} sin commit"),
        },
        Uncommitted::WorktreeMissing => tr("worktree gone", "worktree desaparecido").to_owned(),
        Uncommitted::Unreadable => tr("worktree unreadable", "worktree ilegible").to_owned(),
    };
    let unpushed = match status.unpushed {
        Unpushed::Synced => tr("pushed", "subida").to_owned(),
        Unpushed::Commits(n) => match lang::current() {
            Lang::En => format!("{n} not on upstream"),
            Lang::Es => format!("{n} sin subir al upstream"),
        },
        Unpushed::NoUpstream => tr("no upstream", "sin upstream").to_owned(),
        Unpushed::BranchMissing => tr("branch gone", "rama desaparecida").to_owned(),
    };
    format!("{merged}, {uncommitted}, {unpushed}")
}

/// One worktree no session recorded, marked foreign or orphan.
pub fn cleanup_unrecorded(item: &gvade_core::session::cleanup::Unrecorded) -> String {
    use gvade_core::session::cleanup::UnrecordedKind;
    let mark = match item.kind {
        UnrecordedKind::Foreign => tr("foreign", "ajeno"),
        UnrecordedKind::Orphan => tr("orphan", "huérfano"),
    };
    let branch = item
        .branch
        .as_deref()
        .unwrap_or(tr("no branch", "sin rama"));
    let lock = if item.locked.is_some() {
        tr(", locked", ", bloqueado")
    } else {
        ""
    };
    format!("[{mark}] {} ({branch}){lock}", item.name)
}

pub fn NEW_SESSION_DIALOG() -> &'static str {
    tr("New session", "Nueva sesión")
}
pub fn NEW_SESSION_SIGN() -> &'static str {
    tr("+ New session", "+ Nueva sesión")
}
pub fn SESSION_NAME_FIELD() -> &'static str {
    tr("Session name", "Nombre de la sesión")
}
pub fn SESSION_PROMPT_FIELD() -> &'static str {
    tr("First prompt (optional)", "Primer prompt (opcional)")
}
pub fn CREATE_SESSION() -> &'static str {
    tr("Create", "Crear")
}
pub fn CANCEL() -> &'static str {
    tr("Cancel", "Cancelar")
}
pub fn STARTING_SESSION() -> &'static str {
    tr(
        "Starting the session\u{2026}",
        "Iniciando la sesión\u{2026}",
    )
}
pub fn NO_AGENT() -> &'static str {
    tr(
        "No agent is installed: none of the supported programs is on the PATH.",
        "No hay ningún agente instalado: ninguno de los programas admitidos está en el PATH.",
    )
}

/// The base line of the dialog.
pub fn session_base(base: &str) -> String {
    match lang::current() {
        Lang::En => format!("Base: {base}"),
        Lang::Es => format!("Base: {base}"),
    }
}

/// The agent chosen in the dialog.
pub fn session_agent(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("Agent: {name}"),
        Lang::Es => format!("Agente: {name}"),
    }
}

/// The running cost of a session in the header, or that the agent did not say.
pub fn session_cost(cost: Option<(f64, &str)>) -> String {
    match cost {
        Some((amount, currency)) => {
            let amount = if amount > 0. && amount < 0.000_05 {
                "<0.0001".to_owned()
            } else if amount > 0. && amount < 0.01 {
                format!("{amount:.4}")
            } else {
                format!("{amount:.2}")
            };
            // An ISO 4217 code is written in capitals; anything else is the agent's own word.
            let unit = currency.trim();
            if unit.len() == 3 && unit.chars().all(|c| c.is_ascii_alphabetic()) {
                format!("{amount} {}", unit.to_ascii_uppercase())
            } else if unit.is_empty() {
                amount
            } else {
                format!("{amount} {unit}")
            }
        }
        None => COST_UNKNOWN().to_owned(),
    }
}

/// The pane's warning for an agent that reported a mode in which it approves edits or commands by itself.
pub fn auto_approve_mode(agent: &str, mode: &str) -> String {
    match lang::current() {
        Lang::En => {
            format!("{agent} is in `{mode}` mode, which approves edits or commands without asking")
        }
        Lang::Es => {
            format!("{agent} está en modo `{mode}`, que aprueba ediciones o comandos sin preguntar")
        }
    }
}

pub fn SESSION_NOT_RUNNING() -> &'static str {
    tr(
        "Not running; the transcript is not kept",
        "No se está ejecutando; la transcripción no se conserva",
    )
}
pub fn COST_UNKNOWN() -> &'static str {
    tr("unknown", "desconocido")
}
pub fn SESSION_PANE() -> &'static str {
    tr("Session", "Sesión")
}
pub fn THOUGHT() -> &'static str {
    tr("thinking", "pensando")
}
pub fn PLAN() -> &'static str {
    tr("Plan", "Plan")
}
/// The line that stands for the oldest entries of a long transcript, dropped to keep it bounded.
pub fn history_trimmed(count: usize) -> String {
    match lang::current() {
        Lang::En if count == 1 => "1 older entry dropped".to_owned(),
        Lang::En => format!("{count} older entries dropped"),
        Lang::Es if count == 1 => "1 entrada anterior descartada".to_owned(),
        Lang::Es => format!("{count} entradas anteriores descartadas"),
    }
}

pub fn FOLLOW_END() -> &'static str {
    tr("Jump to the end", "Ir al final")
}
/// The pane's input box, its Send button and its Stop button.
pub fn SESSION_INPUT() -> &'static str {
    tr("Message to the agent", "Mensaje al agente")
}
pub fn SEND() -> &'static str {
    tr("Send", "Enviar")
}
pub fn STOP() -> &'static str {
    tr("Stop", "Parar")
}
/// The permission box: its name for assistive technology and the line saying what the agent asks.
pub fn PERMISSION_BOX() -> &'static str {
    tr("Permission request", "Solicitud de permiso")
}

/// What the permission box says: the request and how many wait behind it.
pub fn permission_ask(title: &str, queued: usize) -> String {
    match queued {
        0 => match lang::current() {
            Lang::En => format!("The agent asks: {title}"),
            Lang::Es => format!("El agente pide: {title}"),
        },
        more => match lang::current() {
            Lang::En => format!("The agent asks: {title} ({more} more waiting)"),
            Lang::Es => format!("El agente pide: {title} ({more} más esperando)"),
        },
    }
}

/// The transcript line of a request a rule or a guard allowed without the person (T8 done-when 11).
pub fn allowed_by(by: &crate::sessions::Resolver, title: &str) -> String {
    match by {
        crate::sessions::Resolver::Rule(rule) => match lang::current() {
            Lang::En => format!("Allowed by `{rule}`: {title}"),
            Lang::Es => format!("Permitido por `{rule}`: {title}"),
        },
        crate::sessions::Resolver::Guard { name, .. } => match lang::current() {
            Lang::En => format!("Allowed by guard `{name}`: {title}"),
            Lang::Es => format!("Permitido por el guard `{name}`: {title}"),
        },
    }
}

/// The transcript line of a request a rule or a guard denied without the person (T8 done-when 11).
pub fn denied_by(by: &crate::sessions::Resolver, title: &str) -> String {
    match by {
        crate::sessions::Resolver::Rule(rule) => match lang::current() {
            Lang::En => format!("Denied by `{rule}`: {title}"),
            Lang::Es => format!("Denegado por `{rule}`: {title}"),
        },
        crate::sessions::Resolver::Guard { name, message } => denied_by_guard(name, message, title),
    }
}

/// The transcript line of a request a guard denied (T8 done-when 4): its name, what it said and the request.
pub fn denied_by_guard(name: &str, message: &str, title: &str) -> String {
    match lang::current() {
        Lang::En => format!("Denied by guard `{name}`: {message} ({title})"),
        Lang::Es => format!("Denegado por el guard `{name}`: {message} ({title})"),
    }
}

/// Why the permission box asks the person, under the request.
pub fn ask_reason(reason: &crate::sessions::AskReason) -> String {
    use crate::sessions::AskReason;
    match reason {
        AskReason::NoRule => tr(
            "No rule covers this request.",
            "Ninguna regla cubre esta solicitud.",
        )
        .to_owned(),
        AskReason::AskRule(rule) => match lang::current() {
            Lang::En => format!("The rule `{rule}` asks you."),
            Lang::Es => format!("La regla `{rule}` te lo pregunta."),
        },
        AskReason::NoAllowOnce(rule) => match lang::current() {
            Lang::En => {
                format!("The rule `{rule}` allows it, but the agent offers no allow-once option.")
            }
            Lang::Es => format!(
                "La regla `{rule}` lo permite, pero el agente no ofrece la opción de permitir una vez."
            ),
        },
        AskReason::Unmapped => tr(
            "No rule reads this kind of request.",
            "Ninguna regla lee este tipo de solicitud.",
        )
        .to_owned(),
        AskReason::NotChecked => tr(
            "Rules and guards not checked.",
            "Reglas y guards sin comprobar.",
        )
        .to_owned(),
        AskReason::GuardAsk { guard, message } => guard_asks(guard, message),
    }
}

/// Why the permission box asks the person when a guard asks (T8 done-when 4): its name and what it said.
pub fn guard_asks(name: &str, message: &str) -> String {
    match lang::current() {
        Lang::En => format!("The guard `{name}` asks you: {message}"),
        Lang::Es => format!("El guard `{name}` te lo pregunta: {message}"),
    }
}

/// The permission box's "Always" button (T8 done-when 12).
pub fn PERMISSION_ALWAYS() -> &'static str {
    tr("Always", "Siempre")
}

/// What the "Always" button does, for screen readers: the rule it adds.
pub fn permission_always(rule: &str) -> String {
    match lang::current() {
        Lang::En => format!("Always: allow once and add `{rule}` to your own rules"),
        Lang::Es => format!("Siempre: permitir una vez y añadir `{rule}` a tus propias reglas"),
    }
}

/// The notice when "Always" could not write its rule; the agent was still allowed once.
pub fn always_not_saved(rule: &str, error: &str) -> String {
    match lang::current() {
        Lang::En => {
            format!("`{rule}` was not saved to your rules ({error}); the request was allowed once")
        }
        Lang::Es => format!(
            "`{rule}` no se guardó en tus reglas ({error}); la solicitud se permitió una vez"
        ),
    }
}

/// A notice about the approval rules, such as a settings file that could not be read.
pub fn rules_notice(notice: &gvade_core::approval::Notice) -> String {
    match lang::current() {
        Lang::En => format!("Approval rules: {notice}"),
        Lang::Es => format!("Reglas de aprobación: {notice}"),
    }
}

/// A notice about the guards (T8 done-when 4): a settings file not used, a bad hook entry, or a hook that gave no
/// answer; none of them blocks the request.
pub fn guard_notice(notice: &gvade_core::approval::GuardNotice) -> String {
    use gvade_core::approval::GuardNotice;
    match notice {
        GuardNotice::FileSkipped { path, reason } => {
            let path = path.display();
            match lang::current() {
                Lang::En => format!("Guards: {path} skipped ({reason})"),
                Lang::Es => format!("Guards: {path} omitido ({reason})"),
            }
        }
        GuardNotice::NotChecked { path } => {
            let path = path.display();
            match lang::current() {
                Lang::En => {
                    format!("Guards: {path} changed since it was trusted; its guards do not run")
                }
                Lang::Es => format!(
                    "Guards: {path} cambió desde que se confió en él; sus guards no se ejecutan"
                ),
            }
        }
        GuardNotice::BadHook { matcher, reason } => match lang::current() {
            Lang::En => format!("Guards: a hook for `{matcher}` skipped ({reason})"),
            Lang::Es => format!("Guards: un hook de `{matcher}` omitido ({reason})"),
        },
        GuardNotice::TimedOut { guard, seconds } => match lang::current() {
            Lang::En => {
                format!("Guard `{guard}` gave no answer within {seconds} s and was stopped")
            }
            Lang::Es => {
                format!("El guard `{guard}` no respondió en {seconds} s y se detuvo")
            }
        },
        GuardNotice::Failed {
            guard,
            code: Some(code),
            stderr,
        } => {
            let stderr = stderr.trim();
            match lang::current() {
                Lang::En => format!("Guard `{guard}` failed with exit code {code}: {stderr}"),
                Lang::Es => {
                    format!("El guard `{guard}` falló con código de salida {code}: {stderr}")
                }
            }
        }
        GuardNotice::Failed {
            guard,
            code: None,
            stderr,
        } => {
            let stderr = stderr.trim();
            match lang::current() {
                Lang::En => format!("Guard `{guard}` ended by a signal: {stderr}"),
                Lang::Es => format!("El guard `{guard}` terminó por una señal: {stderr}"),
            }
        }
        GuardNotice::NotStarted { guard, error } => match lang::current() {
            Lang::En => format!("Guard `{guard}` could not start: {error}"),
            Lang::Es => format!("El guard `{guard}` no pudo iniciarse: {error}"),
        },
    }
}

/// One option of the permission box, with the key that picks it.
/// Only options 1..9 have a key: the others show their name alone.
pub fn permission_option(number: usize, name: &str) -> String {
    if number <= 9 {
        format!("{number} {name}")
    } else {
        name.to_owned()
    }
}
pub fn TURN_RUNNING() -> &'static str {
    tr(
        "Working; Send waits for the turn to end",
        "Trabajando; Enviar espera a que termine el turno",
    )
}

/// The neutral tag of a tool call's kind.
pub fn tool_kind(kind: gvade_core::agent::acp::ToolKind) -> &'static str {
    use gvade_core::agent::acp::ToolKind;
    match kind {
        ToolKind::Read => tr("read", "leer"),
        ToolKind::Edit => tr("edit", "editar"),
        ToolKind::Delete => tr("delete", "borrar"),
        ToolKind::Move => tr("move", "mover"),
        ToolKind::Search => tr("search", "buscar"),
        ToolKind::Execute => tr("run", "ejecutar"),
        ToolKind::Think => tr("think", "pensar"),
        ToolKind::Fetch => tr("fetch", "traer"),
        ToolKind::SwitchMode => tr("mode", "modo"),
        _ => tr("tool", "herramienta"),
    }
}

/// The icon and the word of a tool call's state.
pub fn tool_status(status: gvade_core::agent::acp::ToolCallStatus) -> (&'static str, &'static str) {
    use gvade_core::agent::acp::ToolCallStatus;
    match status {
        ToolCallStatus::Pending => ("\u{25cb}", tr("pending", "pendiente")),
        ToolCallStatus::InProgress => ("\u{25cf}", tr("running", "en ejecución")),
        ToolCallStatus::Completed => ("\u{2713}", tr("done", "hecha")),
        ToolCallStatus::Failed => ("\u{2717}", tr("failed", "fallida")),
        _ => ("\u{25cb}", tr("pending", "pendiente")),
    }
}

/// The box of a plan item: done, or not yet.
pub const fn plan_box(status: &gvade_core::agent::acp::PlanEntryStatus) -> &'static str {
    use gvade_core::agent::acp::PlanEntryStatus;
    match status {
        PlanEntryStatus::Completed => "\u{2611}",
        _ => "\u{2610}",
    }
}

/// The header line of a session: agent, branch, base and running cost.
pub fn session_facts(agent: &str, branch: &str, base: &str, cost: &str) -> String {
    let facts = format!("{agent} \u{b7} {branch} \u{b7} base {base}");
    if cost.is_empty() {
        facts
    } else {
        match lang::current() {
            Lang::En => format!("{facts} \u{b7} cost {cost}"),
            Lang::Es => format!("{facts} \u{b7} coste {cost}"),
        }
    }
}

/// The close confirmation: what is running and the two answers (T7 done-when 8 and 17).
pub fn close_confirm(name: &str, running: usize) -> String {
    match (lang::current(), running) {
        (Lang::En, 1) => format!(
            "Close {name}? a session has a turn running or waits for an answer; closing ends it. Worktrees and branches stay."
        ),
        (Lang::En, _) => format!(
            "Close {name}? {running} sessions have a turn running or wait for an answer; closing ends it. Worktrees and branches stay."
        ),
        (Lang::Es, 1) => format!(
            "¿Cerrar {name}? Una sesión tiene un turno en curso o espera una respuesta; al cerrar termina. Los worktrees y las ramas se conservan."
        ),
        (Lang::Es, _) => format!(
            "¿Cerrar {name}? {running} sesiones tienen un turno en curso o esperan una respuesta; al cerrar terminan. Los worktrees y las ramas se conservan."
        ),
    }
}
pub fn CLOSE_CONFIRM_DIALOG() -> &'static str {
    tr("Close workspace?", "¿Cerrar el espacio de trabajo?")
}
pub fn CLOSE_YES() -> &'static str {
    tr("Yes, close", "Sí, cerrar")
}
pub fn CLOSE_NO() -> &'static str {
    tr("No, keep it", "No, mantenerlo")
}

/// The exit confirmation: the same ask as closing a workspace, over every open one.
pub fn exit_confirm(running: usize) -> String {
    let app = gvade_core::app_name();
    match (lang::current(), running) {
        (Lang::En, 1) => format!(
            "Exit {app}? a session has a turn running or waits for an answer; exiting ends it. Worktrees and branches stay."
        ),
        (Lang::En, _) => format!(
            "Exit {app}? {running} sessions have a turn running or wait for an answer; exiting ends them. Worktrees and branches stay."
        ),
        (Lang::Es, 1) => format!(
            "¿Salir de {app}? Una sesión tiene un turno en curso o espera una respuesta; al salir termina. Los worktrees y las ramas se conservan."
        ),
        (Lang::Es, _) => format!(
            "¿Salir de {app}? {running} sesiones tienen un turno en curso o esperan una respuesta; al salir terminan. Los worktrees y las ramas se conservan."
        ),
    }
}
pub fn EXIT_CONFIRM_DIALOG() -> &'static str {
    tr("Exit?", "¿Salir?")
}
pub fn EXIT_YES() -> &'static str {
    tr("Yes, exit", "Sí, salir")
}
pub fn EXIT_NO() -> &'static str {
    tr("No, stay", "No, quedarme")
}

// The trust dialog (T8 done-when 10).
pub fn TRUST_DIALOG() -> &'static str {
    tr(
        "Trust this workspace?",
        "¿Confiar en este espacio de trabajo?",
    )
}
pub fn TRUST_NOT_TRUSTED() -> &'static str {
    tr(
        "The agents read these files of the workspace and may run what they name. No session starts here until you trust them.",
        "Los agentes leen estos archivos del espacio de trabajo y pueden ejecutar lo que nombran. No se inicia ninguna sesión aquí hasta que confíes en ellos.",
    )
}
/// What the dialog says of git (Q-284): what runs with git operations and the check, and what the list cannot cover.
pub fn TRUST_GIT() -> &'static str {
    tr(
        "Git operations and the check also run the repo's hooks and the check's commands (build scripts, tests); those commands cannot be hashed, so trusting the workspace trusts them too. No git operation other than status, branches and diffs runs here until you trust it.",
        "Las operaciones de git y la comprobación también ejecutan los hooks del repo y los comandos de la comprobación (scripts de compilación, tests); esos comandos no se pueden calcular con un hash, así que confiar en el espacio de trabajo es confiar también en ellos. Aquí no se ejecuta ninguna operación de git distinta de status, ramas y diffs hasta que confíes en él.",
    )
}
pub fn TRUST_GATE_OFF() -> &'static str {
    tr(
        "there is no trust gate, so no git operation runs here",
        "no hay control de confianza, así que aquí no se ejecuta ninguna operación de git",
    )
}
pub fn TRUST_CHANGED() -> &'static str {
    tr(
        "These files changed since you trusted this workspace. No session starts here until you trust them again.",
        "Estos archivos han cambiado desde que confiaste en este espacio de trabajo. No se inicia ninguna sesión aquí hasta que vuelvas a confiar en ellos.",
    )
}
pub fn TRUST_NO_FILES() -> &'static str {
    tr(
        "No agent file was found in the workspace.",
        "No se encontró ningún archivo de agente en el espacio de trabajo.",
    )
}
pub fn TRUST_GONE() -> &'static str {
    tr(
        "Gone since you trusted it",
        "Ya no existe desde que confiaste en él",
    )
}
pub fn TRUST_WORKTREE() -> &'static str {
    tr(
        "In the session's worktree (checked out from HEAD, where the agent runs)",
        "En el worktree de la sesión (extraído de HEAD, donde se ejecuta el agente)",
    )
}
pub fn TRUST_ACCEPT() -> &'static str {
    tr("Trust and start", "Confiar e iniciar")
}
pub fn TRUST_CANCELLED() -> &'static str {
    tr(
        "Not started: the workspace was not trusted.",
        "No iniciada: no se confió en el espacio de trabajo.",
    )
}
pub fn TRUST_BUSY() -> &'static str {
    tr(
        "Not started: another trust question is open.",
        "No iniciada: hay otra pregunta de confianza abierta.",
    )
}
pub fn TRUST_NO_CONFIG() -> &'static str {
    tr(
        "Not started: there is no config folder to keep the trusted workspaces in.",
        "No iniciada: no hay carpeta de configuración donde guardar los espacios de trabajo de confianza.",
    )
}
pub fn TRUST_NO_HOME() -> &'static str {
    tr(
        "Not started: the home folder, whose agent settings the trust check reads, is unknown.",
        "No iniciada: se desconoce la carpeta personal, cuyos ajustes de agente lee la comprobación de confianza.",
    )
}

/// The workspace the trust dialog is about.
pub fn trust_workspace(workspace: &std::path::Path) -> String {
    let workspace = workspace.display();
    match lang::current() {
        Lang::En => format!("Workspace: {workspace}"),
        Lang::Es => format!("Espacio de trabajo: {workspace}"),
    }
}

/// A file of the trust dialog, with its mark when it differs from the trusted list.
pub fn trust_line(path: &str, change: Option<gvade_core::trust::Change>) -> String {
    use gvade_core::trust::Change;
    match change {
        Some(Change::New) => match lang::current() {
            Lang::En => format!("{path} (new)"),
            Lang::Es => format!("{path} (nuevo)"),
        },
        Some(Change::Changed) => match lang::current() {
            Lang::En => format!("{path} (changed)"),
            Lang::Es => format!("{path} (cambiado)"),
        },
        Some(Change::Gone) => match lang::current() {
            Lang::En => format!("{path} (gone)"),
            Lang::Es => format!("{path} (desaparecido)"),
        },
        None => path.to_owned(),
    }
}

/// A trust check or record that failed: no session starts.
pub fn trust_error(error: &gvade_core::trust::TrustError) -> String {
    match lang::current() {
        Lang::En => format!("Not started: the trust check failed: {error}"),
        Lang::Es => format!("No iniciada: falló la comprobación de confianza: {error}"),
    }
}

/// A start the gate refused whose worktree git would not take back.
pub fn trust_worktree_kept(reason: &str, kept: &str) -> String {
    match lang::current() {
        Lang::En => format!("{reason} Its worktree was not removed: {kept}"),
        Lang::Es => format!("{reason} Su worktree no se quitó: {kept}"),
    }
}

/// The trust file could not be used, so it counted as empty: everything is asked again.
pub fn trust_file_unusable(error: &gvade_core::trust::TrustError) -> String {
    match lang::current() {
        Lang::En => format!("The list of trusted workspaces counted as empty: {error}"),
        Lang::Es => {
            format!("La lista de espacios de trabajo de confianza se contó como vacía: {error}")
        }
    }
}

/// The session pane's tabs (T9 done-when 10): their names and how assistive technology hears the one shown.
pub fn TRANSCRIPT_TAB() -> &'static str {
    tr("Transcript", "Transcripción")
}
pub fn CHANGES_TAB() -> &'static str {
    tr("Changes", "Cambios")
}
pub fn HISTORY_TAB() -> &'static str {
    tr("History", "Historial")
}
pub fn HISTORY_BACK() -> &'static str {
    tr("Back to the history", "Volver al historial")
}
pub fn HISTORY_LOADING() -> &'static str {
    tr(
        "Reading the stored sessions…",
        "Leyendo las sesiones guardadas…",
    )
}
pub fn HISTORY_EMPTY() -> &'static str {
    tr("No stored sessions yet", "Aún no hay sesiones guardadas")
}
pub fn HISTORY_NO_SPEND() -> &'static str {
    "—"
}
pub fn history_tokens(n: u64) -> String {
    format!("{n} tokens")
}
pub fn history_lines_skipped(count: usize) -> String {
    match lang::current() {
        Lang::En if count == 1 => "1 line could not be read".to_owned(),
        Lang::En => format!("{count} lines could not be read"),
        Lang::Es if count == 1 => "No se pudo leer 1 línea".to_owned(),
        Lang::Es => format!("No se pudieron leer {count} líneas"),
    }
}
pub fn history_unreadable(reason: &str) -> String {
    match lang::current() {
        Lang::En => format!("The stored sessions could not be read: {reason}"),
        Lang::Es => format!("No se pudieron leer las sesiones guardadas: {reason}"),
    }
}
pub fn history_open(id: &str) -> String {
    match lang::current() {
        Lang::En => format!("Open stored session {id}"),
        Lang::Es => format!("Abrir la sesión guardada {id}"),
    }
}
/// The mark before the name of the tab shown, so it is not told by colour alone.
pub fn TAB_SHOWN() -> &'static str {
    "▸"
}
pub fn tab_name(name: &str, shown: bool) -> String {
    match (lang::current(), shown) {
        (Lang::En, true) => format!("{name} tab, shown"),
        (Lang::En, false) => format!("{name} tab"),
        (Lang::Es, true) => format!("Pestaña {name}, mostrada"),
        (Lang::Es, false) => format!("Pestaña {name}"),
    }
}

/// The Changes tab: its regions, its sections and what it says while it reads or when it cannot.
pub fn CHANGED_FILES() -> &'static str {
    tr("Changed files", "Archivos cambiados")
}
pub fn DIFF() -> &'static str {
    tr("Diff", "Diff")
}
pub fn UNCOMMITTED_CHANGES() -> &'static str {
    tr("Uncommitted changes", "Cambios sin commit")
}
pub fn SESSION_COMMITS() -> &'static str {
    tr("Session commits", "Commits de la sesión")
}
pub fn NO_UNCOMMITTED() -> &'static str {
    tr("Nothing uncommitted", "Nada sin commit")
}
pub fn NO_SESSION_COMMITS() -> &'static str {
    tr(
        "No commits in this session yet",
        "Aún no hay commits en esta sesión",
    )
}
pub fn CHANGES_LOADING() -> &'static str {
    tr("Reading the changes…", "Leyendo los cambios…")
}
pub fn NO_FILE_SELECTED() -> &'static str {
    tr(
        "Pick a file to see its diff",
        "Elige un archivo para ver su diff",
    )
}
pub fn NO_TEXT_CHANGE() -> &'static str {
    tr("No change in the content", "Sin cambios en el contenido")
}
pub fn SHOW_ANYWAY() -> &'static str {
    tr("Show anyway", "Mostrar de todos modos")
}
pub fn CONFLICTED() -> &'static str {
    tr(
        "Conflicted: resolve the conflict to see its hunks",
        "En conflicto: resuelve el conflicto para ver sus hunks",
    )
}
pub fn NO_LONGER_CHANGED() -> &'static str {
    tr(
        "This file is no longer changed; refresh the tab",
        "Este archivo ya no tiene cambios; actualiza la pestaña",
    )
}
/// The glyph and the word of an accepted hunk (in the index), never told by colour alone.
pub fn HUNK_ACCEPTED() -> &'static str {
    tr("✓ accepted", "✓ aceptado")
}
pub fn NO_NEWLINE() -> &'static str {
    tr(
        "\\ No newline at end of file",
        "\\ No newline at end of file",
    )
}

pub fn ACCEPT() -> &'static str {
    tr("Accept", "Aceptar")
}
pub fn TAKE_BACK() -> &'static str {
    tr("Take back", "Retirar")
}
pub fn REJECT() -> &'static str {
    tr("Reject", "Rechazar")
}
pub fn UNDO_REJECT() -> &'static str {
    tr("Undo reject", "Deshacer rechazo")
}
pub fn CHANGES_REMOVING() -> &'static str {
    tr(
        "Accept, reject, undo and commit wait: the session's worktree is being removed",
        "Aceptar, rechazar, deshacer y hacer commit esperan: se está quitando el worktree de la sesión",
    )
}
pub fn CHANGES_BLOCKED() -> &'static str {
    tr(
        "Accept, reject, undo and commit wait: a turn is running (the agent works or needs your answer)",
        "Aceptar, rechazar, deshacer y hacer commit esperan: hay un turno en curso (el agente trabaja o necesita tu respuesta)",
    )
}
pub fn CHANGES_BLOCKED_BY_JOB() -> &'static str {
    tr(
        "Accept, reject, undo and commit wait: a git job is running in this workspace",
        "Aceptar, rechazar, deshacer y hacer commit esperan: hay una tarea de git en curso en este espacio de trabajo",
    )
}
/// Why a git job is refused while an action on the workspace's changes runs in the same checkout.
pub fn GIT_WAITS_CHANGES() -> &'static str {
    tr(
        "An accept, reject, undo or commit is running in this workspace; try again when it ends",
        "Hay un aceptar, rechazar, deshacer o commit en curso en este espacio de trabajo; inténtalo de nuevo cuando termine",
    )
}

/// The commit box of the Changes tab (T9 done-when 13).
pub fn COMMIT_BOX() -> &'static str {
    tr("Commit box", "Caja de commit")
}
pub fn COMMIT_MESSAGE() -> &'static str {
    tr("Commit message", "Mensaje de commit")
}
pub fn COMMIT() -> &'static str {
    tr("Commit", "Commit")
}
/// The Commit button for assistive technology.
pub fn COMMIT_NAME() -> &'static str {
    tr(
        "Commit accepted files",
        "Hacer commit de los archivos aceptados",
    )
}
pub fn COMMITTING() -> &'static str {
    tr("Committing…", "Haciendo commit…")
}
pub fn COMMIT_NOTHING() -> &'static str {
    tr(
        "Nothing accepted: accept a file or hunk to commit it",
        "Nada aceptado: acepta un archivo o hunk para hacer commit",
    )
}
pub fn COMMIT_BLANK() -> &'static str {
    tr(
        "Write a message to commit",
        "Escribe un mensaje para hacer commit",
    )
}
pub fn COMMIT_OUTPUT() -> &'static str {
    tr("Why the commit failed", "Por qué falló el commit")
}
/// What stands for the start of an output too long to show whole.
pub fn OUTPUT_CUT() -> &'static str {
    tr(
        "(the start of the output is left out)\n",
        "(se omite el principio de la salida)\n",
    )
}

pub fn accepted_files(count: usize) -> String {
    match (lang::current(), count) {
        (Lang::En, 1) => "1 file accepted".to_owned(),
        (Lang::En, count) => format!("{count} files accepted"),
        (Lang::Es, 1) => "1 archivo aceptado".to_owned(),
        (Lang::Es, count) => format!("{count} archivos aceptados"),
    }
}

/// The name of a hunk for assistive technology.
pub fn hunk_name(accepted: bool, header: &str) -> String {
    match (lang::current(), accepted) {
        (Lang::En, true) => format!("accepted hunk {header}"),
        (Lang::En, false) => format!("pending hunk {header}"),
        (Lang::Es, true) => format!("hunk aceptado {header}"),
        (Lang::Es, false) => format!("hunk pendiente {header}"),
    }
}

/// The name of a button of the file `path`.
pub fn file_action_name(verb: &str, path: &str) -> String {
    format!("{verb} {path}")
}

/// The name of a button of the hunk named `hunk` in `path`.
pub fn hunk_action_name(verb: &str, hunk: &str, path: &str) -> String {
    match lang::current() {
        Lang::En => format!("{verb} {hunk} of {path}"),
        Lang::Es => format!("{verb} {hunk} de {path}"),
    }
}

/// Why an action on the changes did nothing.
pub fn change_failed(error: &str) -> String {
    match lang::current() {
        Lang::En => format!("Not done: {error}"),
        Lang::Es => format!("No se hizo: {error}"),
    }
}

/// Why the changes could not be read.
pub fn changes_failed(error: &str) -> String {
    match lang::current() {
        Lang::En => format!("Could not read the changes: {error}"),
        Lang::Es => format!("No se pudieron leer los cambios: {error}"),
    }
}

/// The letter of a file's status in the list.
pub fn change_letter(status: gvade_core::changes::Status) -> &'static str {
    use gvade_core::changes::Status;
    match status {
        Status::Added => "A",
        Status::Modified => "M",
        Status::Deleted => "D",
        Status::Renamed => "R",
        Status::Copied => "C",
        Status::TypeChanged => "T",
        Status::Untracked => "?",
        Status::Conflicted => "U",
    }
}

/// The word of a file's status, for assistive technology.
pub fn change_word(status: gvade_core::changes::Status) -> &'static str {
    use gvade_core::changes::Status;
    match status {
        Status::Added => tr("added", "añadido"),
        Status::Modified => tr("modified", "modificado"),
        Status::Deleted => tr("deleted", "borrado"),
        Status::Renamed => tr("renamed", "renombrado"),
        Status::Copied => tr("copied", "copiado"),
        Status::TypeChanged => tr("type changed", "tipo cambiado"),
        Status::Untracked => tr("new, untracked", "nuevo, sin seguimiento"),
        Status::Conflicted => tr("conflicted", "en conflicto"),
    }
}

/// The counts of a file in the list.
pub fn change_counts(added: u64, removed: u64) -> String {
    format!("+{added} -{removed}")
}

/// A binary file's one line.
pub fn binary_change(kib: u64) -> String {
    match lang::current() {
        Lang::En => format!("binary file, {kib} KiB"),
        Lang::Es => format!("archivo binario, {kib} KiB"),
    }
}

/// A file past the limits: its counts only, until "Show anyway".
pub fn too_large(added: u64, removed: u64, lines: u64, bytes: u64) -> String {
    let kib = bytes.div_ceil(1024);
    match lang::current() {
        Lang::En => format!("Too large to show ({lines} lines, {kib} KiB): +{added} -{removed}"),
        Lang::Es => {
            format!(
                "Demasiado grande para mostrarlo ({lines} líneas, {kib} KiB): +{added} -{removed}"
            )
        }
    }
}

/// A mode change, as one line.
pub fn mode_change(old: u32, new: u32) -> String {
    format!("mode {old:o} → {new:o}")
}

/// A symlink change, as one line.
pub fn symlink_change(old: Option<&str>, new: Option<&str>) -> String {
    match (old, new) {
        (None, Some(new)) => match lang::current() {
            Lang::En => format!("symlink to {new}"),
            Lang::Es => format!("enlace simbólico a {new}"),
        },
        (Some(old), None) => match lang::current() {
            Lang::En => format!("symlink to {old} removed"),
            Lang::Es => format!("enlace simbólico a {old} quitado"),
        },
        (Some(old), Some(new)) => match lang::current() {
            Lang::En => format!("symlink {old} → {new}"),
            Lang::Es => format!("enlace simbólico {old} → {new}"),
        },
        (None, None) => tr("symlink changed", "enlace simbólico cambiado").to_owned(),
    }
}

/// The old path of a renamed or copied file.
pub fn renamed_from(path: &str) -> String {
    match lang::current() {
        Lang::En => format!("from {path}"),
        Lang::Es => format!("desde {path}"),
    }
}

/// A session commit's row: the mark of whether it is unfolded, short sha and subject.
pub fn commit_row(sha: &str, subject: &str, open: bool) -> String {
    let mark = if open { "▾" } else { "▸" };
    let short = sha.get(..7).unwrap_or(sha);
    format!("{mark} {short} {subject}")
}

/// Said above the commits when they are listed from a merge base, not the session base.
pub fn commits_from_merge_base(gone: bool) -> &'static str {
    if gone {
        tr(
            "The session base is gone: commits listed from the merge base with its branch",
            "La base de la sesión ya no existe: commits listados desde la base de fusión con su rama",
        )
    } else {
        tr(
            "The session base is not an ancestor of HEAD: commits listed from the merge base",
            "La base de la sesión no es ancestro de HEAD: commits listados desde la base de fusión",
        )
    }
}

// The create form of the Pull requests view (T12 B4).
pub fn PULL_NEW() -> &'static str {
    tr("New pull request", "Nueva pull request")
}
pub fn PULL_NEW_NAME() -> &'static str {
    tr(
        "Open the form for a new pull request",
        "Abrir el formulario de una nueva pull request",
    )
}
pub fn PULL_FORM() -> &'static str {
    tr("New pull request form", "Formulario de nueva pull request")
}
pub fn PULL_FORM_TITLE() -> &'static str {
    tr("Title", "Título")
}
pub fn PULL_FORM_BODY() -> &'static str {
    tr("Description", "Descripción")
}
pub fn PULL_FORM_BASE() -> &'static str {
    tr("Base branch", "Rama base")
}
pub fn PULL_FORM_DRAFT() -> &'static str {
    tr("Draft pull request", "Pull request en borrador")
}
pub fn PULL_FORM_BACK() -> &'static str {
    tr("Back", "Volver")
}
pub fn PULL_FORM_CREATE() -> &'static str {
    tr("Create", "Crear")
}
pub fn PULL_FORM_CREATE_NAME() -> &'static str {
    tr("Create the pull request", "Crear la pull request")
}
pub fn PULL_FORM_PUSH_NAME() -> &'static str {
    tr("Push the branch", "Subir la rama")
}
pub fn PULL_FORM_TRUST_NAME() -> &'static str {
    tr("Trust the workspace", "Confiar en el espacio de trabajo")
}
pub fn PULL_FORM_CREATING() -> &'static str {
    tr(
        "Creating the pull request\u{2026}",
        "Creando la pull request\u{2026}",
    )
}
pub fn PULL_FORM_PREFILLING() -> &'static str {
    tr("Reading the branch\u{2026}", "Leyendo la rama\u{2026}")
}
pub fn PULL_FORM_CONFIRM() -> &'static str {
    tr("Confirm and create", "Confirmar y crear")
}
pub fn PULL_FORM_CANCEL_CONFIRM() -> &'static str {
    tr("Do not create", "No crear")
}
pub fn PULL_FORM_TRUST() -> &'static str {
    tr(
        "Trust this workspace\u{2026}",
        "Confiar en este espacio de trabajo\u{2026}",
    )
}
pub fn PULL_FORM_PUSH() -> &'static str {
    tr("Push", "Subir")
}
pub fn PULL_FORM_UNTRUSTED() -> &'static str {
    tr(
        "The workspace is not trusted: trust it before a pull request is created",
        "No se confía en el espacio de trabajo: confía en él antes de crear una pull request",
    )
}

/// The button of the draft box, ticked or not.
pub fn pull_form_draft(on: bool) -> String {
    format!(
        "{} {}",
        if on { "\u{2611}" } else { "\u{2610}" },
        PULL_FORM_DRAFT()
    )
}

/// Why Create is disabled while commits are not on `origin`.
pub fn pull_form_unpushed(count: usize) -> String {
    match (lang::current(), count) {
        (Lang::En, 1) => {
            "1 commit is not pushed: push it before creating the pull request".to_owned()
        }
        (Lang::En, n) => {
            format!("{n} commits are not pushed: push them before creating the pull request")
        }
        (Lang::Es, 1) => "1 commit sin subir: súbelo antes de crear la pull request".to_owned(),
        (Lang::Es, n) => format!("{n} commits sin subir: súbelos antes de crear la pull request"),
    }
}

/// Why Create is disabled while the branch has no upstream of its own on `origin`.
pub fn PULL_FORM_NOT_PUSHED() -> &'static str {
    tr(
        "The branch is not on origin: push it before creating the pull request",
        "La rama no está en origin: súbela antes de crear la pull request",
    )
}

/// What a refusal or a failure of the creation says; nothing was created.
pub fn pull_form_failed(why: &str) -> String {
    match lang::current() {
        Lang::En => format!("No pull request was created: {why}"),
        Lang::Es => format!("No se creó ninguna pull request: {why}"),
    }
}

/// What a guard that asks wants the person to confirm.
pub fn pull_form_guard_ask(guard: &str, message: &str) -> String {
    match lang::current() {
        Lang::En => format!("The guard `{guard}` asks before this runs: {message}"),
        Lang::Es => format!("El guard `{guard}` pregunta antes de ejecutar esto: {message}"),
    }
}

/// The command the guards saw, shown before it is confirmed.
pub fn pull_form_command(command: &str) -> String {
    match lang::current() {
        Lang::En => format!("Command: {command}"),
        Lang::Es => format!("Comando: {command}"),
    }
}

/// Said in the form when the checkout has no branch.
pub fn PULL_FORM_DETACHED() -> &'static str {
    tr(
        "No branch is checked out: switch to a branch to create a pull request",
        "No hay ninguna rama activa: cambia a una rama para crear una pull request",
    )
}

/// The base of a detached head: the short hash.
pub fn detached(hash: impl std::fmt::Display) -> String {
    match lang::current() {
        Lang::En => format!("detached ({hash})"),
        Lang::Es => format!("separada ({hash})"),
    }
}

pub fn first_prompt_not_sent(error: &dyn std::fmt::Display) -> String {
    match lang::current() {
        Lang::En => format!("The first prompt was not sent: {error}"),
        Lang::Es => format!("No se envió el primer prompt: {error}"),
    }
}

pub fn prompt_not_sent(error: &dyn std::fmt::Display) -> String {
    match lang::current() {
        Lang::En => format!("The prompt was not sent: {error}"),
        Lang::Es => format!("No se envió el prompt: {error}"),
    }
}

/// The notice of an agent that has not read what was sent to it.
pub fn agent_not_reading(name: &str) -> String {
    match lang::current() {
        Lang::En => format!("`{name}`: the agent is not reading; what was sent to it still waits"),
        Lang::Es => format!("`{name}`: el agente no está leyendo; lo enviado sigue esperando"),
    }
}

pub fn write_failed(name: &str, why: &str) -> String {
    match lang::current() {
        Lang::En => format!("`{name}`: writing to the agent failed: {why}"),
        Lang::Es => format!("`{name}`: falló la escritura al agente: {why}"),
    }
}

pub fn turn_not_cancelled(error: &dyn std::fmt::Display) -> String {
    match lang::current() {
        Lang::En => format!("The turn was not cancelled: {error}"),
        Lang::Es => format!("No se canceló el turno: {error}"),
    }
}

pub fn answer_not_delivered() -> &'static str {
    tr(
        "The answer was not delivered: the agent no longer waits for it",
        "No se entregó la respuesta: el agente ya no la espera",
    )
}

/// A session whose worktree could not be locked.
pub fn worktree_not_locked(reason: &str) -> String {
    match lang::current() {
        Lang::En => format!("the worktree could not be locked: {reason}"),
        Lang::Es => format!("no se pudo bloquear el worktree: {reason}"),
    }
}

/// A session whose agent did not start; `error` says why in the core's words.
pub fn agent_not_started(error: &dyn std::fmt::Display) -> String {
    match lang::current() {
        Lang::En => format!("the agent did not start: {error}"),
        Lang::Es => format!("el agente no arrancó: {error}"),
    }
}

/// What the person sent, as the transcript shows it.
pub fn user_prompt(words: &str) -> String {
    format!("> {words}")
}

/// A thought's row: one line while folded, marked as something that unfolds, then what the agent thought.
pub fn thought_row(words: Option<&str>) -> String {
    match words {
        Some(words) => format!("\u{25be} {words}"),
        None => format!("\u{25b8} {}", THOUGHT()),
    }
}

/// A thought's row for assistive technology: what pressing it does, or what it holds once unfolded.
pub fn thought_spoken(words: Option<&str>) -> String {
    match (lang::current(), words) {
        (Lang::En, None) => "thinking, folded: press to unfold".to_owned(),
        (Lang::Es, None) => "pensando, plegado: pulsa para desplegar".to_owned(),
        (Lang::En, Some(words)) => format!("thinking, unfolded: {words}"),
        (Lang::Es, Some(words)) => format!("pensando, desplegado: {words}"),
    }
}

/// A tool call's line for assistive technology.
pub fn tool_spoken(kind: &str, title: &str, state: &str) -> String {
    format!("{kind} {title}, {state}")
}

/// A changed file's row for assistive technology; `chosen` is the one the diff shows.
pub fn file_row_spoken(word: &str, path: &str, counts: &str, chosen: bool) -> String {
    let selected = if chosen {
        tr(", selected", ", seleccionado")
    } else {
        ""
    };
    format!("{word} {path}, {counts}{selected}")
}

/// The "Show anyway" button of one file, for assistive technology.
pub fn show_anyway_of(path: &str) -> String {
    format!("{} {path}", SHOW_ANYWAY())
}

/// The GPU view (T18) and its header button.
pub fn GPU_TITLE() -> &'static str {
    tr("GPU and resources", "GPU y recursos")
}
pub fn GPU_CHECKING() -> &'static str {
    tr("Checking...", "Comprobando...")
}
pub fn GPU_FREE() -> &'static str {
    tr("The GPU is free.", "La GPU está libre.")
}
pub fn GPU_HELD() -> &'static str {
    tr("The GPU is in use.", "La GPU está en uso.")
}
pub fn GPU_UNKNOWN() -> &'static str {
    tr(
        "GPU state unknown: do not assume it is free.",
        "Estado de la GPU desconocido: no des por hecho que está libre.",
    )
}
pub fn GPU_NOT_INSTALLED() -> &'static str {
    tr("gvrun is not installed.", "gvrun no está instalado.")
}
pub fn GPU_UNSUPPORTED() -> &'static str {
    tr(
        "gvrun does not work on this system.",
        "gvrun no funciona en este sistema.",
    )
}
pub fn GPU_WAITING() -> &'static str {
    tr("Waiting for the GPU", "Esperan la GPU")
}
pub fn GPU_APPS() -> &'static str {
    tr("Registered apps", "Aplicaciones registradas")
}
pub fn GPU_OLLAMA_MODELS() -> &'static str {
    tr("Models loaded in Ollama", "Modelos cargados en Ollama")
}
pub fn GPU_WARNINGS() -> &'static str {
    tr("Warnings", "Avisos")
}
pub fn GPU_SLOT_FREE() -> &'static str {
    tr("free", "libre")
}
pub fn GPU_SLOT_UNKNOWN() -> &'static str {
    tr("unknown", "desconocido")
}
pub fn GPU_UNKNOWN_APP() -> &'static str {
    tr("unknown", "desconocida")
}
/// "app · pid 7 · entry x · since y", with only what the record says after the app.
fn who(app: Option<&str>, pid: Option<u64>, entry: Option<&str>, since: Option<&str>) -> String {
    let mut parts = vec![app.unwrap_or_else(|| GPU_UNKNOWN_APP()).to_owned()];
    parts.extend(pid.map(|pid| format!("pid {pid}")));
    parts.extend(entry.map(|entry| format!("{} {entry}", tr("entry", "entrada"))));
    parts.extend(since.map(|since| format!("{} {since}", tr("since", "desde"))));
    parts.join(" · ")
}
pub fn gpu_holder(holder: &Holder) -> String {
    who(
        holder.app.as_deref(),
        holder.pid,
        holder.entry.as_deref(),
        holder.since.as_deref(),
    )
}
pub fn gpu_held_warning(holder: &Holder) -> String {
    let holder = gpu_holder(holder);
    match lang::current() {
        Lang::En => format!("Warning: do not start heavy work. Held by {holder}"),
        Lang::Es => format!("Aviso: no empieces trabajo pesado. La tiene {holder}"),
    }
}
pub fn gpu_wait(wait: &Wait) -> String {
    let line = who(
        wait.app.as_deref(),
        wait.pid,
        wait.entry.as_deref(),
        wait.since.as_deref(),
    );
    match &wait.resource {
        Some(resource) => format!("{line} · {resource}"),
        None => line,
    }
}
pub fn gpu_waiting(wait: &Wait) -> String {
    format!("{}: {}", tr("Waiting", "En espera"), gpu_wait(wait))
}
pub fn gpu_resource(name: &str, capacity: Option<u64>) -> String {
    let name = if name == "cpu" { "CPU" } else { name };
    match capacity {
        Some(capacity) => format!("{name} ({} {capacity})", tr("capacity", "capacidad")),
        None => name.to_owned(),
    }
}
pub fn gpu_slot(slot: Option<u64>, state: &str) -> String {
    let number = slot.map_or_else(String::new, |slot| format!(" {slot}"));
    format!("{}{number}: {state}", tr("Slot", "Hueco"))
}
pub fn gpu_app(app: Option<&str>, roles: &[String], port: Option<u64>) -> String {
    let mut parts = vec![app.unwrap_or_else(|| GPU_UNKNOWN_APP()).to_owned()];
    if !roles.is_empty() {
        parts.push(roles.join(", "));
    }
    parts.extend(port.map(|port| format!("{} {port}", tr("port", "puerto"))));
    parts.join(" · ")
}
/// The queue's entries by state, as `gvrun` names the states.
pub fn gpu_queue(counts: &[(String, u64)]) -> String {
    let counts: Vec<String> = counts
        .iter()
        .map(|(state, count)| format!("{state} {count}"))
        .collect();
    format!("{}: {}", tr("Queue", "Cola"), counts.join(", "))
}
pub fn gpu_warning(warning: &Warning) -> String {
    let text = match warning.code.as_str() {
        "status.dead_record" => tr(
            "A record was left by a process that no longer runs",
            "Queda un registro de un proceso que ya no corre",
        ),
        "status.port_repeated" => tr(
            "A port is registered more than once",
            "Un puerto está registrado más de una vez",
        ),
        "status.bad_resources" => tr(
            "The resources configuration is not valid",
            "La configuración de recursos no es válida",
        ),
        "status.bad_quotas" => tr(
            "The quotas configuration is not valid",
            "La configuración de cuotas no es válida",
        ),
        "status.quota_state_reset" => tr(
            "The quota state was reset",
            "Se reinició el estado de las cuotas",
        ),
        "status.slot_over_capacity" => tr(
            "A slot beyond the capacity is in use",
            "Hay un hueco en uso por encima de la capacidad",
        ),
        "status.ollama_without_gpu" => tr(
            "Ollama has models loaded without holding the GPU",
            "Ollama tiene modelos cargados sin tener la GPU",
        ),
        code => code,
    };
    let params: Vec<String> = warning
        .params
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    if params.is_empty() {
        text.to_owned()
    } else {
        format!("{text} ({})", params.join(", "))
    }
}
/// Why the report of `gvrun` could not be read.
pub fn gpu_unreadable(reason: &GpuUnreadable) -> String {
    let why = match reason {
        GpuUnreadable::Exit { code, stderr } => {
            let mut why = match code {
                Some(code) => format!("{} {code}", tr("exit code", "código de salida")),
                None => tr("ended by a signal", "terminado por una señal").to_owned(),
            };
            if let Some(stderr) = stderr {
                why = format!("{why}: {stderr}");
            }
            why
        }
        GpuUnreadable::TimedOut => {
            tr("it took too long to answer", "tardó demasiado en responder").to_owned()
        }
        GpuUnreadable::TooLarge => tr(
            "the response is too large",
            "la respuesta es demasiado grande",
        )
        .to_owned(),
        GpuUnreadable::Malformed => tr("unexpected response", "respuesta inesperada").to_owned(),
        GpuUnreadable::Schema(schema) => format!(
            "{} {}",
            tr("unknown schema", "esquema desconocido"),
            schema.as_deref().unwrap_or("-")
        ),
        GpuUnreadable::Io(kind) => kind.to_string(),
    };
    format!("{}: {why}", tr("Could not be read", "No se pudo leer"))
}

/// The trace view (T19) and its header button.
pub fn TRACES_TITLE() -> &'static str {
    tr("Model call traces", "Trazas de llamadas al modelo")
}
pub fn TRACES_BUTTON() -> &'static str {
    tr("Traces", "Trazas")
}
pub fn TRACES_BY_FOLDER() -> &'static str {
    tr(
        "Traces are matched by folder name: another repository with the same folder name shares this list.",
        "Las trazas se emparejan por el nombre de la carpeta: otro repositorio con el mismo nombre comparte esta lista.",
    )
}
pub fn TRACES_LOADING() -> &'static str {
    tr("Reading...", "Leyendo...")
}
pub fn TRACES_EMPTY() -> &'static str {
    tr(
        "No traced tasks for this workspace.",
        "No hay tareas con traza en este espacio de trabajo.",
    )
}
pub fn TRACES_MORE() -> &'static str {
    tr(
        "Only the newest tasks are listed: older ones were left out.",
        "Solo se listan las tareas más recientes: se han dejado fuera las anteriores.",
    )
}
pub fn TRACES_BACK() -> &'static str {
    tr("Back", "Volver")
}
pub fn TRACES_CUT() -> &'static str {
    tr("(text cut)", "(texto recortado)")
}
pub fn TRACES_PARTIAL() -> &'static str {
    tr(
        "The last line is still being written.",
        "La última línea aún se está escribiendo.",
    )
}
pub fn TRACES_MESSAGE() -> &'static str {
    tr("Message", "Mensaje")
}
pub fn TRACES_ERROR() -> &'static str {
    tr("Error", "Error")
}
pub fn TRACES_NO_CHANGES() -> &'static str {
    tr("No changes", "Sin cambios")
}
pub fn traces_task(name: &str, checkout: &str) -> String {
    format!("{name} · {checkout}")
}
/// The ending the list shows of a task.
pub fn traces_listed(end: &End) -> String {
    match end {
        End::Missing => traces_ending(None),
        End::Said(end) => traces_ending(Some((end.passed, end.reason.as_deref()))),
        End::Unreadable => tr(
            "How it ended could not be read",
            "No se pudo leer cómo terminó",
        )
        .to_owned(),
    }
}
/// How a task ended, from its `passed` and reason; `None` when it has no end.
pub fn traces_ending(end: Option<(Option<bool>, Option<&str>)>) -> String {
    let Some((passed, reason)) = end else {
        return tr("No end: running or cut", "Sin final: en curso o cortada").to_owned();
    };
    let result = match passed {
        Some(true) => tr("Passed", "Superada"),
        Some(false) => tr("Not passed", "No superada"),
        None => tr("Ended, result not said", "Terminada, sin resultado"),
    };
    match reason {
        Some(reason) if passed != Some(true) => format!("{result}: {reason}"),
        _ => result.to_owned(),
    }
}
pub fn traces_round(turn: u64) -> String {
    if turn == 0 {
        return tr("Outside a round", "Fuera de ronda").to_owned();
    }
    format!("{} {turn}", tr("Round", "Ronda"))
}
pub fn traces_earlier(count: usize) -> String {
    match lang::current() {
        Lang::En => format!("Earlier events not shown: {count}"),
        Lang::Es => format!("Eventos anteriores sin mostrar: {count}"),
    }
}
pub fn traces_action(summary: Option<&str>) -> String {
    let action = tr("Action", "Acción");
    match summary {
        Some(summary) => format!("{action}: {summary}"),
        None => action.to_owned(),
    }
}
pub fn traces_denied(action: &str, kind: Option<&str>) -> String {
    let denied = tr("denied", "denegada");
    match kind {
        Some(kind) => format!("{action} ({denied}: {kind})"),
        None => format!("{action} ({denied})"),
    }
}
fn traces_permission(what: &str, kind: Option<&str>, path: Option<&str>) -> String {
    let of: Vec<&str> = kind.into_iter().chain(path).collect();
    if of.is_empty() {
        what.to_owned()
    } else {
        format!("{what}: {}", of.join(" "))
    }
}
pub fn traces_permission_asked(kind: Option<&str>, path: Option<&str>) -> String {
    traces_permission(tr("Permission asked", "Permiso pedido"), kind, path)
}
pub fn traces_permission_answered(
    allowed: Option<bool>,
    kind: Option<&str>,
    path: Option<&str>,
) -> String {
    let what = match allowed {
        Some(true) => tr("Permission granted", "Permiso concedido"),
        Some(false) => tr("Permission refused", "Permiso rechazado"),
        None => tr("Permission answered", "Permiso respondido"),
    };
    traces_permission(what, kind, path)
}
pub fn traces_changes(paths: &[String]) -> String {
    let changes = tr("Changes", "Cambios");
    // One path per line, so that the cut of the lines bounds them too.
    paths
        .iter()
        .take(100)
        .fold(changes.to_owned(), |all, path| format!("{all}\n{path}"))
}
/// `with_reason`: a check without an exit code timed out only when it gives none.
pub fn traces_check(exit_code: Option<i64>, with_reason: bool) -> String {
    if exit_code.is_none() && with_reason {
        return tr("Check: not run", "Comprobación: no se ejecutó").to_owned();
    }
    match (exit_code, lang::current()) {
        (Some(code), Lang::En) => format!("Check: exit code {code}"),
        (Some(code), Lang::Es) => format!("Comprobación: código de salida {code}"),
        (None, Lang::En) => "Check: timed out".to_owned(),
        (None, Lang::Es) => "Comprobación: agotó el tiempo".to_owned(),
    }
}
pub fn traces_end(passed: Option<bool>, rounds: Option<u64>) -> String {
    let result = match passed {
        Some(true) => tr("End: passed", "Final: superada"),
        Some(false) => tr("End: not passed", "Final: no superada"),
        None => tr("End", "Final"),
    };
    match rounds {
        Some(rounds) => format!("{result} · {}: {rounds}", tr("rounds", "rondas")),
        None => result.to_owned(),
    }
}
pub fn traces_unknown(name: &str) -> String {
    format!("{}: {name}", tr("Unknown event", "Evento desconocido"))
}
pub fn traces_error(error: &TracesError) -> String {
    match error {
        TracesError::NoData => tr(
            "No data folder for the traces is known.",
            "No se conoce la carpeta de datos de las trazas.",
        )
        .to_owned(),
        TracesError::Git(error) => git_error(error),
        TracesError::List(error) => {
            let (path, kind) = (error.path.display(), io_kind(error.kind));
            match lang::current() {
                Lang::En => format!("{path} could not be read: {kind}"),
                Lang::Es => format!("No se pudo leer {path}: {kind}"),
            }
        }
    }
}
pub fn traces_read_error(error: TraceReadError) -> String {
    match error {
        TraceReadError::TooLarge => tr(
            "The trace is over 8 MiB and is not read.",
            "La traza pasa de 8 MiB y no se lee.",
        )
        .to_owned(),
        TraceReadError::NotRegularFile => tr(
            "The trace is not a regular file.",
            "La traza no es un fichero normal.",
        )
        .to_owned(),
        TraceReadError::Io(kind) => {
            let what = tr("The trace could not be read", "No se pudo leer la traza");
            format!("{what}: {}", io_kind(kind))
        }
    }
}
/// The system's errors a person can act on, in the interface's language; the rest keep their own text.
fn io_kind(kind: ErrorKind) -> String {
    match kind {
        ErrorKind::NotFound => tr("not found", "no encontrado").to_owned(),
        ErrorKind::PermissionDenied => tr("permission denied", "permiso denegado").to_owned(),
        other => other.to_string(),
    }
}

/// The header's button of the GPU view: the name is the same in both languages.
pub fn GPU_BUTTON() -> &'static str {
    tr("GPU", "GPU")
}

/// The header's button of the local providers view.
pub fn PROVIDERS_BUTTON() -> &'static str {
    tr("Models", "Modelos")
}
pub fn PROVIDERS_TITLE() -> &'static str {
    tr("Local providers", "Proveedores locales")
}
pub fn PROVIDERS_REFRESH() -> &'static str {
    tr("Check again", "Comprobar de nuevo")
}
pub fn PROVIDER_CHECKING() -> &'static str {
    tr("Checking...", "Comprobando...")
}
pub fn PROVIDER_NOT_RUNNING() -> &'static str {
    tr("Not running", "Apagado")
}
pub fn PROVIDER_LOADING() -> &'static str {
    tr("Loading its model", "Cargando su modelo")
}
pub fn PROVIDER_RUNNING() -> &'static str {
    tr("Running", "En marcha")
}
pub fn PROVIDER_NO_MODEL() -> &'static str {
    tr("No model is loaded.", "No hay ningún modelo cargado.")
}
pub fn MODEL_UNNAMED() -> &'static str {
    tr("Unnamed model", "Modelo sin nombre")
}
pub fn CONTEXT_UNKNOWN() -> &'static str {
    tr(
        "Context: the server did not report it",
        "Contexto: el servidor no lo ha indicado",
    )
}
pub fn NOT_REPORTED() -> &'static str {
    tr("not reported", "sin dato")
}
pub fn provider_running(version: Option<&str>) -> String {
    match version {
        Some(version) => format!(
            "{} ({} {version})",
            PROVIDER_RUNNING(),
            tr("version", "versión")
        ),
        None => PROVIDER_RUNNING().to_owned(),
    }
}
pub fn model_context(tokens: u64) -> String {
    match lang::current() {
        Lang::En => format!("Context: {tokens} tokens"),
        Lang::Es => format!("Contexto: {tokens} tokens"),
    }
}
pub fn context_short(needed: u64) -> String {
    match lang::current() {
        Lang::En => format!("Warning: below the {needed} tokens a session needs."),
        Lang::Es => format!("Aviso: por debajo de los {needed} tokens que necesita una sesión."),
    }
}
/// Memory and GPU memory, in GiB.
pub fn model_memory(memory: Option<u64>, gpu_memory: Option<u64>) -> String {
    let size = |bytes: Option<u64>| {
        bytes.map_or_else(
            || NOT_REPORTED().to_owned(),
            |bytes| format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64),
        )
    };
    let (memory, gpu) = (size(memory), size(gpu_memory));
    match lang::current() {
        Lang::En => format!("Memory: {memory} · GPU memory: {gpu}"),
        Lang::Es => format!("Memoria: {memory} · Memoria de GPU: {gpu}"),
    }
}
/// Why a provider could not be read.
pub fn provider_unreadable(reason: Unreadable) -> String {
    let why = match reason {
        Unreadable::NotLoopback => tr(
            "the address is not on this machine",
            "la dirección no es de este equipo",
        )
        .to_owned(),
        Unreadable::TimedOut => {
            tr("it took too long to answer", "tardó demasiado en responder").to_owned()
        }
        Unreadable::Status(status) => format!("HTTP {status}"),
        Unreadable::Malformed => tr("unexpected response", "respuesta inesperada").to_owned(),
        Unreadable::TooLarge => tr(
            "the response is too large",
            "la respuesta es demasiado grande",
        )
        .to_owned(),
        Unreadable::Io(kind) => kind.to_string(),
    };
    format!("{}: {why}", tr("Could not be read", "No se pudo leer"))
}
