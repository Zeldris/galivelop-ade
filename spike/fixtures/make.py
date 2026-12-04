#!/usr/bin/env python3
"""Write the deterministic T1 fixtures next to this script: text.txt (5,000 lines) and stream.txt (500 words)."""
import random
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORDS = ("agent session worktree branch commit diff review guard approval token model local stream "
         "terminal pane file workflow check push merge handoff record task plan spike frame memory").split()


def main() -> None:
    rnd = random.Random(1)
    lines = []
    for i in range(5000):
        depth = rnd.randint(0, 3)
        name = "_".join(rnd.choice(WORDS) for _ in range(rnd.randint(1, 3)))
        kind = rnd.randint(0, 3)
        if kind == 0:
            body = f"fn {name}(input: &str) -> Result<usize, Error> {{"
        elif kind == 1:
            body = f"let {name} = {rnd.randint(0, 99999)}; // {' '.join(rnd.choice(WORDS) for _ in range(rnd.randint(2, 8)))}"
        elif kind == 2:
            body = f"if {name}.is_empty() {{ return Err(Error::new(\"{rnd.choice(WORDS)}\")); }}"
        else:
            body = "}"
        lines.append("    " * depth + body)
    (HERE / "text.txt").write_text("\n".join(lines) + "\n")
    words = [rnd.choice(WORDS) for _ in range(500)]
    for i in range(11, 500, 12):
        words[i] += "."
    (HERE / "stream.txt").write_text(" ".join(words) + "\n")


if __name__ == "__main__":
    main()
