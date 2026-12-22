//! The GPU lock probe (T18, T50) against fake `gvrun` and `grun` scripts.

use gvade_core::gpu::{GpuState, Grun};

#[cfg(windows)]
#[test]
fn windows_is_unsupported() {
    assert_eq!(Grun::default().probe(), GpuState::Unsupported);
}

#[cfg(unix)]
mod unix {
    use std::fs;
    use std::io::ErrorKind;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use gvade_core::gpu::{Hold, Holder, Status, Unreadable, Wait, Warning};

    use super::*;

    /// Probes a `grun` whose body is `script`.
    fn probe_with(script: &str, deadline: Duration) -> GpuState {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("grun");
        write_script(&program, script);
        settled(&Grun::new(&program).with_deadline(deadline))
    }

    fn write_script(program: &Path, script: &str) {
        fs::write(program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn settled(grun: &Grun) -> GpuState {
        loop {
            // A test forking at the same time may still hold the script open for writing.
            match grun.probe() {
                GpuState::Unreadable(Unreadable::Io(ErrorKind::ExecutableFileBusy)) => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                state => return state,
            }
        }
    }

    fn probe(script: &str) -> GpuState {
        probe_with(script, Duration::from_secs(10))
    }

    /// Probes a `grun` that prints `report`, and only for `status --json`.
    fn printing(report: &str) -> GpuState {
        probe(&format!(
            "[ \"$*\" = 'status --json' ] || exit 64\ncat <<'END'\n{report}\nEND"
        ))
    }

    fn report(gpu: &str, rest: &str) -> String {
        format!(r#"{{"schema":"grun.status/0","resources":{{"gpu":{gpu}}}{rest}}}"#)
    }

    fn read(state: GpuState) -> Status {
        match state {
            GpuState::Read(status) => *status,
            other => panic!("not read: {other:?}"),
        }
    }

    fn unreadable(state: GpuState) -> Unreadable {
        match state {
            GpuState::Unreadable(reason) => reason,
            other => panic!("not unreadable: {other:?}"),
        }
    }

    #[test]
    fn a_missing_program_is_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let grun = Grun::new(dir.path().join("grun"));
        assert_eq!(grun.probe(), GpuState::NotInstalled);
    }

    /// Probes with the scripts given as `gvrun`, falling back to `grun`; `None` leaves that program missing.
    fn probe_both(gvrun: Option<&str>, grun: Option<&str>) -> GpuState {
        let dir = tempfile::tempdir().unwrap();
        let (first, second) = (dir.path().join("gvrun"), dir.path().join("grun"));
        for (program, script) in [(&first, gvrun), (&second, grun)] {
            if let Some(script) = script {
                write_script(program, script);
            }
        }
        settled(&Grun::with_fallback(first, second))
    }

    /// A script that reports a GPU with this `busy`.
    fn answering(schema: &str, busy: bool) -> String {
        format!(r#"echo '{{"schema":"{schema}","resources":{{"gpu":{{"busy":{busy}}}}}}}'"#)
    }

    #[test]
    fn only_grun_there_is_run() {
        let grun = answering("grun.status/0", true);
        assert_eq!(read(probe_both(None, Some(&grun))).held(), Hold::Held);
    }

    #[test]
    fn only_gvrun_there_is_run() {
        let gvrun = answering("gvrun.status/0", true);
        assert_eq!(read(probe_both(Some(&gvrun), None)).held(), Hold::Held);
    }

    #[test]
    fn gvrun_wins_over_grun() {
        let gvrun = answering("gvrun.status/0", true);
        let grun = answering("grun.status/0", false);
        let state = probe_both(Some(&gvrun), Some(&grun));
        assert_eq!(read(state).held(), Hold::Held);
    }

    #[test]
    fn neither_there_is_not_installed() {
        assert_eq!(probe_both(None, None), GpuState::NotInstalled);
    }

    #[test]
    fn a_failing_gvrun_does_not_fall_back() {
        let grun = answering("grun.status/0", false);
        assert_eq!(
            unreadable(probe_both(Some("exit 3"), Some(&grun))),
            Unreadable::Exit {
                code: Some(3),
                stderr: None,
            }
        );
    }

    #[test]
    fn both_schemas_are_read_from_either_program() {
        for schema in ["gvrun.status/0", "grun.status/0"] {
            let script = answering(schema, false);
            for state in [
                probe_both(Some(&script), None),
                probe_both(None, Some(&script)),
            ] {
                assert_eq!(state.held(), Hold::Free, "{schema}: {state:?}");
            }
        }
    }

    #[test]
    fn a_free_gpu_with_resources_apps_and_ollama() {
        let status = read(printing(
            r#"{"schema":"grun.status/0","new_field":1,"quotas":{"x":{}},
            "resources":{
              "zzz":{"capacity":1,"slots":[],"waits":[]},
              "gpu":{"busy":false,"capacity":1,"holder":{},"waits":[]},
              "cpu":{"capacity":2,"waits":[{"app":null,"pid":9,"resource":"cpu","entry":null,"since":null}],
                "slots":[{"slot":0,"busy":false,"holder":null},{"slot":1,"busy":true,"holder":{}},
                  {"slot":2,"busy":true,"holder":{"app":"tts","pid":7,"entry":3,"since":"s","extra":[]}}]}},
            "apps":[{"app":"img","pid":5,"roles":["server","worker"],"port":8188,"data":"/d","since":null,
                "queue":{"exists":true,"readable":true,"counts":{"running":1,"pending":4}}},
              {"app":"b","pid":6,"roles":[],"port":null,"data":null,"since":null,"queue":null}],
            "ollama":{"url":"http://127.0.0.1:11434","reachable":true,"loaded":["qwen:7b"]},
            "warnings":[]}"#,
        ));
        assert_eq!(status.held(), Hold::Free);
        assert_eq!(status.gpu.holder, Holder::default());
        let names: Vec<_> = status.resources.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["cpu", "zzz"]);
        let cpu = &status.resources[0];
        assert_eq!(cpu.capacity, Some(2));
        assert_eq!(cpu.waits[0].pid, Some(9));
        assert_eq!(cpu.slots[0].holder, None);
        assert_eq!(cpu.slots[1].holder, Some(Holder::default()));
        let held = cpu.slots[2].holder.as_ref().unwrap();
        assert_eq!(held.app.as_deref(), Some("tts"));
        assert_eq!(held.entry.as_deref(), Some("3"));
        assert_eq!(status.apps[0].roles, ["server", "worker"]);
        assert_eq!(status.apps[0].port, Some(8188));
        assert_eq!(
            status.apps[0].queue.as_ref().unwrap().counts,
            [("pending".to_owned(), 4), ("running".to_owned(), 1)]
        );
        assert_eq!(status.apps[1].queue, None);
        assert_eq!(status.ollama.reachable, Some(true));
        assert_eq!(status.ollama.loaded, ["qwen:7b"]);
        assert!(status.warnings.is_empty());
    }

    #[test]
    fn a_busy_gpu_names_its_holder_and_its_waiter() {
        let status = read(printing(&report(
            r#"{"busy":true,"capacity":1,
              "holder":{"app":"img","pid":41,"entry":"job-1","since":"2026-12-21T10:00:00Z"},
              "waits":[{"app":"ade","pid":42,"resource":"gpu","entry":8,"since":null}]}"#,
            "",
        )));
        assert_eq!(status.held(), Hold::Held);
        assert_eq!(
            status.gpu.holder,
            Holder {
                app: Some("img".into()),
                pid: Some(41),
                entry: Some("job-1".into()),
                since: Some("2026-12-21T10:00:00Z".into()),
            }
        );
        assert_eq!(
            status.gpu.waits,
            [Wait {
                app: Some("ade".into()),
                pid: Some(42),
                resource: Some("gpu".into()),
                entry: Some("8".into()),
                since: None,
            }]
        );
    }

    #[test]
    fn an_empty_holder_of_a_busy_gpu_is_still_held() {
        let status = read(printing(&report(
            r#"{"busy":true,"holder":{},"waits":[]}"#,
            "",
        )));
        assert_eq!(status.held(), Hold::Held);
        assert_eq!(status.gpu.holder, Holder::default());
    }

    #[test]
    fn the_state_answers_held_only_when_it_was_read() {
        let held = printing(&report(r#"{"busy":true}"#, ""));
        assert_eq!(held.held(), Hold::Held, "read, busy");
        let free = printing(&report(r#"{"busy":false}"#, ""));
        assert_eq!(free.held(), Hold::Free, "read, not busy");
        let unknown = printing(&report("{}", ""));
        assert_eq!(unknown.held(), Hold::Unknown, "read, busy unknown");
        let dir = tempfile::tempdir().unwrap();
        let missing = Grun::new(dir.path().join("grun")).probe();
        assert_eq!(missing, GpuState::NotInstalled);
        assert_eq!(missing.held(), Hold::Unknown, "not installed");
        let failed = probe("exit 3");
        assert!(matches!(failed, GpuState::Unreadable(_)), "{failed:?}");
        assert_eq!(failed.held(), Hold::Unknown, "unreadable");
        assert_eq!(GpuState::Unsupported.held(), Hold::Unknown, "unsupported");
    }

    #[test]
    fn an_unknown_busy_is_not_free() {
        for gpu in [r#"{"busy":null,"holder":null,"waits":null}"#, "{}"] {
            let status = read(printing(&report(gpu, "")));
            assert_eq!(status.held(), Hold::Unknown, "{gpu}");
        }
    }

    #[test]
    fn warnings_keep_their_code_and_params_known_or_not() {
        let status = read(printing(&report(
            r#"{"busy":false}"#,
            r#","warnings":[
              {"code":"status.port_repeated","params":{"port":8188,"apps":"a, b"}},
              {"code":"status.from_the_future","params":{"list":[1],"gone":null}},
              {"code":"status.dead_record"}]"#,
        )));
        let warning = |code: &str, params: &[(&str, &str)]| Warning {
            code: code.into(),
            params: params
                .iter()
                .map(|&(name, value)| (name.into(), value.into()))
                .collect(),
        };
        assert_eq!(
            status.warnings,
            [
                warning(
                    "status.port_repeated",
                    &[("apps", "a, b"), ("port", "8188")]
                ),
                warning("status.from_the_future", &[("list", "[1]")]),
                warning("status.dead_record", &[]),
            ]
        );
    }

    #[test]
    fn another_schema_is_unreadable_and_named() {
        assert_eq!(
            unreadable(printing(r#"{"schema":"grun.status/1"}"#)),
            Unreadable::Schema(Some("grun.status/1".into()))
        );
        assert_eq!(unreadable(printing("{}")), Unreadable::Schema(None));
        assert_eq!(
            unreadable(printing(r#"{"schema":"other.status/0"}"#)),
            Unreadable::Schema(Some("other.status/0".into()))
        );
    }

    #[test]
    fn what_is_not_a_report_is_malformed() {
        for text in ["not json", "", "[]", r#"{"schema":"grun.status/0"}"#] {
            assert_eq!(
                unreadable(printing(text)),
                Unreadable::Malformed,
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_non_zero_exit_gives_the_code_and_the_last_error_line() {
        assert_eq!(
            unreadable(probe("echo first >&2\necho 'grun: broken' >&2\nexit 3")),
            Unreadable::Exit {
                code: Some(3),
                stderr: Some("grun: broken".into()),
            }
        );
    }

    #[test]
    fn an_endless_output_is_too_large() {
        assert_eq!(unreadable(probe("exec yes")), Unreadable::TooLarge);
    }

    #[test]
    fn a_program_that_never_ends_times_out() {
        let started = Instant::now();
        // The `sleep` is a grandchild that holds both pipes.
        let state = probe_with("sleep 60\n:", Duration::from_millis(300));
        assert_eq!(unreadable(state), Unreadable::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_grandchild_left_holding_the_pipe_does_not_hang_the_probe() {
        let started = Instant::now();
        let state = probe(&format!(
            "echo '{}'\nsleep 60 &",
            report(r#"{"busy":false}"#, "")
        ));
        assert_eq!(read(state).held(), Hold::Free);
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
