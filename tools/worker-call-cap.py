#!/usr/bin/env python3
"""PreToolUse hook: count the tool calls of each subagent and say when it passes the cap of its brief.

`subagent-cap.py` counts how many subagents a session launches; nothing counted what each one does, so the ~30-call
cap of a dealt chunk was a line of prose and workers ran 45-61 calls (study of 2026-12-17, P1).

Inside a subagent Claude Code adds `agent_id` to the event; the main session has none and is never counted.
From CAP calls on (default 30, env GVADE_WORKER_CAP) it warns with `additionalContext`, again every 5 calls; from
2*CAP it denies every call except the ones that save the work (git status/add/commit/push, push.sh), so the worker
can still commit with `WIP:`, push and report. A counter it cannot write never blocks anything.
"""
import json
import os
import re
import sys
import tempfile

SAVE = re.compile(r"^\s*(git\s+(-C\s+\S+\s+)?(status|add|commit|push|diff|log)\b|bash\s+\S*push\.sh\b)")


def cap():
    try:
        return max(1, int(os.environ.get("GVADE_WORKER_CAP", "30")))
    except ValueError:
        return 30


def count(agent_id):
    """Adds one call for this agent and returns the total; None if the counter cannot be written."""
    safe = re.sub(r"[^A-Za-z0-9_-]", "_", agent_id)[:80]
    folder = os.path.join(tempfile.gettempdir(), f"gvade-worker-calls-{os.getuid()}")
    try:
        os.makedirs(folder, mode=0o700, exist_ok=True)
        fd = os.open(os.path.join(folder, safe), os.O_WRONLY | os.O_APPEND | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        try:
            os.write(fd, b".")
            return os.fstat(fd).st_size
        finally:
            os.close(fd)
    except OSError:
        return None


def decide(event, n, limit):
    """The hook's answer for call number n, or None for no opinion."""
    if n >= 2 * limit:
        command = (event.get("tool_input") or {}).get("command") if event.get("tool_name") == "Bash" else None
        if not (isinstance(command, str) and SAVE.match(command)):
            return {"hookSpecificOutput": {
                "hookEventName": "PreToolUse", "permissionDecision": "deny",
                "permissionDecisionReason": f"worker call {n}: twice the cap of {limit}. Only git status/add/commit/push "
                                            "and push.sh are allowed now: commit with `WIP:`, push and report what is MISSING."}}
    if n >= limit and (n - limit) % 5 == 0:
        return {"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "additionalContext": f"This is call {n} of this subagent; the cap of its brief is {limit}. Stop at a stable point: "
                                 "commit (`WIP:` if red), push and report what is MISSING. From "
                                 f"{2 * limit} calls only the commands that save the work are allowed."}}
    return None


def main():
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return 0
    agent_id = event.get("agent_id") if isinstance(event, dict) else None
    if not isinstance(agent_id, str) or not agent_id:
        return 0
    n = count(agent_id)
    answer = decide(event, n, cap()) if n else None
    if answer:
        print(json.dumps(answer))
    return 0


if __name__ == "__main__":
    sys.exit(main())
