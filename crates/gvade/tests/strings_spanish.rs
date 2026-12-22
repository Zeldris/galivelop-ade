//! Every interface string has Spanish text (T15), and the Spanish text is chosen by the process language.
use gvade::lang::{self, Lang};
use gvade::strings;
use std::sync::Mutex;

/// Functions whose body holds no wording of their own: symbols, names, numbers, or text that comes from elsewhere
/// (git, the system, the core) or from another string function of this module.
const SAME_TEXT: &[&str] = &[
    // The helper itself.
    "tr",
    // Symbols and glyphs only.
    "CLOSE_SIGN",
    "GPU_BUTTON",
    "traces_task",
    "traces_permission",
    "FOLDER_OPEN_MARK",
    "FOLDER_CLOSED_MARK",
    "mark_glyph",
    "HISTORY_NO_SPEND",
    "TAB_SHOWN",
    "plan_box",
    "change_letter",
    "change_counts",
    "mode_change",
    "commit_row",
    "ahead_behind",
    "pull_number",
    "pull_branches",
    "pull_duration",
    "pull_file_line",
    "pull_commit_line",
    "pulls_button_branch",
    "history_tokens",
    "pull_commits_title",
    "one_line",
    "window_title",
    "session_cost",
    "user_prompt",
    "thought_row",
    "tool_spoken",
    "show_anyway_of",
    "permission_option",
    "file_action_name",
    // Built from other functions of the module, which carry the Spanish text.
    "state_not_loaded",
    "state_not_saved",
    "open_error",
    "repos_error",
    "ci_spoken",
    "pull_check_line",
    "answer_ok",
    "answer_button",
    "pull_form_draft",
    "gpu_holder",
    "gpu_wait",
];

/// The `pub` functions of strings.rs, each with its body, up to the next top-level item.
fn functions() -> Vec<(String, String)> {
    let source = include_str!("../src/strings.rs");
    let mut out: Vec<(String, String)> = Vec::new();
    for line in source.lines() {
        let item = line
            .trim_start_matches("pub(crate) ")
            .trim_start_matches("pub ");
        let item = item.trim_start_matches("const ");
        if !line.starts_with(' ') && item.starts_with("fn ") {
            let name: String = item[3..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            out.push((name, String::new()));
        }
        if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

/// Whether `body` calls `tr(` as a whole word (not `str(`, `entr(`).
fn calls_tr(body: &str) -> bool {
    body.match_indices("tr(").any(|(at, _)| {
        !body[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

#[test]
fn same_text_names_exist_and_every_match_has_both_arms() {
    let functions = functions();
    let gone: Vec<&&str> = SAME_TEXT
        .iter()
        .filter(|name| !functions.iter().any(|(n, _)| n == **name))
        .collect();
    assert!(
        gone.is_empty(),
        "SAME_TEXT names no longer in strings.rs: {gone:?}"
    );
    let lopsided: Vec<&String> = functions
        .iter()
        .filter(|(_, body)| body.contains("Lang::En") && !body.contains("Lang::Es"))
        .map(|(name, _)| name)
        .collect();
    assert!(
        lopsided.is_empty(),
        "a language arm is missing in: {lopsided:?}"
    );
}

#[test]
fn every_string_function_has_spanish_text_or_is_listed_as_same() {
    let missing: Vec<String> = functions()
        .into_iter()
        .filter(|(name, body)| {
            !SAME_TEXT.contains(&name.as_str()) && !calls_tr(body) && !body.contains("Lang::Es")
        })
        .map(|(name, _)| name)
        .collect();
    assert!(missing.is_empty(), "no Spanish text for: {missing:?}");
}

static LANGUAGE: Mutex<()> = Mutex::new(());

/// Runs `body` with the process language set to Spanish, and puts English back after it, even on a panic.
fn in_spanish(body: impl FnOnce()) {
    let _guard = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            lang::set(Lang::En);
        }
    }
    let _restore = Restore;
    lang::set(Lang::Es);
    body();
}

#[test]
fn strings_follow_the_language_and_plurals_differ() {
    let _guard = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    lang::set(Lang::En);
    let (open_en, one_en, three_en) = (
        strings::OPEN_FOLDER(),
        strings::open_questions(1),
        strings::open_questions(3),
    );
    drop(_guard);
    in_spanish(|| {
        assert_ne!(strings::OPEN_FOLDER(), open_en);
        assert_eq!(strings::OPEN_FOLDER(), "Abrir carpeta");
        assert_ne!(strings::open_questions(1), one_en);
        assert_eq!(strings::open_questions(1), "1 pregunta abierta");
        assert_eq!(strings::open_questions(3), "3 preguntas abiertas");
        assert_ne!(strings::open_questions(3), three_en);
        assert_eq!(strings::change_count(1), "1 cambio");
        assert_eq!(strings::change_count(2), "2 cambios");
        assert!(strings::exit_confirm(2).contains("sesiones"));
    });
}

/// The format functions with sample arguments, in the process language.
fn samples() -> Vec<String> {
    let path = std::path::Path::new("/tmp/x");
    vec![
        strings::path_not_found(path),
        strings::not_a_repository(path),
        strings::file_not_found(path),
        strings::folder_added(path),
        strings::git_missing(path),
        strings::gh_signed_in("ana"),
        strings::login_failed("why"),
        strings::merge_diverged(1, 2),
        strings::pull_by("ana"),
        strings::pull_detail_failed("why", Some("10:00")),
        strings::cleanup_confirm("s1", &[]),
        strings::close_confirm("w", 1),
        strings::permission_ask("t", 2),
        strings::accepted_files(2),
        strings::pull_form_unpushed(1),
        strings::too_large(1, 2, 3, 4096),
        strings::symlink_change(Some("a"), Some("b")),
        strings::tab_name("Changes", true),
        strings::hunk_name(true, "@@"),
        strings::binary_file(1),
        strings::detached("abc"),
        strings::first_prompt_not_sent(&"e"),
        strings::prompt_not_sent(&"e"),
        strings::turn_not_cancelled(&"e"),
        strings::worktree_not_locked("e"),
        strings::agent_not_started(&"e"),
        strings::thought_spoken(None),
        strings::thought_spoken(Some("w")),
        strings::file_row_spoken("w", "p", "c", true),
    ]
}

#[test]
fn format_functions_differ_in_spanish_with_sample_arguments() {
    let guard = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    lang::set(Lang::En);
    let english = samples();
    drop(guard);
    in_spanish(|| {
        for (en, es) in english.iter().zip(samples()) {
            assert!(!es.is_empty());
            assert_ne!(*en, es, "same text in both languages");
        }
    });
}
