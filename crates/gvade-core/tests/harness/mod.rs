//! A small test runner for `harness = false` targets whose binary re-runs itself as a fake child process: libtest
//! writes a banner to stdout before any test, which would corrupt the protocol the fake child speaks there.

use std::env;
use std::panic;
use std::process::{self, Command};

/// Set on the re-run binary, naming the behaviour of the fake child.
const FAKE_CHILD: &str = "GVADE_FAKE_CHILD";

/// The command that runs this test binary again as the fake child `mode`.
pub fn fake_child(mode: &str) -> Command {
    let mut command = Command::new(env::current_exe().expect("the path of the test binary"));
    command.env(FAKE_CHILD, mode);
    command
}

/// The body of `main`: acts as the fake child when asked to, and otherwise runs `tests`, honouring the name filters,
/// `--exact`, `--skip`, `--list` and `--ignored` (nothing here is ignored) that cargo passes on.
pub fn main(child: fn(&str), tests: &[(&str, fn())]) {
    if let Ok(mode) = env::var(FAKE_CHILD) {
        child(&mode);
        process::exit(0);
    }
    let mut filters = Vec::new();
    let mut skips = Vec::new();
    let (mut exact, mut list, mut only_ignored) = (false, false, false);
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--exact" => exact = true,
            "--list" => list = true,
            "--ignored" => only_ignored = true,
            "--skip" => skips.extend(args.next()),
            "--test-threads" | "--format" | "--color" | "-Z" => drop(args.next()),
            flag if flag.starts_with('-') => {}
            _ => filters.push(arg),
        }
    }
    let selected: Vec<_> = tests
        .iter()
        .filter(|_| !only_ignored)
        .filter(|(name, _)| {
            let matches = |filter: &String| {
                if exact {
                    name == filter
                } else {
                    name.contains(filter.as_str())
                }
            };
            (filters.is_empty() || filters.iter().any(matches)) && !skips.iter().any(matches)
        })
        .collect();
    if list {
        for (name, _) in &selected {
            println!("{name}: test");
        }
        return;
    }
    println!("\nrunning {} tests", selected.len());
    let mut failed = 0;
    for (name, test) in &selected {
        let passed = panic::catch_unwind(test).is_ok();
        println!("test {name} ... {}", if passed { "ok" } else { "FAILED" });
        failed += usize::from(!passed);
    }
    println!(
        "\ntest result: {}. {} passed; {failed} failed\n",
        if failed == 0 { "ok" } else { "FAILED" },
        selected.len() - failed
    );
    if failed > 0 {
        process::exit(101);
    }
}

/// Lists test functions with their names.
#[macro_export]
macro_rules! tests {
    ($($test:ident),* $(,)?) => {
        &[$((stringify!($test), $test as fn())),*]
    };
}
