# Todo file format

A todo list in a vault is a
[todo.txt](https://github.com/todotxt/todo.txt) file. Any todo.txt tool can
read and edit the file. This document states what Cairn reads from a line,
which tags have a meaning in Cairn, and what Cairn guarantees when it writes
a file.

## Lines

A todo file is a sequence of lines.

- Each line that is not blank is one task.
- A line that is empty or contains only whitespace is a blank line. A blank
  line is not a task. Cairn keeps each blank line in its position.
- A line ends with `\n` or with `\r\n`. Cairn keeps the line endings that a
  file has.
- If the last line of a file has no line ending, Cairn does not add one.
- A new file uses `\n`.

## Parts of a line

An open task has these parts:

```
(A) 2026-11-27 Call Bob about the tiles +kitchen @phone due:2026-12-01
│   │          └ body
│   └ creation date, optional
└ priority, optional
```

A completed task has these parts:

```
x 2026-11-28 2026-11-27 Call Bob about the tiles +kitchen @phone pri:A
│ │          │          └ body
│ │          └ creation date, optional, only after a completion date
│ └ completion date, optional
└ completion marker
```

| Part | Form |
|---|---|
| Completion marker | A lowercase `x` and one space, at the start of the line |
| Priority | `(`, one uppercase letter from `A` to `Z`, `)`, and one space, at the start of the line |
| Date | `YYYY-MM-DD`, a date that exists in the calendar, and one space |
| Body | All the text after the parts above |

A part that has the wrong form or the wrong position belongs to the body.

## Words in the body

Whitespace separates the words of the body.

| Word | Meaning |
|---|---|
| `+name` | The task belongs to the project `name` |
| `@name` | The task has the context `name` |
| `key:value` | The task has the tag `key` with the value `value` |

A tag has these limits:

- The key starts with a letter. The other characters of the key are
  letters, digits, `_`, or `-`.
- The value is not empty and does not start with `//`.

For example, `10:30` and `https://example.org` are not tags.

## Tags that have a meaning in Cairn

| Tag | Meaning |
|---|---|
| `due:YYYY-MM-DD` | The due date. The task appears in the agenda. |
| `t:YYYY-MM-DD` | The defer date. Before this date, the task does not appear in the next actions. |
| `rec:<interval>` | The task repeats. See [Repeating tasks](#repeating-tasks). |
| `pri:A` | The priority that a completed task had. |
| `note:<id>` | The task refers to the note with this id. |

If Cairn cannot read the value of a tag, the tag has no effect, and Cairn
keeps the tag as written. An example is `due:soon`.

### Completed tasks

When you complete a task, Cairn makes these changes to the line:

1. Cairn adds the completion marker and the date of completion.
2. Cairn moves the priority into a `pri:` tag. A completed line has no
   priority part.

When you reopen the task, Cairn reverses both changes.

### Repeating tasks

The value of `rec:` is a whole number of 1 or more and a unit. An optional
`+` before the number makes the interval strict.

| Unit | Meaning |
|---|---|
| `d` | Days |
| `w` | Weeks |
| `m` | Months |
| `y` | Years |

| Tag | The next task is one interval after |
|---|---|
| `rec:2w` | The date of completion |
| `rec:+2w` | The previous due date. If the task has no due date, the previous defer date. |

When you complete a repeating task, Cairn adds the next task on the line
after the completed task. The next task is open and has the same text and
the same priority. The dates of the next task follow these rules:

| The completed task has | The next task gets |
|---|---|
| A due date | The new due date |
| A due date and a defer date | The new due date, and a defer date the same number of days before it |
| Only a defer date | The new defer date |
| No due date and no defer date | A due date |

- If the completed task had a creation date, the creation date of the next
  task is the date of completion.
- If the new date does not exist in its month, Cairn uses the last day of
  that month. For example, one month after January 31 is the last day of
  February.

## Guarantees when Cairn writes a file

- **A line that you did not edit keeps every byte.** If Cairn reads a file
  and writes the file back, the two files are identical.
- **An edit changes only one word.** When Cairn changes a tag, Cairn
  replaces only that word. Cairn puts a new tag or a new project after the
  last visible character of the line. The spacing in the rest of the line
  does not change.
- **The order of lines does not change.** See
  [Order of lines](vault-format.md#order-of-lines).
- **A task is one line.** Cairn rejects text that contains a line break.
  Cairn does not split or join lines.
