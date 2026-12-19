import importlib.util
import os
import pathlib
import unittest

spec = importlib.util.spec_from_file_location("wcc", pathlib.Path(__file__).with_name("worker-call-cap.py"))
wcc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(wcc)


def bash(cmd):
    return {"tool_name": "Bash", "tool_input": {"command": cmd}}


class DecideTest(unittest.TestCase):
    def test_silent_below_the_cap(self):
        self.assertIsNone(wcc.decide(bash("ls"), 29, 30))

    def test_warns_at_the_cap_and_every_five(self):
        for n in (30, 35, 40):
            out = wcc.decide(bash("ls"), n, 30)["hookSpecificOutput"]
            self.assertIn(f"call {n}", out["additionalContext"])
        self.assertIsNone(wcc.decide(bash("ls"), 31, 30))

    def test_denies_at_twice_the_cap_with_the_reason(self):
        out = wcc.decide(bash("cargo test"), 60, 30)["hookSpecificOutput"]
        self.assertEqual(out["permissionDecision"], "deny")
        self.assertIn("twice the cap of 30", out["permissionDecisionReason"])

    def test_saving_commands_still_pass_at_twice_the_cap(self):
        for cmd in ("git commit -m 'WIP: x'", "git -C /r push origin b", "bash .claude/gw/scripts/push.sh b"):
            self.assertIsNone(wcc.decide(bash(cmd), 61, 30), cmd)

    def test_other_tools_are_denied_at_twice_the_cap(self):
        self.assertEqual(wcc.decide({"tool_name": "Edit", "tool_input": {}}, 60, 30)["hookSpecificOutput"]["permissionDecision"], "deny")


class CountTest(unittest.TestCase):
    def test_counts_per_agent_and_adds_up(self):
        a = f"test-{os.getpid()}-a"
        self.assertEqual([wcc.count(a), wcc.count(a)], [1, 2])
        self.assertEqual(wcc.count(f"test-{os.getpid()}-b"), 1)


if __name__ == "__main__":
    unittest.main()
