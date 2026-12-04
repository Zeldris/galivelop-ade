use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::io::{Read, Write};
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};

#[derive(Serialize)]
struct Entry { name: String, dir: bool }

#[derive(Serialize)]
struct Config { frames: bool, entries: Vec<Entry> }

#[derive(Default)]
struct Pty {
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Option<Box<dyn Write + Send>>>,
}

fn env_or(k: &str, d: &str) -> String { std::env::var(k).unwrap_or_else(|_| d.to_string()) }

#[tauri::command]
fn get_config() -> Config {
    let root = env_or("GVADE_ROOT", ".");
    let mut entries: Vec<Entry> = std::fs::read_dir(&root)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| Entry {
            name: e.file_name().to_string_lossy().into_owned(),
            dir: e.path().is_dir(),
        }).collect())
        .unwrap_or_default();
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.cmp(&b.name)));
    Config { frames: std::env::var("GVADE_FRAMES").is_ok(), entries }
}

#[tauri::command]
fn read_text() -> String {
    std::fs::read_to_string(env_or("GVADE_TEXT", "spike/fixtures/text.txt")).unwrap_or_default()
}

#[tauri::command]
fn read_stream() -> String {
    std::fs::read_to_string(env_or("GVADE_STREAM", "spike/fixtures/stream.txt")).unwrap_or_default()
}

#[tauri::command]
fn first_frame() {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    let ns = ts.tv_sec as i128 * 1_000_000_000 + ts.tv_nsec as i128;
    println!("GVADE_FIRST_FRAME {ns}");
    let _ = std::io::stdout().flush();
}

#[tauri::command]
fn stream_done(intervals: Vec<f64>) {
    if let Ok(path) = std::env::var("GVADE_FRAMES") {
        let body: String = intervals.iter().map(|v| format!("{v:.3}\n")).collect();
        let _ = std::fs::write(path, body);
        println!("GVADE_STREAM_DONE {}", intervals.len());
        let _ = std::io::stdout().flush();
    }
}

#[tauri::command]
fn pty_start(app: tauri::AppHandle, state: State<Pty>, cols: u16, rows: u16) -> Result<(), String> {
    let pair = native_pty_system()
        .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| e.to_string())?;
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut cmd = CommandBuilder::new(shell);
    cmd.env("TERM", "xterm-256color");
    let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    *state.writer.lock().unwrap() = Some(pair.master.take_writer().map_err(|e| e.to_string())?);
    *state.master.lock().unwrap() = Some(pair.master);
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 { break; }
            let _ = app.emit("pty-out", buf[..n].to_vec());
        }
        let _ = child.wait();
    });
    Ok(())
}

#[tauri::command]
fn pty_write(state: State<Pty>, data: Vec<u8>) {
    if let Some(w) = state.writer.lock().unwrap().as_mut() {
        let _ = w.write_all(&data);
        let _ = w.flush();
    }
}

#[tauri::command]
fn pty_resize(state: State<Pty>, cols: u16, rows: u16) {
    if let Some(m) = state.master.lock().unwrap().as_ref() {
        let _ = m.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }
}

static TERM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
extern "C" fn on_term(_: libc::c_int) { TERM.store(true, std::sync::atomic::Ordering::SeqCst); }

fn main() {
    unsafe { libc::signal(libc::SIGTERM, on_term as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    tauri::Builder::default()
        .manage(Pty::default())
        .setup(|app| {
            // SIGTERM sets a flag; this thread (1 wake-up per 500 ms, negligible) asks the app to exit cleanly.
            let h = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                if TERM.load(std::sync::atomic::Ordering::SeqCst) { h.exit(0); }
            });
            let _ = app.get_webview_window("main");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config, read_text, read_stream, first_frame, stream_done, pty_start, pty_write, pty_resize
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri app");
}
