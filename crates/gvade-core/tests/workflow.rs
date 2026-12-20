//! The workflow card (T5, done-when 1-6).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::Path;

use common::scratch;
use gvade_core::workflow::{Problem, SOURCE_LIMIT, Source, WorkflowCard, read_card};
use tempfile::TempDir;

/// A workspace holding the given files, each as (relative path, content).
fn workspace(files: &[(&str, &str)]) -> TempDir {
    let dir = scratch();
    for (path, content) in files {
        write(dir.path(), path, content.as_bytes());
    }
    dir
}

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().expect("a parent")).expect("the folders");
    fs::write(full, bytes).expect("the file");
}

fn card(files: &[(&str, &str)]) -> WorkflowCard {
    read_card(workspace(files).path(), None)
}

/// A log with the given rows (each a full `| **label** | value |` line) under the English heading.
fn log(rows: &[&str]) -> String {
    format!(
        "# Log\n\n## Current state\n\n| Field | Value |\n|---|---|\n{}\n\n## Next\n\ntext\n",
        rows.join("\n")
    )
}

fn card_of_log(rows: &[&str]) -> WorkflowCard {
    card(&[("docs/handoff.md", &log(rows))])
}

fn problems(card: &WorkflowCard, source: Source) -> Vec<&Problem> {
    card.notices
        .iter()
        .filter(|notice| notice.source == source)
        .map(|notice| &notice.problem)
        .collect()
}

const QUESTIONS: &str = "# Questions\n\n## Q-1\n- Refs: T5\n- Status: open\n- Asked: 2026-12-05\n- Question: Which one?\n- Recommendation: The first\n";

// ---- Done-when 1: paths

#[test]
fn the_default_paths_are_read_without_a_gw_json() {
    let card = card(&[
        ("docs/handoff.md", &log(&["| **Check** | green |"])),
        ("docs/questions.md", QUESTIONS),
        ("docs/records/pending.md", "- one\n- two\n"),
    ]);
    assert_eq!(card.check.as_deref(), Some("green"));
    assert_eq!(card.open_questions.len(), 1);
    assert_eq!(card.pending, Some(2));
    assert!(card.notices.is_empty(), "{:?}", card.notices);
}

#[test]
fn gw_json_keys_move_the_three_sources() {
    let card = card(&[
        (
            ".claude/gw.json",
            r#"{"log": "notes/log.md", "questions": {"path": "notes/q.md"}, "pendingFile": "notes/p.md"}"#,
        ),
        ("notes/log.md", &log(&["| **Check** | custom |"])),
        ("notes/q.md", QUESTIONS),
        ("notes/p.md", "- a\n"),
        // The defaults hold other things that must not be read.
        ("docs/handoff.md", &log(&["| **Check** | default |"])),
        ("docs/records/pending.md", "- a\n- b\n- c\n"),
    ]);
    assert_eq!(card.check.as_deref(), Some("custom"));
    assert_eq!(card.open_questions.len(), 1);
    assert_eq!(card.pending, Some(1));
    assert!(card.notices.is_empty(), "{:?}", card.notices);
}

#[test]
fn a_key_missing_from_gw_json_falls_back_to_its_default() {
    let card = card(&[
        (".claude/gw.json", r#"{"log": "notes/log.md"}"#),
        ("notes/log.md", &log(&["| **Check** | custom |"])),
        ("docs/questions.md", QUESTIONS),
        ("docs/records/pending.md", "- a\n- b\n"),
    ]);
    assert_eq!(card.check.as_deref(), Some("custom"));
    assert_eq!(card.open_questions.len(), 1);
    assert_eq!(card.pending, Some(2));
    assert!(card.notices.is_empty(), "{:?}", card.notices);
}

#[test]
fn a_gw_json_that_cannot_be_parsed_gives_the_defaults_and_a_notice() {
    let card = card(&[
        (".claude/gw.json", "{ not json"),
        ("docs/handoff.md", &log(&["| **Check** | green |"])),
        ("docs/records/pending.md", "- a\n"),
    ]);
    assert_eq!(card.check.as_deref(), Some("green"));
    assert_eq!(card.pending, Some(1));
    let config = problems(&card, Source::Config);
    assert!(
        matches!(config.as_slice(), [Problem::Unparseable(_)]),
        "{config:?}"
    );
}

#[test]
fn a_gw_json_that_is_not_an_object_gives_the_defaults_and_a_notice() {
    let card = card(&[
        (".claude/gw.json", "[1, 2]"),
        ("docs/handoff.md", &log(&["| **Check** | green |"])),
    ]);
    assert_eq!(card.check.as_deref(), Some("green"));
    let config = problems(&card, Source::Config);
    assert!(
        matches!(config.as_slice(), [Problem::Unparseable(_)]),
        "{config:?}"
    );
}

#[test]
fn a_key_that_is_not_a_string_falls_back_to_its_default_with_a_notice() {
    let card = card(&[
        (".claude/gw.json", r#"{"log": 7, "pendingFile": "p.md"}"#),
        ("docs/handoff.md", &log(&["| **Check** | green |"])),
        ("p.md", "- a\n"),
    ]);
    assert_eq!(card.check.as_deref(), Some("green"));
    assert_eq!(card.pending, Some(1));
    let config = problems(&card, Source::Config);
    assert!(
        matches!(config.as_slice(), [Problem::Unparseable(_)]),
        "{config:?}"
    );
}

#[test]
fn a_gw_json_over_the_limit_gives_the_defaults_and_a_notice() {
    let big = format!("{{\"x\": \"{}\"}}", "a".repeat(SOURCE_LIMIT));
    let card = card(&[
        (".claude/gw.json", &big),
        ("docs/handoff.md", &log(&["| **Check** | green |"])),
    ]);
    assert_eq!(card.check.as_deref(), Some("green"));
    assert_eq!(problems(&card, Source::Config), [&Problem::TooLarge]);
}

#[test]
fn an_absolute_path_is_not_read() {
    let outside = workspace(&[("log.md", &log(&["| **Check** | outside |"]))]);
    let absolute = outside.path().join("log.md");
    let config = format!(r#"{{"log": {:?}}}"#, absolute.to_str().expect("UTF-8 path"));
    let card = card(&[(".claude/gw.json", &config)]);
    assert_eq!(card.check, None);
    assert_eq!(problems(&card, Source::Log), [&Problem::OutsideRoot]);
}

#[test]
fn a_path_with_a_parent_component_is_not_read() {
    let parent = workspace(&[("log.md", &log(&["| **Check** | outside |"]))]);
    let root = parent.path().join("repo");
    write(
        &root,
        ".claude/gw.json",
        br#"{"log": "../log.md", "pendingFile": "docs/../../log.md"}"#,
    );
    write(&root, "docs/questions.md", QUESTIONS.as_bytes());
    let card = read_card(&root, None);
    assert_eq!(card.check, None);
    assert_eq!(problems(&card, Source::Log), [&Problem::OutsideRoot]);
    assert_eq!(problems(&card, Source::Pending), [&Problem::OutsideRoot]);
    assert_eq!(card.pending, None);
    assert_eq!(card.open_questions.len(), 1, "the other sources still show");
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_workspace_is_not_read() {
    let parent = workspace(&[("log.md", &log(&["| **Check** | outside |"]))]);
    let root = parent.path().join("repo");
    fs::create_dir_all(root.join("docs")).expect("the folder");
    std::os::unix::fs::symlink(parent.path().join("log.md"), root.join("docs/handoff.md"))
        .expect("the link");
    let card = read_card(&root, None);
    assert_eq!(card.check, None);
    assert_eq!(problems(&card, Source::Log), [&Problem::OutsideRoot]);
}

// ---- Done-when 2: the log

#[test]
fn the_state_heading_is_matched_in_both_languages_and_any_case() {
    for heading in [
        "## Current state",
        "## Estado actual",
        "## Status",
        "## CURRENT STATE",
        "## estado ACTUAL",
        "##   Status of the work",
    ] {
        let text = format!("# Log\n\n{heading}\n\n| F | V |\n|---|---|\n| **Check** | ok |\n");
        let card = card(&[("docs/handoff.md", &text)]);
        assert_eq!(card.check.as_deref(), Some("ok"), "{heading}");
    }
}

#[test]
fn a_heading_that_only_starts_like_a_state_heading_is_not_one() {
    let text = "# Log\n\n## Statuses\n\n| F | V |\n|---|---|\n| **Check** | ok |\n";
    let card = card(&[("docs/handoff.md", text)]);
    assert_eq!(card.check, None);
    assert_eq!(problems(&card, Source::Log), [&Problem::NoStateSection]);
}

#[test]
fn only_the_first_state_section_and_its_first_table_are_read() {
    let text = "## Current state\n\n| F | V |\n|---|---|\n| **Check** | one |\n\n| F | V |\n|---|---|\n| **Task** | second table |\n\n## Status\n\n| F | V |\n|---|---|\n| **Next step** | second section |\n";
    let card = card(&[("docs/handoff.md", text)]);
    assert_eq!(card.check.as_deref(), Some("one"));
    assert_eq!(card.task, None);
    assert_eq!(card.next_step, None);
}

#[test]
fn rows_are_in_the_logs_order_without_the_header_and_separator() {
    let card = card_of_log(&[
        "| **Branch** | main |",
        "| **Agent language** | Spanish |",
        "| **Check** | green |",
        "| **Mood** | fine |",
    ]);
    let rows: Vec<(&str, &str)> = card
        .other_rows
        .iter()
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("Branch", "main"),
            ("Agent language", "Spanish"),
            ("Mood", "fine")
        ]
    );
}

#[test]
fn escaped_pipes_are_text_not_separators() {
    let card = card_of_log(&["| **Check** | a \\| b \\|\\| c |", "| **Other** | x |"]);
    assert_eq!(card.check.as_deref(), Some("a | b || c"));
    assert_eq!(card.other_rows.len(), 1);
}

#[test]
fn an_unescaped_pipe_in_a_value_stays_in_the_value() {
    let card = card_of_log(&["| **Check** | a | b |"]);
    assert_eq!(card.check.as_deref(), Some("a | b"));
}

#[test]
fn the_first_row_of_a_known_label_is_the_field_and_a_repeat_stays_as_a_row() {
    let card = card_of_log(&[
        "| **Fase / tarea** | first |",
        "| **Tarea en curso** | second |",
    ]);
    assert_eq!(card.task.as_deref(), Some("first"));
    assert_eq!(card.other_rows.len(), 1);
    assert_eq!(card.other_rows[0].label, "Tarea en curso");
}

macro_rules! label_test {
    ($name:ident, $field:ident, $label:expr) => {
        #[test]
        fn $name() {
            let row = format!("| **{}** | the value |", $label);
            let card = card_of_log(&["| **Other** | x |", &row]);
            assert_eq!(card.$field.as_deref(), Some("the value"));
            assert_eq!(card.other_rows.len(), 1, "only the other row is left");
            // The label also matches in any case.
            let shouted = format!("| **{}** | loud |", $label.to_uppercase());
            assert_eq!(card_of_log(&[&shouted]).$field.as_deref(), Some("loud"));
        }
    };
}

// Task: the workflow's templates (`Phase / task`, `Fase / tarea`) and the sibling repos' logs.
label_test!(label_phase_slash_task, task, "Phase / task");
label_test!(label_fase_slash_tarea, task, "Fase / tarea");
label_test!(label_tarea_en_curso, task, "Tarea en curso");
label_test!(label_task_in_progress, task, "Task in progress");
label_test!(label_task, task, "Task");
label_test!(label_tarea, task, "Tarea");
// Next step.
label_test!(label_next_step, next_step, "Next step");
label_test!(label_siguiente_paso, next_step, "Siguiente paso");
// Check.
label_test!(label_check, check, "Check");
label_test!(label_tests, check, "Tests");
// Last stable point.
label_test!(
    label_last_stable_point,
    last_stable_point,
    "Last stable point"
);
label_test!(
    label_ultimo_punto_estable,
    last_stable_point,
    "Último punto estable"
);

#[test]
fn a_branch_row_is_not_a_known_field() {
    let card = card_of_log(&["| **Tarea en curso · `feat`** | busy |"]);
    assert_eq!(card.task, None);
    assert!(card.other_rows.is_empty());
    assert_eq!(card.branch_rows.len(), 1);
    assert_eq!(card.branch_rows[0].label, "Tarea en curso");
    assert_eq!(card.branch_rows[0].branch, "feat");
    assert_eq!(card.branch_rows[0].value, "busy");
}

#[test]
fn the_current_branchs_row_comes_first_then_the_others_in_order() {
    let text = log(&[
        "| **Branch** | x |",
        "| **Current task · `a`** | row a |",
        "| **Current task · `claude/b`** | row b |",
        "| **Current task · `c`** | row c |",
    ]);
    let dir = workspace(&[("docs/handoff.md", &text)]);
    let order = |branch: Option<&str>| -> Vec<String> {
        read_card(dir.path(), branch)
            .branch_rows
            .into_iter()
            .map(|row| row.branch)
            .collect()
    };
    assert_eq!(order(Some("claude/b")), ["claude/b", "a", "c"]);
    assert_eq!(order(Some("c")), ["c", "a", "claude/b"]);
    assert_eq!(order(Some("unknown")), ["a", "claude/b", "c"]);
    assert_eq!(order(None), ["a", "claude/b", "c"]);
    // The Branch row stays among the other rows.
    let card = read_card(dir.path(), Some("c"));
    assert_eq!(card.other_rows.len(), 1);
    assert_eq!(card.other_rows[0].label, "Branch");
}

#[test]
fn a_log_with_no_state_section_gives_a_notice_not_an_empty_card() {
    let card = card(&[(
        "docs/handoff.md",
        "# Log\n\n## Done\n\n| F | V |\n|---|---|\n| **Check** | x |\n",
    )]);
    assert_eq!(problems(&card, Source::Log), [&Problem::NoStateSection]);
    assert_eq!(card.check, None);
}

#[test]
fn a_state_section_with_no_table_gives_a_notice() {
    let card = card(&[(
        "docs/handoff.md",
        "## Current state\n\nJust words.\n\n## Done\n\n| F | V |\n|---|---|\n| **Check** | x |\n",
    )]);
    assert_eq!(problems(&card, Source::Log), [&Problem::NoStateTable]);
    assert_eq!(card.check, None);
}

#[test]
fn crlf_and_a_byte_order_mark_do_not_break_the_log() {
    let text = format!(
        "\u{feff}{}",
        log(&["| **Check** | green |"]).replace('\n', "\r\n")
    );
    let card = card(&[("docs/handoff.md", &text)]);
    assert_eq!(card.check.as_deref(), Some("green"));
}

// ---- Done-when 3: questions

#[test]
fn only_open_questions_come_back_in_file_order_with_their_fields() {
    let text = "Free text before.\n\n## Q-3\n- Refs: T5\n- Status: answered\n- Question: Done?\n- Answer: yes\n\n## Q-4\n- Status: open\n- Question: Second?\n- Recommendation: Do it\n\n## Q-5\n- Status: accepted-risk\n- Question: Risky?\n\n## Q-2\n- Status: open\n- Question: Third, no recommendation?\n";
    let card = card(&[("docs/questions.md", text)]);
    assert_eq!(card.open_questions.len(), 2);
    assert_eq!(card.open_questions[0].id, "Q-4");
    assert_eq!(card.open_questions[0].question, "Second?");
    assert_eq!(
        card.open_questions[0].recommendation.as_deref(),
        Some("Do it")
    );
    assert_eq!(card.open_questions[1].id, "Q-2");
    assert_eq!(card.open_questions[1].question, "Third, no recommendation?");
    assert_eq!(card.open_questions[1].recommendation, None);
}

#[test]
fn a_questions_file_with_no_open_question_gives_none_and_no_notice() {
    let card = card(&[(
        "docs/questions.md",
        "## Q-1\n- Status: answered\n- Question: x\n",
    )]);
    assert!(card.open_questions.is_empty());
    assert!(problems(&card, Source::Questions).is_empty());
}

// ---- Done-when 4: pending

#[test]
fn pending_counts_the_top_level_entries() {
    let text = "# Pending\n\nIntro line.\n\n- one\n  - nested, not counted\n- two\n    continuation\n-not an entry\n* star\n- three\n";
    let card = card(&[("docs/records/pending.md", text)]);
    assert_eq!(card.pending, Some(3));
}

#[test]
fn an_empty_pending_file_counts_zero() {
    let card = card(&[("docs/records/pending.md", "# Pending\n")]);
    assert_eq!(card.pending, Some(0));
}

// ---- Done-when 5: plain text

#[test]
fn bold_backticks_and_links_become_plain_text_everywhere() {
    let text = "## Q-1\n- Status: open\n- Question: Is **this** `code` [a link](https://example.com/x)?\n- Recommendation: See [docs](a.md) and **do** it\n";
    let card = card(&[
        (
            "docs/handoff.md",
            &log(&[
                "| **Phase / task** | **T5** in `main`, see [the record](docs/tasks/T5.md) |",
                "| **Other** | `a` and [b](c) |",
                "| **Tarea en curso · `feat`** | **bold** [x](y) `z` |",
            ]),
        ),
        ("docs/questions.md", text),
    ]);
    assert_eq!(card.task.as_deref(), Some("T5 in main, see the record"));
    assert_eq!(card.other_rows[0].value, "a and b");
    assert_eq!(card.branch_rows[0].value, "bold x z");
    assert_eq!(card.open_questions[0].question, "Is this code a link?");
    assert_eq!(
        card.open_questions[0].recommendation.as_deref(),
        Some("See docs and do it")
    );
}

#[test]
fn a_bracket_that_is_not_a_link_is_kept() {
    let card = card_of_log(&["| **Check** | [x] done, a[1] and (b) |"]);
    assert_eq!(card.check.as_deref(), Some("[x] done, a[1] and (b)"));
}

// ---- Done-when 6: the card, each source on its own

fn healthy_files() -> Vec<(&'static str, String)> {
    vec![
        ("docs/handoff.md", log(&["| **Check** | green |"])),
        ("docs/questions.md", QUESTIONS.to_owned()),
        ("docs/records/pending.md", "- a\n- b\n".to_owned()),
    ]
}

fn broken_card(source: Source, break_it: impl Fn(&Path, &str)) -> WorkflowCard {
    let dir = scratch();
    let broken = match source {
        Source::Log => "docs/handoff.md",
        Source::Questions => "docs/questions.md",
        Source::Pending => "docs/records/pending.md",
        Source::Config => unreachable!("the three sources only"),
    };
    for (path, content) in healthy_files() {
        if path == broken {
            break_it(dir.path(), path);
        } else {
            write(dir.path(), path, content.as_bytes());
        }
    }
    read_card(dir.path(), None)
}

fn assert_others_show(card: &WorkflowCard, broken: Source) {
    assert_eq!(card.check.is_some(), broken != Source::Log, "log: {card:?}");
    assert_eq!(card.open_questions.len() == 1, broken != Source::Questions);
    assert_eq!(card.pending.is_some(), broken != Source::Pending);
    assert!(
        card.notices.iter().all(|notice| notice.source == broken),
        "{:?}",
        card.notices
    );
}

fn each_source(break_it: impl Fn(&Path, &str) + Copy, expected: Problem) {
    for source in [Source::Log, Source::Questions, Source::Pending] {
        let card = broken_card(source, break_it);
        assert_eq!(problems(&card, source), [&expected], "{source:?}");
        assert_others_show(&card, source);
    }
}

#[test]
fn a_missing_source_gives_its_own_notice() {
    each_source(|_, _| {}, Problem::Missing);
}

#[test]
fn a_folder_where_a_source_should_be_gives_an_unreadable_notice() {
    for source in [Source::Log, Source::Questions, Source::Pending] {
        let card = broken_card(source, |root, path| {
            fs::create_dir_all(root.join(path)).expect("a folder");
        });
        let found = problems(&card, source);
        assert!(
            matches!(found.as_slice(), [Problem::Unreadable(_)]),
            "{source:?}: {found:?}"
        );
        assert_others_show(&card, source);
    }
}

#[test]
fn a_source_that_is_not_utf8_gives_its_own_notice() {
    each_source(
        |root, path| write(root, path, b"## Q-1\n\xff\xfe\n"),
        Problem::NotUtf8,
    );
}

#[test]
fn a_source_over_one_mebibyte_gives_its_own_notice() {
    each_source(
        |root, path| write(root, path, &vec![b'a'; SOURCE_LIMIT + 1]),
        Problem::TooLarge,
    );
}

#[test]
fn a_source_of_exactly_one_mebibyte_is_read() {
    let mut text = b"- a\n".to_vec();
    text.resize(SOURCE_LIMIT, b'x');
    let dir = workspace(&[]);
    write(dir.path(), "docs/records/pending.md", &text);
    let card = read_card(dir.path(), None);
    assert_eq!(card.pending, Some(1));
    assert!(problems(&card, Source::Pending).is_empty());
}

#[test]
fn a_source_outside_the_root_gives_its_own_notice() {
    let dir = workspace(&[
        (".claude/gw.json", r#"{"questions": {"path": "../q.md"}}"#),
        ("docs/handoff.md", &log(&["| **Check** | green |"])),
        ("docs/records/pending.md", "- a\n"),
    ]);
    let card = read_card(dir.path(), None);
    assert_eq!(problems(&card, Source::Questions), [&Problem::OutsideRoot]);
    assert_eq!(card.check.as_deref(), Some("green"));
    assert_eq!(card.pending, Some(1));
}

#[test]
fn a_workspace_with_no_workflow_files_gives_one_notice_per_source() {
    let card = card(&[]);
    let sources: Vec<Source> = card.notices.iter().map(|notice| notice.source).collect();
    assert_eq!(sources, [Source::Log, Source::Questions, Source::Pending]);
    assert!(
        card.notices
            .iter()
            .all(|notice| notice.problem == Problem::Missing)
    );
    assert_eq!(card.pending, None);
}

#[test]
fn a_notice_says_which_source_and_why_in_words() {
    let card = card(&[]);
    let text = card.notices[0].to_string();
    assert!(text.contains("docs/handoff.md"), "{text}");
    assert!(text.contains("does not exist"), "{text}");
}

#[test]
fn the_card_can_cross_threads() {
    fn send<T: Send + 'static>() {}
    send::<WorkflowCard>();
}

#[test]
fn a_state_table_with_only_a_header_gives_the_no_table_notice() {
    let text = "# Log\n\n## Current state\n\n| Field | Value |\n|---|---|\n\n## Next\n";
    let card = card(&[("docs/handoff.md", text)]);
    assert_eq!(problems(&card, Source::Log), vec![&Problem::NoStateTable]);
    assert!(card.task.is_none() && card.other_rows.is_empty());
}

#[test]
fn the_archived_summary_line_is_not_a_pending_item() {
    let english = "# Pending\n\n- one\n- **Archived (2026-12-01):** 3 item(s) of versions already published (≤ 0.1.0) in [archive.md](archive.md)\n- two\n";
    let spanish = "- **Archivado (2026-12-01):** 3 elemento(s) de versiones ya publicadas (≤ 0.1.0) en [a.md](a.md)\n- one\n- two\n- three\n- four\n-not an item\n- **Archived** (bold, not the summary)\n";
    let count = |text: &str| card(&[("docs/records/pending.md", text)]).pending;
    assert_eq!(count(english), Some(2));
    assert_eq!(count(spanish), Some(5));
}

#[test]
fn a_cell_of_unclosed_brackets_is_read_in_linear_time() {
    // A bound on the work, not a race: a quadratic scan over half a MiB of `[` takes minutes, the linear pass
    // milliseconds even in a debug build. The generous cap keeps a slow CI machine from failing it.
    for cell in ["[".repeat(1 << 19), "[a](".repeat(1 << 17)] {
        let row = format!("| **Check** | {cell} |");
        let started = std::time::Instant::now();
        let card = card_of_log(&[&row]);
        let spent = started.elapsed();
        assert_eq!(card.check.as_deref(), Some(cell.as_str()));
        assert!(spent.as_secs() < 10, "reading the card took {spent:?}");
    }
}
