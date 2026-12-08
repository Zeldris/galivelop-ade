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
    /// The mode the ADE selects with `session/set_mode` right after `session/new`; a refusal fails the start. Never
    /// one of the agent's auto-approve modes (done-when 8 of T8).
    pub start_mode: Option<&'static str>,
    /// Variables set in the agent's environment.
    pub env: &'static [(&'static str, &'static str)],
    /// Variables removed from the agent's environment, so an inherited one cannot loosen how it asks.
    pub env_removed: &'static [&'static str],
    /// What the session header says of how the agent asks, when it cannot ask before everything.
    pub header_note: Option<&'static str>,
}

/// opencode's config, inline: edits and shell commands ask (Q-213). `OPENCODE_CONFIG_CONTENT` is "custom config
/// content" merged over the other config files, <https://opencode.ai/docs/config/> ("Custom config content").
///
/// It carries both of opencode's config forms, because which one the installed opencode reads is unchecked (Q-238):
/// - V1: `permission` with `edit` and `bash` set to `"ask"`, and the same under `agent.build` and `agent.plan`, as
///   read 2026-12-08 and summarised in `docs/research/approvals.md` "opencode".
/// - V2, <https://opencode.ai/docs/permissions/> ("In V2, use `permissions`, `shell`, and `subagent` instead of
///   `permission`, `bash`, and `task`"): a `permissions` rule list, combined in order with the last match winning;
///   rules `edit` and `shell` on resource `*` with effect `ask`, and the same list under `agents.build` and
///   `agents.plan`, whose rules are appended after the global ones, so a repo's per-agent `allow` comes before ours.
///
/// Unverified, logged in `docs/records/pending.md`: that opencode ignores the other form's keys rather than rejecting
/// them. Guarded against: that a per-agent rule of a repo's `opencode.json` overrides the top-level one (the built-in
/// agents `build` and `plan` ask here too), and that an inherited `OPENCODE_PERMISSION` merges after this content (it
/// is removed from the agent's environment, see `AcpEntry::env_removed`).
pub const OPENCODE_ASK_CONFIG: &str = concat!(
    r#"{"permission":{"edit":"ask","bash":"ask"},"#,
    r#""agent":{"build":{"permission":{"edit":"ask","bash":"ask"}},"plan":{"permission":{"edit":"ask","bash":"ask"}}},"#,
    r#""permissions":[{"action":"edit","resource":"*","effect":"ask"},{"action":"shell","resource":"*","effect":"ask"}],"#,
    r#""agents":{"build":{"permissions":[{"action":"edit","resource":"*","effect":"ask"},{"action":"shell","resource":"*","effect":"ask"}]},"#,
    r#""plan":{"permissions":[{"action":"edit","resource":"*","effect":"ask"},{"action":"shell","resource":"*","effect":"ask"}]}}}"#
);

/// What the Codex session header says (Q-209): codex-acp runs sandboxed commands unasked in every mode.
pub const CODEX_READ_ONLY_NOTE: &str = "read-only: Codex cannot ask before every command";

/// The command line of each agent is the one its own documentation gives, checked on 2026-12-06:
///
/// - Gemini CLI, `gemini --acp`: `docs/cli/acp-mode.md` of <https://github.com/google-gemini/gemini-cli> ("To start
///   Gemini CLI in ACP mode, use the `--acp` flag").
/// - opencode, `opencode acp`: <https://opencode.ai/docs/acp/> ("`opencode acp` runs OpenCode as an Agent Client
///   Protocol agent").
/// - Codex, `codex-acp` with no arguments: the README of <https://github.com/agentclientprotocol/codex-acp>, where
///   `codex-acp` "is a stdio ACP agent server", installed by `npm install -g @agentclientprotocol/codex-acp`.
///
/// Start modes (Q-207, Q-209): Gemini's `default` asks before edits and commands (`buildAvailableModes` in
/// `packages/cli/src/acp/acpUtils.ts` of gemini-cli); codex-acp's `read-only` asks for edits (`src/AgentMode.ts` of
/// codex-acp). Both are set with ACP `session/set_mode`, as summarised in `docs/research/approvals.md`.
pub const ACP_AGENTS: [AcpEntry; 3] = [
    AcpEntry {
        id: "gemini",
        name: "Gemini CLI",
        program: "gemini",
        args: &["--acp"],
        start_mode: Some("default"),
        env: &[],
        env_removed: &[],
        header_note: None,
    },
    AcpEntry {
        id: "opencode",
        name: "opencode",
        program: "opencode",
        args: &["acp"],
        start_mode: None,
        env: &[("OPENCODE_CONFIG_CONTENT", OPENCODE_ASK_CONFIG)],
        env_removed: &["OPENCODE_PERMISSION"],
        header_note: None,
    },
    AcpEntry {
        id: "codex",
        name: "Codex",
        program: "codex-acp",
        args: &[],
        start_mode: Some("read-only"),
        env: &[],
        env_removed: &[],
        header_note: Some(CODEX_READ_ONLY_NOTE),
    },
];

/// What an offered agent is run with.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Way {
    Claude,
    Acp(&'static AcpEntry),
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
        match self.acp_agent() {
            Some(agent) => Box::new(agent),
            None => Box::new(ClaudeAgent::at(&self.program)),
        }
    }

    /// The ACP agent of a table entry, with its command and start mode; Claude Code has none.
    fn acp_agent(&self) -> Option<AcpAgent> {
        let Way::Acp(entry) = self.way else {
            return None;
        };
        let program = self.program.clone();
        let agent = AcpAgent::new(move || entry_command(entry, &program));
        Some(match entry.start_mode {
            Some(mode) => agent.with_start_mode(mode),
            None => agent,
        })
    }

    /// The arguments the program is run with; those of Claude Code are the adapter's own.
    pub fn args(&self) -> &'static [&'static str] {
        match self.way {
            Way::Claude => &[],
            Way::Acp(entry) => entry.args,
        }
    }

    /// What the session header says of how this agent asks, if anything.
    pub fn header_note(&self) -> Option<&'static str> {
        match self.way {
            Way::Claude => None,
            Way::Acp(entry) => entry.header_note,
        }
    }
}

/// The command of a table entry, run as `program`: its arguments and environment.
fn entry_command(entry: &AcpEntry, program: &std::path::Path) -> Command {
    let mut command = Command::new(program);
    command.args(entry.args);
    command.envs(entry.env.iter().copied());
    for key in entry.env_removed {
        command.env_remove(key);
    }
    command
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
        .map(|entry| (entry.id, entry.name, entry.program, Way::Acp(entry)));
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

    fn found(id: &str) -> Offered {
        offered_with(found_all)
            .into_iter()
            .find(|agent| agent.id == id)
            .expect(id)
    }

    /// The command and start mode of the agent `agent()` would run.
    fn agent_of(id: &str) -> Option<AcpAgent> {
        found(id).acp_agent()
    }

    #[test]
    fn opencode_is_run_with_a_config_that_asks_for_edits_and_shell() {
        let command = agent_of("opencode").expect("an ACP agent").command();
        let config = command
            .get_envs()
            .find(|(key, _)| *key == "OPENCODE_CONFIG_CONTENT")
            .and_then(|(_, value)| value)
            .expect("the config variable");
        let config: serde_json::Value =
            serde_json::from_str(config.to_str().expect("text")).expect("JSON");
        for permission in [
            &config["permission"],
            &config["agent"]["build"]["permission"],
            &config["agent"]["plan"]["permission"],
        ] {
            assert_eq!(permission["edit"], "ask", "{config}");
            assert_eq!(permission["bash"], "ask", "{config}");
        }
        for rules in [
            &config["permissions"],
            &config["agents"]["build"]["permissions"],
            &config["agents"]["plan"]["permissions"],
        ] {
            let rules = rules.as_array().expect("a V2 rule list");
            for action in ["edit", "shell"] {
                assert!(
                    rules.iter().any(|rule| rule["action"] == action
                        && rule["resource"] == "*"
                        && rule["effect"] == "ask"),
                    "{action}: {config}"
                );
            }
        }
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["acp"]);
    }

    #[test]
    fn opencode_does_not_inherit_an_opencode_permission_variable() {
        let command = agent_of("opencode").expect("an ACP agent").command();
        let removed = command
            .get_envs()
            .find(|(key, _)| *key == "OPENCODE_PERMISSION")
            .expect("an entry for the variable");
        assert_eq!(removed.1, None, "the variable is removed, not set");
    }

    #[test]
    fn gemini_and_codex_start_in_modes_that_ask_and_never_auto_approve() {
        let mode = |id| agent_of(id).expect(id).start_mode();
        assert_eq!(mode("gemini"), Some("default"));
        assert_eq!(mode("codex"), Some("read-only"));
        assert_eq!(mode("opencode"), None);
        assert!(agent_of("claude").is_none());
        for entry in &ACP_AGENTS {
            if let Some(mode) = entry.start_mode {
                assert!(
                    !crate::agent::permission::is_auto_approve(entry.id, mode),
                    "{mode}"
                );
            }
        }
    }

    #[test]
    fn only_codex_has_a_header_note_saying_it_runs_read_only() {
        assert_eq!(
            found("codex").header_note(),
            Some("read-only: Codex cannot ask before every command")
        );
        for id in ["claude", "gemini", "opencode"] {
            assert_eq!(found(id).header_note(), None, "{id}");
        }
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
