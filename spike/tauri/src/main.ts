import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";

const $ = (id: string) => document.getElementById(id)!;
const FONT = '"JetBrains Mono", "DejaVu Sans Mono", monospace';
const LINE_H = 18;

interface Config { frames: boolean; entries: { name: string; dir: boolean }[]; }

async function main() {
  const cfg = await invoke<Config>("get_config");

  // Files
  const files = $("files");
  cfg.entries.forEach((e, i) => {
    const r = document.createElement("div");
    r.className = "row" + (i === 0 ? " sel" : "");
    r.textContent = e.dir ? e.name + "/" : e.name;
    r.onclick = () => { files.querySelector(".sel")?.classList.remove("sel"); r.classList.add("sel"); };
    files.appendChild(r);
  });

  // Text view, virtualized: a spacer of total height, only the visible rows (+ overscan) are in the DOM.
  const lines = (await invoke<string>("read_text")).split("\n");
  if (lines.length && lines[lines.length - 1] === "") lines.pop();
  const text = $("text"), spacer = $("text-spacer"), rows = $("text-rows");
  spacer.style.height = lines.length * LINE_H + "px";
  let maxLen = 0; for (const l of lines) if (l.length > maxLen) maxLen = l.length;
  spacer.style.width = `calc(${maxLen + 8}ch)`;
  let first = -1, last = -1;
  const renderText = () => {
    const f = Math.max(0, Math.floor(text.scrollTop / LINE_H) - 5);
    const l = Math.min(lines.length, Math.ceil((text.scrollTop + text.clientHeight) / LINE_H) + 5);
    if (f === first && l === last) return;
    first = f; last = l;
    let h = "";
    for (let i = f; i < l; i++) {
      const s = lines[i].replace(/&/g, "&amp;").replace(/</g, "&lt;");
      h += `<div class="line"><span class="ln">${i + 1}</span>${s}</div>`;
    }
    rows.innerHTML = h;
    rows.style.transform = `translateY(${f * LINE_H}px)`;
  };
  text.addEventListener("scroll", renderText);
  renderText();

  // Terminal
  const term = new Terminal({
    fontFamily: FONT, fontSize: 14, cursorBlink: false,
    theme: { background: "#16242e", foreground: "#e6eef3" },
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.open($("term"));
  fit.fit();
  await listen<number[]>("pty-out", (ev) => term.write(new Uint8Array(ev.payload)));
  const enc = new TextEncoder();
  term.onData((d) => invoke("pty_write", { data: Array.from(enc.encode(d)) }));
  term.onResize(({ cols, rows }) => invoke("pty_resize", { cols, rows }));
  await invoke("pty_start", { cols: term.cols, rows: term.rows });
  window.addEventListener("resize", () => fit.fit());

  const words = (await invoke<string>("read_stream")).split(/\s+/).filter(Boolean);
  const stream = $("stream");

  // First frame: after layout, first rAF, tell Rust.
  requestAnimationFrame(() => {
    invoke("first_frame");
    startStream();
  });

  function startStream() {
    let idx = 0, running = true;
    const intervals: number[] = [];
    let prev = -1;
    const timer = setInterval(() => {
      if (idx < words.length) {
        stream.appendChild(document.createTextNode((idx ? " " : "") + words[idx++]));
        stream.scrollTop = stream.scrollHeight;
      }
      if (idx >= words.length) {
        clearInterval(timer);
        running = false;
      }
    }, 20);
    const frame = (t: number) => {
      if (prev >= 0) intervals.push(t - prev);
      prev = t;
      if (cfg.frames) text.scrollTop += LINE_H;
      if (running) requestAnimationFrame(frame);
      else invoke("stream_done", { intervals: intervals.map((v) => +v.toFixed(3)) });
    };
    requestAnimationFrame(frame);
  }
}
main();
