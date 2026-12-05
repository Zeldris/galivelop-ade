#!/usr/bin/env python3
"""Samples the sanitizer of `record-claude.py` must replace and must leave alone.

`crates/gvade-core/tests/claude_fixtures.rs` runs this file, so the project check does too.
"""

import base64
import importlib.util
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path, PurePosixPath, PureWindowsPath
from unittest import mock

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("record_claude", Path(__file__).with_name("record-claude.py"))
script = importlib.util.module_from_spec(spec)
spec.loader.exec_module(script)

WINDOWS_HOME = "C:\\Users\\Alice Doe"
WINDOWS_REPO = WINDOWS_HOME + "\\AppData\\Local\\Temp\\read-k3j\\repo"
POSIX_HOME = "/home/alice"
POSIX_REPO = "/tmp/read-k3j/repo"
BLOB = base64.b64encode(bytes(range(256))).decode()


def sanitizer(repo, home):
    flavour = PureWindowsPath if "\\" in home else PurePosixPath
    with mock.patch.object(script.getpass, "getuser", return_value="alice"), \
            mock.patch.object(script.socket, "gethostname", return_value="wonderland"), \
            mock.patch.object(script.Path, "home", return_value=flavour(home)):
        return script.Sanitizer(repo)


def out(line):
    return {"dir": "out", "line": line}


def deltas(field, kind, pieces):
    return [out({"type": "stream_event", "event": {"type": "content_block_delta", "index": 0,
                                                   "delta": {"type": kind, field: piece}}})
            for piece in pieces]


def joined(records, field):
    return "".join(r["line"]["event"]["delta"][field] for r in records)


class Replaces(unittest.TestCase):
    def test_a_path_split_between_deltas(self):
        source = json.dumps({"file_path": POSIX_REPO + "/notes.txt"})
        pieces = [source[i:i + 7] for i in range(0, len(source), 7)]
        clean = sanitizer(POSIX_REPO, POSIX_HOME).records(deltas("partial_json", "input_json_delta", pieces))
        self.assertEqual(json.loads(joined(clean, "partial_json")), {"file_path": "/work/repo/notes.txt"})

    def test_a_windows_path(self):
        clean = sanitizer(WINDOWS_REPO, WINDOWS_HOME)
        self.assertEqual(clean.text(WINDOWS_REPO + "\\src\\notes.txt"), "/work/repo/src/notes.txt")
        self.assertEqual(clean.text(WINDOWS_HOME + "\\.config"), "/home/user/.config")
        self.assertEqual(clean.text(WINDOWS_REPO.replace("\\", "/") + "/a"), "/work/repo/a")

    def test_a_windows_path_in_json_source(self):
        source = json.dumps({"file_path": WINDOWS_REPO + "\\notes.txt", "content": "a\nb"})
        pieces = [source[i:i + 9] for i in range(0, len(source), 9)]
        records = sanitizer(WINDOWS_REPO, WINDOWS_HOME).records(deltas("partial_json", "input_json_delta", pieces))
        self.assertEqual(json.loads(joined(records, "partial_json")),
                         {"file_path": "/work/repo/notes.txt", "content": "a\nb"})

    def test_api_ids(self):
        clean = sanitizer(POSIX_REPO, POSIX_HOME)
        text = clean.text("msg_01AbCdEfGhIjKlMnOpQrSt toolu_01abcdefgh2 req_011CTxyz toolu_vrtx_01AbCdEfGh")
        self.assertEqual(text, "msg_00000001 toolu_00000001 req_00000001 toolu_00000002")

    def test_account_data_and_the_encoded_project_folder(self):
        line = {"type": "result", "credential_expires_at": 1, "note": "mail jane.doe@example.org",
                "memory": "/home/alice/.claude/projects/-tmp-read-k3j-repo/memory"}
        clean = sanitizer(POSIX_REPO, POSIX_HOME).records([out(line)])[0]["line"]
        self.assertEqual(clean, {"type": "result", "note": "mail someone-at-example",
                                 "memory": "/home/user/.claude/projects/-work-repo/memory"})

    def test_the_ids_of_a_subagent_run(self):
        quoted = {"type": "x", "text": "agentId: ab12cd34ef56ab78c", "output_file": "tasks/ab12cd34ef56ab78c.output"}
        named = {"type": "system", "task_id": "ab12cd34ef56ab78c", "run_id": "0abc1de2f-a1b2c3d4",
                 "patch": {"end_time": 1790000000123}}
        clean = sanitizer(POSIX_REPO, POSIX_HOME).records([out(quoted), out(named)])
        self.assertEqual([r["line"] for r in clean], [
            {"type": "x", "text": "agentId: agent_00000001", "output_file": "tasks/agent_00000001.output"},
            {"type": "system", "task_id": "agent_00000001", "run_id": "run_00000001",
             "patch": {"end_time": 1796428800000}}])

    def test_a_short_task_id_is_not_replaced(self):
        short = {"type": "x", "task_id": "1", "text": "print(1) cost 0.001 line 10"}
        long = {"type": "x", "task_id": "ab12cd34", "text": "ab12cd34 xab12cd34 ab12cd345"}
        clean = sanitizer(POSIX_REPO, POSIX_HOME)
        records = clean.records([out(short), out(long)])
        self.assertEqual([r["line"] for r in records], [
            short, {"type": "x", "task_id": "agent_00000001", "text": "agent_00000001 xab12cd34 ab12cd345"}])
        self.assertEqual(clean.leaks(records), [])

    def test_an_unknown_init_key(self):
        line = {"type": "system", "subtype": "init", "organisation": "Acme", "mcp_servers": ["mine"]}
        with mock.patch("sys.stderr"):
            clean = sanitizer(POSIX_REPO, POSIX_HOME).records([out(line)])[0]["line"]
        self.assertEqual(clean, {"type": "system", "subtype": "init", "tools": [], "mcp_servers": []})

    def test_a_base64_blob_with_slashes(self):
        clean = sanitizer(POSIX_REPO, POSIX_HOME)
        self.assertEqual(clean.text(f"[{BLOB}]"), "[opaque-placeholder]")
        self.assertEqual(clean.text("k " + BLOB[300:344]), "k opaque-placeholder")


class Keeps(unittest.TestCase):
    def test_ordinary_text(self):
        clean = sanitizer(POSIX_REPO, POSIX_HOME)
        for sample in ("msg_00000001 toolu_00000012", "req_2_interrupt", "a msg_something else",
                       "d58466afe7d3d58466afe7d3d58466afe7d3d584", "crates/gvade-core/tests/fixtures/claude/text",
                       "/work/repo/crates/gvade/src/main/window/title/bar.rs", "line\\nbreak", "malice"):
            self.assertEqual(clean.text(sample), sample)

    def test_an_ordinary_key_outside_init(self):
        line = {"type": "system", "subtype": "status", "status": "requesting"}
        self.assertEqual(sanitizer(POSIX_REPO, POSIX_HOME).records([out(line)]), [out(line)])


class Leaks(unittest.TestCase):
    def found(self, line, repo=POSIX_REPO, home=POSIX_HOME):
        return sanitizer(repo, home).leaks([out(line)])

    def test_private_values(self):
        for value, why in (
                (WINDOWS_REPO + "\\notes.txt", "a private path"),
                (json.dumps(WINDOWS_REPO), "a private path"),
                ("in /tmp/other-x1/repo/notes.txt", "an absolute path outside the placeholders"),
                ("/var/folders/ab/T/x", "an absolute path outside the placeholders"),
                ("D:\\Temp\\x", "an absolute path outside the placeholders"),
                ("id msg_01AbCdEfGhIjKlMnOpQrSt", "an API id"),
                (BLOB, "an opaque blob"),
                ("owner alice", "the user or host name"),
                ("on wonderland", "the user or host name")):
            self.assertIn(why, self.found({"type": "x", "v": value}, WINDOWS_REPO, WINDOWS_HOME), value)

    def test_a_subagent_run_id(self):
        self.assertIn("a subagent run id", self.found({"agent_id": "ab12cd34ef56ab78c"}))
        self.assertEqual(self.found({"agent_id": "agent_00000001", "run_id": "run_00000001"}), [])

    def test_a_path_key_outside_the_placeholders(self):
        self.assertIn("an absolute path outside the placeholders", self.found({"cwd": "/srv"}))

    def test_placeholders(self):
        for value in ("/work/repo/notes.txt", "/home/user/.config", "msg_00000001", "https://example.com/a/b",
                      "../../tools/record-claude.py", "opaque-placeholder"):
            self.assertEqual(self.found({"cwd": "/work/repo", "v": value}), [], value)

    def test_a_placeholder_split_between_deltas(self):
        records = deltas("partial_json", "input_json_delta", ['{"file_path":"/wo', 'rk/', 'repo/a"}'])
        self.assertEqual(sanitizer(POSIX_REPO, POSIX_HOME).leaks(records), [])


def asks(tool, **given):
    return {"type": "control_request", "request_id": "r1",
            "request": {"subtype": "can_use_tool", "tool_name": tool, "input": given}}


class Answers(unittest.TestCase):
    def answered(self, tool, **given):
        refused = []
        line = script.answer_to({"answers": {tool: "allow"}}, asks(tool, **given), self.repo, refused)
        return line["response"]["response"]["behavior"], refused

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.repo = Path(folder.name) / "repo"
        self.repo.mkdir()

    def test_a_file_inside_the_repo_is_allowed(self):
        self.assertEqual(self.answered("Write", file_path=str(self.repo / "new.txt")), ("allow", []))
        self.assertEqual(self.answered("NotebookEdit", notebook_path="book.ipynb"), ("allow", []))
        self.assertEqual(self.answered("Bash", command="ls"), ("allow", []))

    def test_a_file_outside_the_repo_is_denied(self):
        for path in (str(self.repo.parent / "other.txt"), "../other.txt", str(self.repo) + "-2/a"):
            self.assertEqual(self.answered("Write", file_path=path), ("deny", [path]))
        self.assertEqual(self.answered("NotebookEdit", notebook_path="/elsewhere/a.ipynb"),
                         ("deny", ["/elsewhere/a.ipynb"]))
        self.assertEqual(self.answered("Edit"), ("deny", ["(no path)"]))

    @unittest.skipIf(os.name == "nt", "symbolic links need a privilege on Windows")
    def test_a_link_that_leaves_the_repo_is_denied(self):
        (self.repo / "out").symlink_to(self.repo.parent)
        self.assertEqual(self.answered("Write", file_path="out/a"), ("deny", ["out/a"]))

    def test_cancel_interrupts_then_answers_cancelled(self):
        interrupt, answer = script.cancel_lines(asks("Write"))
        self.assertEqual(interrupt["request"], {"subtype": "interrupt"})
        self.assertEqual(answer["response"], {"subtype": "success", "request_id": "r1", "response": {
            "behavior": "deny", "message": "The turn was cancelled.", "interrupt": True}})


class Missing(unittest.TestCase):
    def test_a_refused_path(self):
        self.assertEqual(script.missing({}, [], ["/elsewhere/a"]),
                         ["a request outside the throwaway repo, denied: /elsewhere/a"])
        self.assertEqual(script.missing({}, [], []), [])

    def test_the_result_subtype(self):
        case = {"result": "error_max_turns"}
        self.assertEqual(script.missing(case, [out({"type": "result", "subtype": "error_max_turns"})]), [])
        self.assertEqual(script.missing(case, [out({"type": "result", "subtype": "success"})]),
                         ["no error_max_turns result"])

    def test_the_message_of_a_subagent(self):
        case = {"subagent": True}
        self.assertEqual(script.missing(case, [out({"type": "user", "parent_tool_use_id": "toolu_1"})]), [])
        self.assertEqual(script.missing(case, [out({"type": "user", "parent_tool_use_id": None})]),
                         ["no message of a subagent"])

    def test_the_interrupt_on_a_permission(self):
        case = {"interrupt_on_permission": True}
        sent = {"dir": "in", "line": script.interrupt_line()}
        self.assertEqual(script.missing(case, [sent]), [])
        self.assertEqual(script.missing(case, []), ["the turn ended before the interrupt"])

    def test_the_cancelled_answer_without_an_interrupt(self):
        case = script.CASES["policy_cancelled"]
        called = out({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Write"}]}})
        request = asks("Write")
        sent = {"dir": "in", "line": script.cancelled_answer(request)}
        ended = out({"type": "result", "subtype": "error_during_execution"})
        asked = [called, out(request), ended]
        self.assertEqual(script.missing(case, [*asked, sent]), [])
        went_on = [called, out(request), sent, out({"type": "result", "subtype": "success"})]
        self.assertEqual(script.missing(case, went_on), ["no error_during_execution result"])
        self.assertEqual(script.missing(case, asked), ["no Write permission answered cancelled"])
        denied = {"dir": "in", "line": script.answer_to(case, request, ".", [])}
        self.assertEqual(script.missing(case, [*asked, denied]), ["no Write permission answered cancelled"])
        interrupt = {"dir": "in", "line": script.interrupt_line()}
        self.assertEqual(script.missing(case, [*asked, sent, interrupt]), ["a control request was sent"])


if __name__ == "__main__":
    unittest.main()
