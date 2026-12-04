// T1 footprint spike: iced shell following spike/SPEC.md. Throwaway code.
use std::io::Write;
use std::time::{Duration, Instant};

use iced::widget::{column, container, mouse_area, row, scrollable, text, Column, Id};
use iced::{
    mouse, Border, Color, Element, Font, Length, Size, Subscription, Task, Theme,
};

const FONT: Font = Font::with_name("DejaVu Sans Mono");
const SIZE: f32 = 14.0;
const LINE_H: f32 = 18.0;
const ROW_H: f32 = 22.0;
const TITLE_H: f32 = 24.0;
const VISIBLE_LINES: usize = 40; // 512 px pane / 18 px + margin; only these are laid out

const fn c(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}
const FONDO: Color = c(0x0d, 0x17, 0x1e);
const SUPERFICIE: Color = c(0x11, 0x1f, 0x29);
const SUPERFICIE2: Color = c(0x16, 0x24, 0x2e);
const FILETE: Color = c(0x2b, 0x3d, 0x49);
const TINTA: Color = c(0xe6, 0xee, 0xf3);
const TINTA2: Color = c(0x9f, 0xb2, 0xbf);
const PETROL: Color = c(0x00, 0x97, 0xac);
const CELESTE: Color = c(0x1a, 0xa6, 0xdf);

fn mono_ns() -> u128 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u128 * 1_000_000_000 + ts.tv_nsec as u128
}

fn say(line: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

extern "C" fn on_term(_: libc::c_int) {
    unsafe { libc::_exit(0) }
}

struct App {
    files: Vec<(String, bool)>,
    selected: usize,
    lines: Vec<String>,
    top: usize,
    words: Vec<String>,
    shown: usize,
    stream: String,
    started: bool,
    streaming: bool,
    bench: Option<String>,
    last_frame: Option<Instant>,
    intervals: Vec<f64>,
    term: iced_term::Terminal,
}

#[derive(Debug, Clone)]
enum Msg {
    Frame(Instant),
    Word,
    Select(usize),
    Wheel(mouse::ScrollDelta),
    Term(iced_term::Event),
}

fn env_or(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.to_string())
}

fn boot() -> (App, Task<Msg>) {
    let root = env_or("GVADE_ROOT", ".");
    let mut files: Vec<(String, bool)> = std::fs::read_dir(&root)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        e.path().is_dir(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let text_s = std::fs::read(env_or("GVADE_TEXT", "spike/fixtures/text.txt")).unwrap_or_default();
    let lines = String::from_utf8_lossy(&text_s).lines().map(String::from).collect();
    let stream_s = std::fs::read(env_or("GVADE_STREAM", "spike/fixtures/stream.txt")).unwrap_or_default();
    let words = String::from_utf8_lossy(&stream_s).split_whitespace().map(String::from).collect();

    let program = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut palette = iced_term::ColorPalette::default();
    palette.background = "#16242e".into();
    palette.foreground = "#e6eef3".into();
    let settings = iced_term::settings::Settings {
        font: iced_term::settings::FontSettings {
            size: SIZE,
            font_type: FONT,
            ..Default::default()
        },
        theme: iced_term::settings::ThemeSettings::new(Box::new(palette)),
        backend: iced_term::settings::BackendSettings {
            program,
            ..Default::default()
        },
    };
    let term = iced_term::Terminal::new(0, settings).expect("terminal");
    let focus = iced_term::TerminalView::focus(term.widget_id().clone());
    (
        App {
            files,
            selected: 0,
            lines,
            top: 0,
            words,
            shown: 0,
            stream: String::new(),
            started: false,
            streaming: false,
            bench: std::env::var("GVADE_FRAMES").ok(),
            last_frame: None,
            intervals: Vec::new(),
            term,
        },
        focus,
    )
}

fn stream_id() -> Id {
    Id::new("stream")
}

impl App {
    fn max_top(&self) -> usize {
        self.lines.len().saturating_sub(VISIBLE_LINES - 4)
    }

    fn update(&mut self, m: Msg) -> Task<Msg> {
        match m {
            Msg::Frame(now) => {
                if !self.started {
                    self.started = true;
                    self.streaming = !self.words.is_empty();
                    say(&format!("GVADE_FIRST_FRAME {}", mono_ns()));
                }
                if self.bench.is_some() && self.streaming {
                    if let Some(prev) = self.last_frame {
                        self.intervals.push(now.duration_since(prev).as_secs_f64() * 1000.0);
                    }
                    self.last_frame = Some(now);
                    self.top = (self.top + 1).min(self.max_top());
                }
            }
            Msg::Word => {
                if self.shown < self.words.len() {
                    if self.shown > 0 {
                        self.stream.push(' ');
                    }
                    self.stream.push_str(&self.words[self.shown]);
                    self.shown += 1;
                }
                if self.shown >= self.words.len() {
                    self.streaming = false;
                    if let Some(path) = &self.bench {
                        let mut s = String::new();
                        for i in &self.intervals {
                            s.push_str(&format!("{i:.3}\n"));
                        }
                        let _ = std::fs::write(path, s);
                        say(&format!("GVADE_STREAM_DONE {}", self.intervals.len()));
                    }
                }
                return iced::widget::operation::snap_to(stream_id(), scrollable::RelativeOffset::END);
            }
            Msg::Select(i) => self.selected = i,
            Msg::Wheel(d) => {
                let lines = match d {
                    mouse::ScrollDelta::Lines { y, .. } => -y * 3.0,
                    mouse::ScrollDelta::Pixels { y, .. } => -y / LINE_H,
                };
                let t = self.top as f32 + lines;
                self.top = (t.max(0.0) as usize).min(self.max_top());
            }
            Msg::Term(iced_term::Event::BackendCall(_, cmd)) => {
                let _ = self.term.handle(iced_term::Command::ProxyToBackend(cmd));
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![self.term.subscription().map(Msg::Term)];
        // frames only until the stream has ended (idle afterwards)
        if !self.started || self.streaming {
            subs.push(iced::window::frames().map(Msg::Frame));
        }
        if self.streaming {
            subs.push(iced::time::every(Duration::from_millis(20)).map(|_| Msg::Word));
        }
        Subscription::batch(subs)
    }

    fn title_row<'a>(&self, t: &'a str) -> Element<'a, Msg> {
        container(text(t).font(FONT).size(SIZE).color(TINTA2))
            .width(Length::Fill)
            .height(TITLE_H)
            .padding([3, 8])
            .style(|_| container::background(SUPERFICIE2))
            .into()
    }

    fn view(&self) -> Element<'_, Msg> {
        let strip = row![
            container(text("petrol #0097ac").font(FONT).size(SIZE).color(TINTA))
                .width(Length::FillPortion(1)).height(Length::Fill).padding([3, 8])
                .style(|_| container::background(PETROL)),
            container(text("celeste #1aa6df").font(FONT).size(SIZE).color(FONDO))
                .width(Length::FillPortion(1)).height(Length::Fill).padding([3, 8])
                .style(|_| container::background(CELESTE)),
        ]
        .height(TITLE_H);

        let mut flist = Column::new();
        for (i, (name, dir)) in self.files.iter().enumerate() {
            let label = if *dir { format!("{name}/") } else { name.clone() };
            let bar = container("").width(4).height(ROW_H).style(move |_| {
                container::background(if i == self.selected { PETROL } else { SUPERFICIE })
            });
            let r = row![
                bar,
                container(text(label).font(FONT).size(SIZE).color(TINTA).wrapping(text::Wrapping::None))
                    .padding([2, 6]).height(ROW_H).width(Length::Fill).clip(true)
            ];
            flist = flist.push(mouse_area(r).on_press(Msg::Select(i)));
        }
        let files = container(column![
            self.title_row("Files"),
            scrollable(flist).height(Length::Fill).width(Length::Fill)
        ])
        .width(240).height(Length::Fill)
        .style(|_| container::background(SUPERFICIE));

        let end = (self.top + VISIBLE_LINES).min(self.lines.len());
        let mut tl = Column::new();
        for n in self.top..end {
            tl = tl.push(
                row![
                    text(format!("{:>5}", n + 1)).font(FONT).size(SIZE).color(TINTA2)
                        .width(56).height(LINE_H).wrapping(text::Wrapping::None),
                    text(self.lines[n].as_str()).font(FONT).size(SIZE).color(TINTA)
                        .height(LINE_H).wrapping(text::Wrapping::None),
                ],
            );
        }
        let tview = container(column![
            self.title_row("Text view"),
            mouse_area(container(tl).width(Length::Fill).height(Length::Fill).clip(true))
                .on_scroll(Msg::Wheel)
        ])
        .width(Length::Fill).height(Length::Fill)
        .style(|_| container::background(FONDO));

        let stream = container(column![
            self.title_row("Stream"),
            scrollable(container(text(self.stream.as_str()).font(FONT).size(SIZE).color(TINTA)).padding(8).width(Length::Fill))
                .id(stream_id()).height(Length::Fill).width(Length::Fill)
        ])
        .width(320).height(Length::Fill)
        .style(|_| container::background(SUPERFICIE));

        let vsep = || container("").width(1).height(Length::Fill).style(|_| container::background(FILETE));
        let hsep = || container("").width(Length::Fill).height(1).style(|_| container::background(FILETE));

        let term = column![
            self.title_row("Terminal"),
            iced_term::TerminalView::show(&self.term).map(Msg::Term)
        ]
        .height(240);

        column![strip, row![files, vsep(), tview, vsep(), stream].height(Length::Fill), hsep(), term]
            .into()
    }
}

fn theme(_: &App) -> Theme {
    Theme::custom(
        "gvade",
        iced::theme::Palette {
            background: FONDO,
            text: TINTA,
            primary: PETROL,
            success: PETROL,
            warning: CELESTE,
            danger: FILETE,
        },
    )
}

fn main() -> iced::Result {
    unsafe { libc::signal(libc::SIGTERM, on_term as extern "C" fn(libc::c_int) as usize) };
    let _ = Border::default();
    iced::application(boot, App::update, App::view)
        .title("GVADE spike \u{2014} iced")
        .window_size(Size::new(1280.0, 800.0))
        .subscription(App::subscription)
        .theme(theme)
        .default_font(FONT)
        .run()
}
