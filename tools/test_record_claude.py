#!/usr/bin/env python3
"""Samples the sanitizer of `record-claude.py` must replace and must leave alone.

`crates/gvade-core/tests/claude_fixtures.rs` runs this file, so the project check does too.
"""

import base64
import importlib.util
import json
import sys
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


if __name__ == "__main__":
    unittest.main()
