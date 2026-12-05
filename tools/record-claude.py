#!/usr/bin/env python3
"""Record the stream-json and control protocol of the installed `claude` for the adapter's tests (T6).

Each case runs `claude` in a throwaway git repo, answers every permission request with a fixed answer and saves
both directions as JSON lines `{"dir": "in"|"out", "line": {...}}` ("in" is written to claude's stdin). Private
data (paths, ids, user and host names, account data, the person's setup) is replaced before anything is written
to the output folder. It spends a little of the account claude is logged in to; it reads no credential itself.
"""

import argparse
import getpass
import json
import os
import queue
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUT = ROOT / "crates" / "gvade-core" / "tests" / "fixtures" / "claude"

# The flags the adapter uses (docs/tasks/T6.md, done-when 7).
ADAPTER_FLAGS = [
    "--output-format", "stream-json", "--verbose", "--input-format", "stream-json",
    "--include-partial-messages", "--permission-prompt-tool", "stdio",
]
# Only for the recording: the person's settings, MCP servers, hooks, plugins and skills stay out.
ISOLATION_FLAGS = [
    "--setting-sources", "project", "--strict-mcp-config", "--safe-mode", "--disable-slash-commands",
    "--no-session-persistence", "--permission-mode", "manual",
]

NOTES = "alpha\nbeta\ngamma\n"
NOTEBOOK = json.dumps({
    "cells": [{"cell_type": "code", "execution_count": None, "id": "first", "metadata": {}, "outputs": [],
               "source": ["print(1)"]}],
    "metadata": {}, "nbformat": 4, "nbformat_minor": 5,
}, indent=1) + "\n"

CASES = {
    "text": {"prompt": "Reply with exactly this and nothing else: Hello from the recording."},
    "read": {
        "prompt": "Use the Read tool on notes.txt, then reply with its first line only.",
        "tools": ["Read"],
    },
    "edit_allowed": {
        "prompt": "Read notes.txt, then use the Edit tool to replace beta with BETA in it. Then reply: done.",
        "tools": ["Edit"],
        "answers": {"Edit": "allow"},
    },
    "write_denied": {
        "prompt": "Use the Write tool to create new.txt with the content hi. If it is denied, do not retry: "
                  "reply: denied.",
        "tools": ["Write"],
        "answers": {"Write": "deny"},
    },
    "bash": {
        "prompt": "Use the Bash tool to run exactly: touch made.txt && echo recorded . Then reply: done.",
        "tools": ["Bash"],
        "answers": {"Bash": "allow"},
    },
    "todo": {
        "prompt": "Use the TodoWrite tool once to record two todos: 'first step' (in_progress) and "
                  "'second step' (pending). Do nothing else, then reply: done.",
        "tools": ["TodoWrite"],
        # A haiku session offers TodoWrite only with both: asked for by name, and the Task tools turned off.
        "flags": ["--tools", "Read,TodoWrite"],
        "env": {"CLAUDE_CODE_ENABLE_TASKS": "false"},
    },
    "interrupt": {
        "prompt": "Write the numbers from 1 to 300, one per line, and nothing else.",
        "interrupt_after_text_deltas": 2,
    },
    "write_over": {
        "prompt": "Read notes.txt, then use the Write tool to replace its whole content with the one line delta. "
                  "Then reply: done.",
        "tools": ["Write"],
        "answers": {"Write": "allow"},
    },
    "interrupt_permission": {
        "prompt": "Use the Write tool to create new.txt with the content hi. Then reply: done.",
        "tools": ["Write"],
        "answers": {"Write": "deny"},
        "interrupt_on_permission": True,
    },
    # What the adapter does when its policy answers cancelled: no interrupt request.
    "policy_cancelled": {
        "prompt": "Use the Write tool to create new.txt with the content hi. Then reply: done.",
        "tools": ["Write"],
        "answers": {"Write": "deny"},
        "cancel_on_permission": True,
        "result": "error_during_execution",
    },
    "max_turns": {
        "prompt": "Use the Read tool on notes.txt, then reply with its first line only.",
        "tools": ["Read"],
        "flags": ["--max-turns", "1"],
        "result": "error_max_turns",
    },
    # Tools a haiku session does not offer unless asked for by name, tried one by one.
    "notebook_edit": {
        "prompt": "Read book.ipynb, then use the NotebookEdit tool to replace the source of its cell with "
                  "print(2). Then reply: done.",
        "files": {"book.ipynb": NOTEBOOK},
        "tools": ["NotebookEdit"],
        "answers": {"NotebookEdit": "allow"},
        "flags": ["--tools", "Read,NotebookEdit"],
    },
    "grep": {
        "prompt": "Use the Grep tool to search for the pattern beta in this folder, then reply: done.",
        "tools": ["Grep"],
        "flags": ["--tools", "Grep"],
    },
    "glob": {
        "prompt": "Use the Glob tool with the pattern *.txt, then reply: done.",
        "tools": ["Glob"],
        "flags": ["--tools", "Glob"],
    },
    "web_fetch": {
        "prompt": "Use the WebFetch tool on https://example.com with the prompt: give the title. If it is denied, "
                  "do not retry: reply: denied.",
        "tools": ["WebFetch"],
        "answers": {"WebFetch": "deny"},
        "flags": ["--tools", "WebFetch"],
    },
    "web_search": {
        "prompt": "Use the WebSearch tool with the query: rust language. If it is denied, do not retry: reply: "
                  "denied.",
        "tools": ["WebSearch"],
        "answers": {"WebSearch": "deny"},
        "flags": ["--tools", "WebSearch"],
    },
    # A tool outside the table, whose subagent's messages carry `parent_tool_use_id`.
    "subagent": {
        "prompt": "Use the Agent tool once, with subagent_type general-purpose and run_in_background false, and "
                  "the prompt: use the Read tool on notes.txt and reply with its first line. Then reply: done.",
        "tools": ["Agent"],
        "flags": ["--tools", "Read,Agent"],
        "subagent": True,
    },
}

DENY_MESSAGE = "Denied by the recording script."
# What the adapter answers a request that waits when the turn is cancelled.
CANCELLED = {"behavior": "deny", "message": "The turn was cancelled.", "interrupt": True}
SIGNATURE = "signature-placeholder"
TIMESTAMP = "2026-12-05T00:00:00.000Z"
EPOCH_MILLIS = 1796428800000
# The random ids of a subagent's run, which `claude` also quotes in text and file names.
RUN_ID_KEYS = {"agent_id": "agent", "agentId": "agent", "task_id": "agent", "run_id": "run"}
RUN_ID_RE = re.compile(r"(?:agent|run)_\d{8}")
# What is taken for such an id: shorter values (a task numbered "1") would match all over a recording.
RUN_ID_SHAPE_RE = re.compile(r"[A-Za-z0-9_-]{8,}")
# The tools that write or read the file their input names: allowed only inside the throwaway repo.
FILE_TOOLS = ("Read", "Edit", "MultiEdit", "Write", "NotebookEdit")
PLACEHOLDER_UUID = "00000000-0000-4000-8000-"
INIT_KEEP = ("type", "subtype", "cwd", "session_id", "uuid", "tools", "model", "permissionMode",
             "claude_code_version", "capabilities", "apiKeySource")
INIT_EMPTY = ("mcp_servers", "slash_commands", "skills", "plugins", "agents")
DELTA_FIELDS = {"text_delta": "text", "thinking_delta": "thinking", "input_json_delta": "partial_json"}
# Facts about the account, dropped wherever they appear.
ACCOUNT_KEYS = ("credential_expires_at",)

UUID_RE = re.compile(r"[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}")
# Ids of the API; the placeholders (eight digits) do not match.
API_ID_RE = re.compile(r"\b(msg|toolu|srvtoolu|req)_(?!\d{8}(?![A-Za-z0-9]))(?:[a-z]+_)?(?=[a-z]*[A-Z0-9])[A-Za-z0-9]{8,}")
EMAIL_RE = re.compile(r"\w[\w.+-]*@[\w-]+(?:\.[\w-]+)*\.[A-Za-z]{2,}")
# Opaque blobs: URL-safe runs, and standard base64, whose "/" must not make every long path one.
OPAQUE_RE = re.compile(r"[A-Za-z0-9+_-]{80,}={0,2}")
BASE64_RE = re.compile(r"[A-Za-z0-9+/]{40,}={0,2}")
# The only absolute paths a recording may hold.
PLACEHOLDER_ROOTS = ("/work/repo", "/home/user", "/tmp/agent")
PATH_KEYS = ("cwd", "file_path", "filePath", "path", "blocked_path", "notebook_path", "directories")
POSIX_PATH_RE = re.compile(r"(?<![A-Za-z0-9_.~/\\-])/(?:[A-Za-z0-9_.-]+/)+[A-Za-z0-9_.-]*")
DRIVE_PATH_RE = re.compile(r"(?<![A-Za-z0-9])[A-Za-z]:(?:\\+|/)[A-Za-z0-9_.$]")


def is_blob(run):
    """Whether a base64 run is data: some part between slashes is long and mixes cases and digits."""
    return any(len(part) >= 20 and all(re.search(kind, part) for kind in ("[A-Z]", "[a-z]", "[0-9]"))
               for part in run.rstrip("=").split("/"))


def outside_placeholders(path):
    return not any(path == root or path.startswith(root + "/") for root in PLACEHOLDER_ROOTS)


def is_run_id(text):
    return bool(RUN_ID_SHAPE_RE.fullmatch(text)) and not RUN_ID_RE.fullmatch(text)


def delta_blocks(records):
    """The streamed deltas of each content block, as (field, deltas)."""
    blocks, current = [], {}
    for record in records:
        event = record["line"].get("event")
        if not isinstance(event, dict):
            continue
        if event.get("type") in ("content_block_start", "content_block_stop"):
            current.pop(event.get("index"), None)
        delta = event.get("delta") or {}
        field = DELTA_FIELDS.get(delta.get("type"))
        if field:
            block = current.get(event.get("index"))
            if block is None or block[0] != field:
                block = current[event.get("index")] = (field, [])
                blocks.append(block)
            block[1].append(delta)
    return blocks


def strings(value, key=None):
    """Every string of a JSON value, keys included, with the key it sits under."""
    if isinstance(value, dict):
        for name, inner in value.items():
            yield None, name
            yield from strings(inner, name)
    elif isinstance(value, list):
        for inner in value:
            yield from strings(inner, key)
    elif isinstance(value, str):
        yield key, value


class Sanitizer:
    """Replaces private data; one instance per case, so ids still match across its lines."""

    def __init__(self, repo):
        self.ids = {}
        self.counts = {}
        self.run_ids = {}
        forms = {}
        for paths, placeholder, encoded in (((repo, os.path.realpath(repo)), "/work/repo", "-work-repo"),
                                            ((Path.home(), os.path.realpath(Path.home())), "/home/user",
                                             "-home-user")):
            for path in {str(p) for p in paths}:
                if len(path) <= 3:
                    continue
                windows = "\\" in path
                # As it is, with forward slashes, and escaped as in the JSON source of `partial_json`.
                forms[path] = (placeholder, "\\" if windows else None)
                forms[path.replace("\\", "/")] = (placeholder, None)
                for escaped in (json.dumps(path)[1:-1], json.dumps(path, ensure_ascii=False)[1:-1]):
                    if escaped != path:
                        forms[escaped] = (placeholder, "\\\\" if windows else None)
                forms[re.sub(r"[^A-Za-z0-9]", "-", path)] = (encoded, None)
        # Longest first, so a repo under the home folder is replaced as the repo.
        self.paths = sorted(((old, *new) for old, new in forms.items()), key=lambda p: len(p[0]), reverse=True)
        self.words = []
        for name, placeholder in ((getpass.getuser(), "user"), (socket.gethostname(), "host")):
            if len(name) > 2 and name not in ("user", "root", "localhost"):
                pattern = r"(?<![A-Za-z0-9])" + re.escape(name) + r"(?![A-Za-z0-9])"
                self.words.append((re.compile(pattern), placeholder))

    def _numbered(self, original, kind):
        if original not in self.ids:
            self.counts[kind] = self.counts.get(kind, 0) + 1
            n = self.counts[kind]
            self.ids[original] = f"{PLACEHOLDER_UUID}{n:012d}" if kind == "uuid" else f"{kind}_{n:08d}"
        return self.ids[original]

    def text(self, value):
        for original, placeholder in self.run_ids.items():
            value = re.sub(r"(?<![A-Za-z0-9])" + re.escape(original) + r"(?![A-Za-z0-9])", placeholder, value)
        for old, new, separator in self.paths:
            if separator is None:
                value = value.replace(old, new)
            else:
                # What follows a Windows path takes forward slashes too.
                tail = "((?:" + re.escape(separator) + r"""[^\\/\s"'<>|:*?]+)*)"""
                value = re.sub(re.escape(old) + tail,
                               lambda m: new + m.group(1).replace(separator, "/"), value)
        value = re.sub(r"/(?:private/)?tmp/claude-\d+", "/tmp/agent", value)
        for pattern, new in self.words:
            value = pattern.sub(new, value)
        value = EMAIL_RE.sub("someone-at-example", value)
        value = UUID_RE.sub(lambda m: self._numbered(m.group(0), "uuid"), value)
        value = API_ID_RE.sub(lambda m: self._numbered(m.group(0), m.group(1)), value)
        value = BASE64_RE.sub(lambda m: "opaque-placeholder" if is_blob(m.group(0)) else m.group(0), value)
        return OPAQUE_RE.sub("opaque-placeholder", value)

    def value(self, value, key=None):
        if isinstance(value, dict):
            if value.get("type") == "redacted_thinking" and "data" in value:
                value = dict(value, data="opaque-placeholder")
            return {self.text(k): self.value(v, k) for k, v in value.items() if k not in ACCOUNT_KEYS}
        if isinstance(value, list):
            return [self.value(v) for v in value]
        if key in ("start_time", "end_time") and isinstance(value, int):
            return EPOCH_MILLIS
        if isinstance(value, str):
            if key == "signature" and value:
                return SIGNATURE
            if key in ("timestamp", "written_at"):
                return TIMESTAMP
            return self.text(value)
        return value

    def reduce(self, line):
        """Drops what describes the person's account or setup."""
        if line.get("type") == "system" and line.get("subtype") == "init":
            dropped = sorted(set(line) - set(INIT_KEEP) - set(INIT_EMPTY))
            if dropped:
                print("  init keys left out:", ", ".join(dropped), file=sys.stderr)
            kept = {k: line[k] for k in INIT_KEEP if k in line}
            kept["tools"] = [t for t in line.get("tools", []) if not t.startswith("mcp__")]
            kept.update({k: [] for k in INIT_EMPTY if k in line})
            return kept
        if line.get("type") == "rate_limit_event":
            info = line.get("rate_limit_info") or {}
            return dict(line, rate_limit_info={"status": "allowed" if "status" in info else None})
        return line

    def records(self, records):
        # A copy: the raw lines are left as they were.
        records = json.loads(json.dumps(records))
        records = [{"dir": r["dir"], "line": self.reduce(r["line"])} for r in records]
        # Collected first: an id may be quoted before the line that names it.
        for key, text in strings([r["line"] for r in records]):
            if key in RUN_ID_KEYS and is_run_id(text):
                self.run_ids[text] = self._numbered(text, RUN_ID_KEYS[key])
        # A path can be split between streamed deltas: join each block, replace, split again.
        for field, deltas in delta_blocks(records):
            original = "".join(d[field] for d in deltas)
            clean = self.text(original)
            if clean != original:
                size, extra = divmod(len(clean), len(deltas))
                start = 0
                for n, delta in enumerate(deltas):
                    end = start + size + (1 if n < extra else 0)
                    delta[field] = clean[start:end]
                    start = end
        return [{"dir": r["dir"], "line": self.value(r["line"])} for r in records]

    def leaks(self, records):
        """What is still private in sanitized records, judged on the decoded strings."""
        records = json.loads(json.dumps(records))
        # A placeholder or a secret can be split between deltas: look at each block whole.
        for field, deltas in delta_blocks(records):
            whole = "".join(d[field] for d in deltas)
            for delta in deltas:
                delta[field] = ""
            deltas[0][field] = whole
        found = set()
        for key, text in strings([r["line"] for r in records]):
            if any(old in text for old, new, _ in self.paths if old != new):
                found.add("a private path")
            if key in RUN_ID_KEYS and is_run_id(text):
                found.add("a subagent run id")
            if any(pattern.search(text) for pattern, _ in self.words):
                found.add("the user or host name")
            if EMAIL_RE.search(text):
                found.add("an e-mail address")
            if any(not u.startswith(PLACEHOLDER_UUID) for u in UUID_RE.findall(text)):
                found.add("a real UUID")
            if API_ID_RE.search(text):
                found.add("an API id")
            if OPAQUE_RE.search(text) or any(is_blob(run) for run in BASE64_RE.findall(text)):
                found.add("an opaque blob")
            # An escaped line break of JSON source would hide the path after it.
            posix = POSIX_PATH_RE.findall(re.sub(r"\\[nrt]", " ", text))
            if key in PATH_KEYS and text.startswith("/"):
                posix.append(text)
            if DRIVE_PATH_RE.search(text) or any(outside_placeholders(p) for p in posix):
                found.add("an absolute path outside the placeholders")
        return sorted(found)


def child_environment(extra, no_git_config):
    """The inherited environment without the variables of an enclosing Claude Code session or git hook."""
    env = {k: v for k, v in os.environ.items()
           if not (k == "CLAUDECODE" or k.startswith(("CLAUDE_CODE_", "GIT_"))
                   or k in ("CLAUDE_EFFORT", "CLAUDE_PID", "AI_AGENT"))}
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    env["GIT_CONFIG_GLOBAL"] = str(no_git_config)
    env.update(extra)
    return env


def make_repo(repo, env, files):
    repo.mkdir(parents=True)
    for name, text in {"notes.txt": NOTES, **files}.items():
        (repo / name).write_bytes(text.encode())
    identity = ["-c", "user.name=Recorder", "-c", "user.email=recorder.invalid", "-c", "commit.gpgsign=false"]
    for args in (["init", "-q"], ["add", "."], ["commit", "-q", "-m", "start"]):
        subprocess.run(["git", *identity, *args], cwd=repo, env=env, check=True, timeout=60)


def end_process(child, grace):
    """Waits for the child; past the grace time, ends it with everything it started."""
    try:
        return child.wait(timeout=grace)
    except subprocess.TimeoutExpired:
        if os.name == "nt":
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(child.pid)], capture_output=True, timeout=30)
        else:
            os.killpg(child.pid, signal.SIGKILL)
        return child.wait(timeout=30)


def outside_repo(request, repo):
    """The path of a request that reaches outside `repo`; None when it stays inside or names no file."""
    given = request.get("input") or {}
    paths = [given[key] for key in ("file_path", "notebook_path") if key in given]
    if not paths:
        return "(no path)" if request.get("tool_name") in FILE_TOOLS else None
    root = Path(os.path.realpath(repo))
    for path in paths:
        if not isinstance(path, str) or not Path(os.path.realpath(os.path.join(root, path))).is_relative_to(root):
            return str(path)
    return None


def answer_to(case, line, repo, refused):
    """The answer to a control request of `claude`; a path an allowed tool may not reach is added to `refused`."""
    request = line["request"]
    response = {"subtype": "success", "request_id": line["request_id"]}
    if request.get("subtype") != "can_use_tool":
        response = {"subtype": "error", "request_id": line["request_id"], "error": "not supported"}
    else:
        allow = case.get("answers", {}).get(request.get("tool_name")) == "allow"
        if allow:
            path = outside_repo(request, repo)
            if path is not None:
                refused.append(path)
                allow = False
        response["response"] = ({"behavior": "allow", "updatedInput": request.get("input", {})} if allow
                                else {"behavior": "deny", "message": DENY_MESSAGE})
    return {"type": "control_response", "response": response}


def interrupt_line():
    return {"type": "control_request", "request_id": "req_2_interrupt", "request": {"subtype": "interrupt"}}


def cancelled_answer(line):
    """The adapter's answer to a request answered `cancelled`."""
    return {"type": "control_response", "response": {
        "subtype": "success", "request_id": line["request_id"], "response": CANCELLED}}


def cancel_lines(line):
    """As the adapter's cancel: the interrupt first, then the waiting request answered `cancelled`."""
    return [interrupt_line(), cancelled_answer(line)]


def run_case(case, command, repo, env, options, records, refused, stderr_path):
    """Runs one case, appending to `records` as lines are exchanged. Returns claude's exit status."""
    group = ({"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if os.name == "nt"
             else {"start_new_session": True})
    with open(stderr_path, "wb") as stderr:
        child = subprocess.Popen(command, cwd=repo, env=env, stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE, stderr=stderr, **group)
    incoming = queue.Queue()

    def read():
        for raw in child.stdout:
            incoming.put(raw.decode("utf-8", "replace"))
        incoming.put(None)

    threading.Thread(target=read, daemon=True).start()
    deadline = time.monotonic() + options.timeout

    def receive():
        try:
            raw = incoming.get(timeout=max(0.0, deadline - time.monotonic()))
        except queue.Empty:
            raise RuntimeError(f"claude did not finish within {options.timeout} s") from None
        if raw is None:
            return None
        line = json.loads(raw)
        records.append({"dir": "out", "line": line})
        return line

    def send(line):
        records.append({"dir": "in", "line": line})
        child.stdin.write((json.dumps(line) + "\n").encode())
        child.stdin.flush()

    def prompt():
        send({"type": "user", "message": {"role": "user", "content": case["prompt"]},
              "parent_tool_use_id": None})

    try:
        # No `initialize` control request first: permission requests arrive without it.
        prompt()
        text_deltas, interrupted = 0, False
        while True:
            line = receive()
            if line is None:
                raise RuntimeError("claude closed its output before a result")
            kind = line.get("type")
            if kind == "control_request":
                if (case.get("interrupt_on_permission") and not interrupted
                        and line["request"].get("subtype") == "can_use_tool"):
                    for reply in cancel_lines(line):
                        send(reply)
                    interrupted = True
                elif case.get("cancel_on_permission") and line["request"].get("subtype") == "can_use_tool":
                    send(cancelled_answer(line))
                else:
                    send(answer_to(case, line, repo, refused))
            elif kind == "stream_event" and (line["event"].get("delta") or {}).get("type") == "text_delta":
                text_deltas += 1
                if not interrupted and text_deltas == case.get("interrupt_after_text_deltas"):
                    send(interrupt_line())
                    interrupted = True
            elif kind == "result":
                break
        child.stdin.close()
        while receive() is not None:
            pass
    except BaseException:
        end_process(child, 0)
        raise
    return end_process(child, 30)


def missing(case, records, refused=()):
    """What keeps a run from being the case: what it did not record, and what it tried outside the repo."""
    out = [r["line"] for r in records if r["dir"] == "out"]
    used = {block.get("name") for line in out if line.get("type") == "assistant"
            for block in line["message"]["content"] if block.get("type") == "tool_use"}
    asked = {line["request"].get("tool_name") for line in out if line.get("type") == "control_request"}
    problems = [f"a request outside the throwaway repo, denied: {path}" for path in refused]
    problems += [f"no {tool} call" for tool in case.get("tools", []) if tool not in used]
    problems += [f"no permission request for {tool}" for tool in case.get("answers", {}) if tool not in asked]
    if "result" in case and not any(line.get("type") == "result" and line.get("subtype") == case["result"]
                                    for line in out):
        problems.append(f"no {case['result']} result")
    if case.get("subagent") and not any(line.get("parent_tool_use_id") for line in out):
        problems.append("no message of a subagent")
    if "interrupt_after_text_deltas" in case or "interrupt_on_permission" in case:
        if not any(r["dir"] == "in" and r["line"].get("type") == "control_request" for r in records):
            problems.append("the turn ended before the interrupt")
    if case.get("cancel_on_permission"):
        sent = [r["line"] for r in records if r["dir"] == "in"]
        writes = {line.get("request_id") for line in out if line.get("type") == "control_request"
                  and line["request"].get("tool_name") == "Write"}
        if not any(line.get("type") == "control_response" and line["response"].get("response") == CANCELLED
                   and line["response"].get("request_id") in writes for line in sent):
            problems.append("no Write permission answered cancelled")
        if any(line.get("type") == "control_request" for line in sent):
            problems.append("a control request was sent")
    return problems


def write_lines(path, records):
    path.parent.mkdir(parents=True, exist_ok=True)
    text = "".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n" for r in records)
    path.write_bytes(text.encode("utf-8"))


def record(name, options, claude):
    case = CASES[name]
    folder = Path(tempfile.mkdtemp(prefix=f"{name}-", dir=options.work_dir))
    try:
        repo = folder / "repo"
        env = child_environment(case.get("env", {}), folder / "no-git-config")
        make_repo(repo, env, case.get("files", {}))
        command = [claude, *ADAPTER_FLAGS, *ISOLATION_FLAGS, "--model", options.model, *case.get("flags", [])]
        records, refused = [], []
        try:
            status = run_case(case, command, repo, env, options, records, refused, folder / "stderr.txt")
        finally:
            if options.raw_dir:
                raw = Path(options.raw_dir)
                write_lines(raw / f"{name}.raw.jsonl", records)
                if (folder / "stderr.txt").exists():
                    shutil.copyfile(folder / "stderr.txt", raw / f"{name}.stderr.txt")
        sanitizer = Sanitizer(repo)
        clean = sanitizer.records(records)
    finally:
        shutil.rmtree(folder, ignore_errors=True)
    # First, so that a refused path is named even when it is also a leak.
    problems = missing(case, records, refused)
    if problems:
        raise RuntimeError("not written: " + "; ".join(problems))
    leaks = sanitizer.leaks(clean)
    if leaks:
        raise RuntimeError("not written, the sanitized recording still holds " + ", ".join(leaks))
    write_lines(Path(options.out) / f"{name}.jsonl", clean)
    result = next(r["line"] for r in records if r["line"].get("type") == "result")
    print(f"{name}: {len(clean)} lines, result {result.get('subtype')}, exit {status}, "
          f"cost {result.get('total_cost_usd', 0):.4f} USD")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("cases", nargs="*", metavar="case",
                        help=f"cases to record, default all: {', '.join(CASES)}")
    parser.add_argument("--claude", default="claude", help="the claude binary (default: from PATH)")
    parser.add_argument("--model", default="haiku", help="model alias (default: haiku)")
    parser.add_argument("--out", default=str(DEFAULT_OUT), help="folder for the sanitized recordings")
    parser.add_argument("--work-dir", help="where the throwaway repos are made (default: the temporary folder)")
    parser.add_argument("--raw-dir", help="also keep the UNSANITIZED lines here; never inside a repository")
    parser.add_argument("--timeout", type=float, default=180, help="seconds per case (default: 180)")
    options = parser.parse_args()
    unknown = [name for name in options.cases if name not in CASES]
    if unknown:
        parser.error(f"unknown case: {', '.join(unknown)}")
    claude = shutil.which(options.claude)
    if claude is None:
        parser.error(f"{options.claude} not found")
    if options.raw_dir and Path(options.raw_dir).resolve().is_relative_to(ROOT):
        parser.error("--raw-dir is inside the repository")
    if options.work_dir:
        Path(options.work_dir).mkdir(parents=True, exist_ok=True)
    failed = 0
    for name in options.cases or CASES:
        try:
            record(name, options, claude)
        except (RuntimeError, OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
            print(f"{name}: {type(error).__name__}: {error}", file=sys.stderr)
            failed += 1
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
