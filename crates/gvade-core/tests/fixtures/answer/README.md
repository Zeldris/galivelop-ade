# Golden fixtures of the answer write (T37, done-when 3)

Each `<case>.after.md` is what `.claude/gw/scripts/questions.py answer` (Galivelop-workflow v0.10.1, Python 3.14.6,
Linux) left from a copy of `<case>.before.md`. Never edit an "after" by hand: make it again.

## How they were made

For each case: a temporary folder with `git init`, a `.claude/gw.json` holding the minimum the script accepts

```json
{"version": "0.10.1", "schemaVersion": 2, "languages": {"code": "en", "docs": {"primary": "en"}},
 "protectedBranch": "main", "pushToProtected": "pr", "check": ["true"], "content": ["^docs/"]}
```

and the "before" copied to `docs/questions.md`; then
`python3 .claude/gw/scripts/questions.py --root <folder> answer "<number>. <answer>"` (one argument; the answer is
written below as a Python string literal), and the resulting file copied to the "after".

The date line: the script writes today's date. The one line `- Answered: <today>` it wrote (checked to be exactly one)
was then replaced by `- Answered: 2026-01-02`, the date the tests pass in.

| Case | Number | Answer | What it holds |
|---|---|---|---|
| `middle` | 2 | `"  use   the\tfirst\n one , or both ,; "` | header, entries before and after, unknown fields and free lines, extra and missing blank lines between entries |
| `existing` | 5 | `"ok,"` | `Answer` and `Answered` lines already there, a second `Answer` line |
| `end` | 2 | `"ok"` | last entry at the end of the file without a newline |
| `noheader` | 1 | ``"s\u00ed: keep `it` \| as **is**."`` | no header (the script adds its own), another heading inside an entry, empty `Refs` |
| `blankheader` | 1 | `"ok"` | only blank lines before the first entry, `Status:open` without a space |
| `crlf` | 1 | `"two\r\nlines;"` | CRLF line endings |
| `separators` | 7 | `"a\x1cb\u00a0c\u3000d\u2028e\x85f\u200bg ;, ;"` | a byte order mark, every separator of `str.splitlines`, spaces of `str.split`, `## Q-007` |

## Line endings

The script reads any line ending and writes the one of its platform, so on Windows its output is the "after" with
CRLF; the test expects that there. `.gitattributes` keeps these files as they are on every checkout.
