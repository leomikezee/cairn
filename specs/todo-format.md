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

No context has a meaning in Cairn. You define every context, for example
`@phone` or `@waiting`. [Contexts](vault-format.md#contexts) describes how
a front end can hide the tasks with some contexts.

## Tags that have a meaning in Cairn

Five tags have a meaning. The format does not fix their keys. A front end
has a setting with a list of keys for each one, so you can use keys in your
own language. The table shows the default key of the `cairn` command.

| Meaning | Default tag | Value |
|---|---|---|
| The due date. The task appears in the agenda. | `due:YYYY-MM-DD` | A date |
| The task repeats. See [Repeating tasks](#repeating-tasks). | `rec:<interval>` | An interval |
| The priority that a completed task had. | `pri:A` | A letter from `A` to `Z` |
| The task refers to a note. | `note:<id>` | The id of the note |
| A defer date. It moves when the task repeats. See [Repeating tasks](#repeating-tasks). | `t:YYYY-MM-DD` | A date |

- Cairn reads the first key of the list that a task has.
- When Cairn writes one of these tags, it changes the key that the task
  already has. If the task has none of the keys, Cairn writes the first
  key of the list.
- The defer tag is different. A task can have a defer date under each key
  of the list, and Cairn reads all of them.
- If the list of a tag is empty, that meaning is off.
- If Cairn cannot read the value of one of these tags, the tag has no
  effect, and Cairn keeps the tag as written. An example is `due:soon`.

The rest of this document writes the default keys, `due:`, `rec:`, `pri:`,
and `t:`. The [command reference](../docs/command-reference.md#tag-keys)
lists the settings of the `cairn` command.

No other tag has a meaning in the format. A defer tag does not hide a task.
A front end lets you name the tags that hide a task from each view, and
those tags can be the defer tags.
[Hidden tasks](vault-format.md#hidden-tasks) has the rules.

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
| `rec:+2w` | The previous due date. If the task has no due date, the previous defer date. If that date plus one interval is not after the date of completion, Cairn adds more intervals until the date is after it. A task completed late then keeps its rhythm. |

When you complete a repeating task, Cairn moves the completed task to
`done.txt` and puts the next task on its line.
[Order of lines](vault-format.md#order-of-lines) has the rules of the move.
The next task is open and has the same text and the same priority.

A defer date is a date in a defer tag. A task can have more than one. Only
the defer tags move. A date in any other tag stays as it is, and that
includes a tag that only hides the task from a view.

The dates of the next task follow these rules:

| The completed task has | The next task gets |
|---|---|
| A due date | The new due date |
| A due date and a defer date | The new due date, and a defer date the same number of days before it |
| Only defer dates | The first defer date moves one interval. The other defer dates keep their distance from it. |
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
  replaces only that word. Cairn puts a new tag, a new project, or a new
  context after the last visible character of the line. The spacing in the
  rest of the line does not change.
- **The order of lines does not change.** See
  [Order of lines](vault-format.md#order-of-lines).
- **A task is one line.** Cairn rejects text that contains a line break.
  Cairn does not split or join lines.
