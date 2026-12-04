//! T1 footprint spike shell in Freya 0.5.4. Contract: spike/SPEC.md.
use std::{
    cell::RefCell,
    fs,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use freya::{prelude::*, terminal::*};
use freya_winit::plugins::{FreyaPlugin, PluginEvent, PluginHandle};

// Palette (SPEC.md)
const FONDO: (u8, u8, u8) = (0x0d, 0x17, 0x1e);
const SUPERFICIE: (u8, u8, u8) = (0x11, 0x1f, 0x29);
const SUPERFICIE2: (u8, u8, u8) = (0x16, 0x24, 0x2e);
const FILETE: (u8, u8, u8) = (0x2b, 0x3d, 0x49);
const TINTA: (u8, u8, u8) = (0xe6, 0xee, 0xf3);
const TINTA2: (u8, u8, u8) = (0x9f, 0xb2, 0xbf);
const PETROL: (u8, u8, u8) = (0x00, 0x97, 0xac);
const CELESTE: (u8, u8, u8) = (0x1a, 0xa6, 0xdf);

const FONT: &str = "DejaVu Sans Mono";
const ROW_H: f32 = 22.0;
const LINE_H: f32 = 20.0;

static STREAMING: AtomicBool = AtomicBool::new(false);

thread_local! {
    static FRAMES: RefCell<FrameLog> = RefCell::new(FrameLog::default());
}

#[derive(Default)]
struct FrameLog {
    first_done: bool,
    last: Option<Instant>,
    intervals_ms: Vec<f64>,
}

fn mono_ns() -> u128 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u128 * 1_000_000_000 + ts.tv_nsec as u128
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Observes every presented frame (PluginEvent::AfterPresenting).
struct FramePlugin;

impl FreyaPlugin for FramePlugin {
    fn plugin_id(&self) -> &'static str {
        "gvade-frame-probe"
    }
    fn on_event(&mut self, event: &mut PluginEvent, _handle: PluginHandle) {
        if let PluginEvent::AfterPresenting { .. } = event {
            let now = Instant::now();
            FRAMES.with(|f| {
                let mut f = f.borrow_mut();
                if !f.first_done {
                    f.first_done = true;
                    say(&format!("GVADE_FIRST_FRAME {}", mono_ns()));
                }
                if STREAMING.load(Ordering::Relaxed) {
                    if let Some(prev) = f.last {
                        f.intervals_ms.push(now.duration_since(prev).as_secs_f64() * 1000.0);
                    }
                    f.last = Some(now);
                }
            });
        }
    }
}

fn env_path(name: &str, default: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(default))
}

fn pane_title(text: &str) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(24.))
        .background(SUPERFICIE2)
        .padding((0., 8.))
        .main_align(Alignment::center())
        .child(label().text(text.to_string()).color(TINTA2).font_family(FONT).font_size(14.))
}

fn vsep() -> Rect {
    rect().width(Size::px(1.)).height(Size::fill()).background(FILETE)
}

fn hsep() -> Rect {
    rect().width(Size::fill()).height(Size::px(1.)).background(FILETE)
}

fn app() -> impl IntoElement {
    let root = env_path("GVADE_ROOT", ".");
    let text_path = env_path("GVADE_TEXT", "spike/fixtures/text.txt");
    let stream_path = env_path("GVADE_STREAM", "spike/fixtures/stream.txt");
    let frames_path = std::env::var_os("GVADE_FRAMES").map(PathBuf::from);

    // Files: dirs first, then by name.
    let entries = use_hook(move || {
        let mut v: Vec<(bool, String)> = fs::read_dir(&root)
            .map(|rd| {
                rd.flatten()
                    .map(|e| {
                        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                        (is_dir, e.file_name().to_string_lossy().into_owned())
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        v
    });
    let mut selected = use_state(|| 0usize);

    // Text view lines (virtualised below).
    let lines: &'static [String] = use_hook(move || {
        let s = fs::read_to_string(&text_path).unwrap_or_default();
        let v: Vec<String> = s.lines().map(|l| l.replace('\t', "    ")).collect();
        &*Box::leak(v.into_boxed_slice())
    });
    let mut text_scroll = use_scroll_controller(ScrollConfig::default);

    // Stream.
    let mut stream_text = use_state(String::new);
    let mut stream_scroll = use_scroll_controller(ScrollConfig::default);

    // Terminal.
    let term = use_state(|| {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let mut cmd = CommandBuilder::new(shell);
        cmd.env("TERM", "xterm-256color");
        TerminalHandle::new(TerminalId::new(), PtyBackend::new(cmd), None).ok()
    });
    let term_focus = use_a11y();

    // Frame driver: one loop; a word every 20 ms, one text line per frame, continuous redraws.
    use_hook(move || {
        let words: Vec<String> = fs::read_to_string(&stream_path)
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let platform = Platform::get().current_window();
        let ticker = RenderingTicker::get();
        let bench = frames_path.is_some();
        spawn(async move {
            // Wait for the first presented frame.
            loop {
                platform.request_redraw();
                ticker.tick().await;
                if FRAMES.with(|f| f.borrow().first_done) {
                    break;
                }
            }
            STREAMING.store(true, Ordering::Relaxed);
            let start = Instant::now();
            let mut next = 0usize;
            while next < words.len() {
                let due = ((start.elapsed().as_millis() / 20) as usize + 1).min(words.len());
                if due > next {
                    let mut t = stream_text.write();
                    for w in &words[next..due] {
                        if !t.is_empty() {
                            t.push(' ');
                        }
                        t.push_str(w);
                    }
                    next = due;
                    drop(t);
                    stream_scroll.scroll_to(ScrollPosition::End, Direction::Vertical);
                }
                if bench {
                    let y = text_scroll.position().y as i32;
                    text_scroll.scroll_to_y(y - LINE_H as i32);
                }
                platform.request_redraw();
                ticker.tick().await;
            }
            // Wait for the ticker once more so the last frame is logged, then report.
            STREAMING.store(false, Ordering::Relaxed);
            let intervals = FRAMES.with(|f| std::mem::take(&mut f.borrow_mut().intervals_ms));
            if let Some(p) = &frames_path {
                let mut s = String::new();
                for i in &intervals {
                    s.push_str(&format!("{i:.3}\n"));
                }
                let _ = fs::write(p, s);
            }
            say(&format!("GVADE_STREAM_DONE {}", intervals.len()));
        });
    });

    // ---- Panes ----
    let files = rect()
        .width(Size::px(240.))
        .height(Size::fill())
        .background(SUPERFICIE)
        .vertical()
        .child(pane_title("Files"))
        .child(
            ScrollView::new().child(rect().vertical().width(Size::fill()).children(
                entries.iter().enumerate().map(|(i, (is_dir, name))| -> Element {
                    let marker = if i == *selected.read() { PETROL } else { SUPERFICIE };
                    let shown = if *is_dir { format!("{name}/") } else { name.clone() };
                    rect()
                        .key(i)
                        .horizontal()
                        .width(Size::fill())
                        .height(Size::px(ROW_H))
                        .on_press(move |_| selected.set(i))
                        .child(rect().width(Size::px(4.)).height(Size::fill()).background(marker))
                        .child(
                            rect().height(Size::fill()).padding((0., 8.)).main_align(Alignment::center()).child(
                                label().text(shown).color(TINTA).font_family(FONT).font_size(14.).max_lines(1),
                            ),
                        )
                        .into()
                }),
            )),
        );

    let text_view = rect()
        .width(Size::px(1280. - 240. - 320. - 2.))
        .height(Size::fill())
        .background(FONDO)
        .vertical()
        .child(pane_title("Text view"))
        .child(
            VirtualScrollView::new_controlled(
                move |item, _: &()| {
                    let i = item.index;
                    rect()
                        .key(i)
                        .horizontal()
                        .height(Size::px(item.size))
                        .child(
                            rect().width(Size::px(56.)).padding((0., 8., 0., 0.)).child(
                                label()
                                    .text(format!("{:>5}", i + 1))
                                    .color(TINTA2)
                                    .font_family(FONT)
                                    .font_size(14.)
                                    .max_lines(1),
                            ),
                        )
                        .child(
                            label()
                                .text(lines[i].clone())
                                .color(TINTA)
                                .font_family(FONT)
                                .font_size(14.)
                                .max_lines(1),
                        )
                        .into()
                },
                text_scroll,
            )
            .length(lines.len())
            .item_size(LINE_H),
        );

    let stream = rect()
        .width(Size::px(320.))
        .height(Size::fill())
        .background(SUPERFICIE)
        .vertical()
        .child(pane_title("Stream"))
        .child(
            ScrollView::new_controlled(stream_scroll).child(
                rect().width(Size::fill()).padding(8.).child(
                    label().text(stream_text.read().clone()).color(TINTA).font_family(FONT).font_size(14.),
                ),
            ),
        );

    let terminal = rect()
        .width(Size::fill())
        .height(Size::px(240.))
        .background(SUPERFICIE2)
        .vertical()
        .child(pane_title("Terminal"))
        .child(match term.read().clone() {
            Some(handle) => rect()
                .width(Size::fill())
                .height(Size::fill())
                .child(
                    Terminal::new(handle.clone())
                        .a11y_id(term_focus)
                        .font_family(FONT)
                        .font_size(14.)
                        .foreground(TINTA)
                        .background(SUPERFICIE2)
                        .on_mouse_down(move |_| term_focus.request_focus())
                        .on_key_down(move |e: Event<KeyboardEventData>| {
                            let _ = handle.write_key(&e.key, e.modifiers);
                        }),
                )
                .into_element(),
            None => label().text("terminal failed to start").color(TINTA).into_element(),
        });

    let strip = rect()
        .width(Size::fill())
        .height(Size::px(24.))
        .horizontal()
        .child(
            rect()
                .width(Size::px(640.))
                .height(Size::fill())
                .background(PETROL)
                .padding((0., 8.))
                .main_align(Alignment::center())
                .child(label().text("petrol #0097ac").color(TINTA).font_family(FONT).font_size(14.)),
        )
        .child(
            rect()
                .width(Size::px(640.))
                .height(Size::fill())
                .background(CELESTE)
                .padding((0., 8.))
                .main_align(Alignment::center())
                .child(label().text("celeste #1aa6df").color(FONDO).font_family(FONT).font_size(14.)),
        );

    rect()
        .expanded()
        .background(FONDO)
        .vertical()
        .child(strip)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(800. - 24. - 1. - 240.))
                .horizontal()
                .child(files)
                .child(vsep())
                .child(text_view)
                .child(vsep())
                .child(stream),
        )
        .child(hsep())
        .child(terminal)
}

extern "C" fn on_term(_: libc::c_int) {
    // Closing the process closes the PTY master; the shell gets SIGHUP.
    unsafe { libc::_exit(0) };
}

fn main() {
    unsafe {
        libc::signal(libc::SIGTERM, on_term as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }
    let _ = Duration::from_millis(0);
    launch(
        LaunchConfig::new()
            .with_plugin(FramePlugin)
            .with_default_font(FONT)
            .with_window(
                WindowConfig::new(app)
                    .with_title("GVADE spike — Freya")
                    .with_size(1280., 800.)
                    .with_resizable(false)
                    .with_background(FONDO),
            ),
    );
}
