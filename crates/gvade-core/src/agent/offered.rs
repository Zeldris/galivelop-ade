//! The agents a session can run (Q-194): Claude Code through its adapter, and a built-in table of ACP agents, each
//! offered only when its program is on the `PATH`. There are no custom commands: those wait for the per-repo config.

use std::env;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

use super::Agent;
use super::claude::{self, ClaudeAgent};
use super::client::AcpAgent;

/// An ACP agent of the table: the program to find on the `PATH` and the arguments that make it speak ACP on its
/// stdin and stdout.
#[derive(Debug, PartialEq, Eq)]
pub struct AcpEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
}

/// The command line of each agent is the one its own documentation gives, checked on 2026-12-06:
///
/// - Gemini CLI, `gemini --acp`: `docs/cli/acp-mode.md` of <https://github.com/google-gemini/gemini-cli> ("To start
///   Gemini CLI in ACP mode, use the `--acp` flag").
/// - opencode, `opencode acp`: <https://opencode.ai/docs/acp/> ("`opencode acp` runs OpenCode as an Agent Client
///   Protocol agent").
/// - Codex, `codex-acp` with no arguments: the README of <https://github.com/agentclientprotocol/codex-acp>, where
///   `codex-acp` "is a stdio ACP agent server", installed by `npm install -g @agentclientprotocol/codex-acp`.
pub const ACP_AGENTS: [AcpEntry; 3] = [
    AcpEntry {
        id: "gemini",
        name: "Gemini CLI",
        program: "gemini",
        args: &["--acp"],
    },
    AcpEntry {
        id: "opencode",
        name: "opencode",
        program: "opencode",
        args: &["acp"],
    },
    AcpEntry {
        id: "codex",
        name: "Codex",
        program: "codex-acp",
        args: &[],
    },
];

/// What an offered agent is run with.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Way {
    Claude,
    Acp(&'static [&'static str]),
}

/// An agent whose program was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub id: &'static str,
    pub name: &'static str,
    /// Where the program was found.
    pub program: PathBuf,
    way: Way,
}

impl Offered {
    /// A new agent of this kind, with no session yet.
    pub fn agent(&self) -> Box<dyn Agent> {
        match &self.way {
            Way::Claude => Box::new(ClaudeAgent::at(&self.program)),
            Way::Acp(_) => {
                let (program, args) = (self.program.clone(), self.args());
                Box::new(AcpAgent::new(move || {
                    let mut command = Command::new(&program);
                    command.args(args);
                    command
                }))
            }
        }
    }

    /// The arguments the program is run with; those of Claude Code are the adapter's own.
    pub fn args(&self) -> &'static [&'static str] {
        match self.way {
            Way::Claude => &[],
            Way::Acp(args) => args,
        }
    }
}

/// The agents offered now, Claude Code first: those whose program is on the `PATH`.
pub fn offered() -> Vec<Offered> {
    let path = env::var_os("PATH").unwrap_or_default();
    offered_with(|program| find_on_path(&path, program))
}

/// The agents offered when `find` says where each program is, or that it is nowhere.
pub fn offered_with(find: impl Fn(&str) -> Option<PathBuf>) -> Vec<Offered> {
    let claude = ("claude", "Claude Code", claude::PROGRAM, Way::Claude);
    let table = ACP_AGENTS
        .iter()
        .map(|entry| (entry.id, entry.name, entry.program, Way::Acp(entry.args)));
    std::iter::once(claude)
        .chain(table)
        .filter_map(|(id, name, program, way)| {
            find(program).map(|program| Offered {
                id,
                name,
                program,
                way,
            })
        })
        .collect()
}

/// The first program called `program` (with its Windows names) that can be run, in the first absolute folder of
/// `path` that has one.
pub fn find_on_path(path: &OsStr, program: &str) -> Option<PathBuf> {
    claude::find_program(path, &claude::program_names(program))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Writes a file that can be run.
    fn runnable(file: &std::path::Path) {
        fs::write(file, "").expect("a file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).expect("a mode");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_run_is_not_offered() {
        let folder = tempfile::tempdir().expect("a folder");
        fs::write(folder.path().join("gemini"), "").expect("a file");
        runnable(&folder.path().join("opencode"));
        let path = folder.path().as_os_str();
        let ids: Vec<_> = offered_with(|program| find_on_path(path, program))
            .iter()
            .map(|agent| agent.id)
            .collect();
        assert_eq!(ids, ["opencode"]);
    }

    fn found_all(program: &str) -> Option<PathBuf> {
        Some(PathBuf::from("/bin").join(program))
    }

    #[test]
    fn the_table_holds_the_command_lines_of_each_agents_own_docs() {
        let line = |id: &str| {
            let entry = ACP_AGENTS.iter().find(|entry| entry.id == id).expect(id);
            (entry.program, entry.args)
        };
        assert_eq!(line("gemini"), ("gemini", &["--acp"][..]));
        assert_eq!(line("opencode"), ("opencode", &["acp"][..]));
        assert_eq!(line("codex"), ("codex-acp", &[][..]));
        assert_eq!(ACP_AGENTS.len(), 3);
    }

    #[test]
    fn every_program_found_is_offered_claude_first() {
        let ids: Vec<_> = offered_with(found_all)
            .iter()
            .map(|agent| agent.id)
            .collect();
        assert_eq!(ids, ["claude", "gemini", "opencode", "codex"]);
    }

    #[test]
    fn an_agent_whose_program_is_not_on_the_path_is_not_offered() {
        let only = |wanted: &'static str| {
            move |program: &str| (program == wanted).then(|| PathBuf::from("/bin").join(program))
        };
        let ids = |wanted| -> Vec<_> {
            offered_with(only(wanted))
                .iter()
                .map(|agent| agent.id)
                .collect()
        };
        assert_eq!(ids("opencode"), ["opencode"]);
        // Codex is offered through its adapter, not through `codex`.
        assert_eq!(ids("codex"), Vec::<&str>::new());
        assert_eq!(ids("codex-acp"), ["codex"]);
        assert!(offered_with(|_| None).is_empty());
    }

    #[test]
    fn an_acp_agent_is_run_with_the_arguments_of_its_table_entry() {
        let agents = offered_with(found_all);
        let gemini = agents
            .iter()
            .find(|agent| agent.id == "gemini")
            .expect("it");
        assert_eq!(gemini.program, PathBuf::from("/bin/gemini"));
        assert_eq!(gemini.args(), ["--acp"]);
        let claude = &agents[0];
        assert_eq!(claude.args(), [] as [&str; 0]);
    }

    #[test]
    fn a_program_is_found_in_the_first_absolute_folder_that_has_it() {
        let folder = tempfile::tempdir().expect("a folder");
        let (first, second) = (folder.path().join("a"), folder.path().join("b"));
        fs::create_dir_all(&first).expect("a folder");
        fs::create_dir_all(&second).expect("a folder");
        let name = if cfg!(windows) {
            "gemini.exe"
        } else {
            "gemini"
        };
        runnable(&second.join(name));
        let path = env::join_paths([&PathBuf::from("relative"), &first, &second]).expect("a PATH");
        assert_eq!(find_on_path(&path, "gemini"), Some(second.join(name)));
        runnable(&first.join(name));
        assert_eq!(find_on_path(&path, "gemini"), Some(first.join(name)));
        assert_eq!(find_on_path(&path, "opencode"), None);
    }
}
