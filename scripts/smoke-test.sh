#!/usr/bin/env bash
# Runs the cairn command against a temporary vault and a temporary config
# directory, and checks the output of each step. It does not read or change
# your own vault or your own config file.
#
# Usage, from any directory:
#
#     scripts/smoke-test.sh
#
# The script stops at the first check that fails and prints the output that
# it checked.

set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# `cairn init` writes the config file here, not in ~/.config.
export XDG_CONFIG_HOME="$work/config"
# `cairn pomo` keeps the timer that runs here, not in ~/.local/state.
export XDG_STATE_HOME="$work/state"
# The config file selects the vault, so these must not override it.
unset CAIRN_VAULT VISUAL EDITOR

vault="$work/vault"
config="$XDG_CONFIG_HOME/cairn/config.toml"

echo "Building cairn..."
cargo build --quiet --manifest-path "$repo/Cargo.toml"
cairn="$repo/target/debug/cairn"

steps=0

# Prints a message and stops the script.
fail() {
    echo
    echo "FAILED: $1"
    echo "--- output ---"
    echo "$2"
    echo "--------------"
    exit 1
}

# Checks that a text contains a fixed string.
#   has <step name> <text> <string>
has() {
    steps=$((steps + 1))
    if ! grep --quiet --fixed-strings -- "$3" <<<"$2"; then
        fail "$1: expected to find: $3" "$2"
    fi
    echo "ok  $1"
}

# Checks that a text does not contain a fixed string.
#   lacks <step name> <text> <string>
lacks() {
    steps=$((steps + 1))
    if grep --quiet --fixed-strings -- "$3" <<<"$2"; then
        fail "$1: expected not to find: $3" "$2"
    fi
    echo "ok  $1"
}

# Checks the number of lines of a text.
#   lines <step name> <text> <count>
lines() {
    steps=$((steps + 1))
    local count=0
    if [ -n "$2" ]; then
        count="$(grep --count '' <<<"$2")"
    fi
    if [ "$count" -ne "$3" ]; then
        fail "$1: expected $3 lines, got $count" "$2"
    fi
    echo "ok  $1"
}

# Checks that a path exists.
#   exists <path>
exists() {
    steps=$((steps + 1))
    if [ ! -e "$1" ]; then
        fail "expected $1 to exist" "$(ls -A "$(dirname "$1")" 2>&1)"
    fi
    echo "ok  ${1#"$work"/} exists"
}

echo
echo "== init =="
out="$("$cairn" init "$vault")"
has "init reports the vault" "$out" "vault:"
for name in inbox.txt todo.txt done.txt notes journal; do
    exists "$vault/$name"
done
exists "$config"
settings="$(cat "$config")"
for part in "[tags]" 'due = ["due"]' "[tui]" "mouse = true" "color = true" 'preview_command = ""' "[tui.theme]" 'project = "cyan"' "[pomo]" "work = 25" "[next]" "[list]" "[agenda]" "hide_contexts" "hide_tags"; do
    has "the config file has $part" "$settings" "$part"
done

# A second init keeps the files and creates nothing.
out="$("$cairn" init "$vault")"
lacks "a second init creates nothing" "$out" "created:"

echo
echo "== add and list =="
out="$("$cairn" task add Call Bob about the tiles @phone)"
has "add goes to the inbox" "$out" "inbox:1"
has "add keeps the text" "$out" "Call Bob about the tiles @phone"

"$cairn" task add -l todo Order the tiles +kitchen due:2026-12-05 >/dev/null
"$cairn" task add -l todo Quote from Ann +kitchen >/dev/null
"$cairn" task add -l todo Renew passport >/dev/null

out="$("$cairn" task list)"
lines "list shows every open task" "$out" 4
out="$("$cairn" task list +kitchen)"
lines "list +kitchen shows the project" "$out" 2
out="$("$cairn" task list -l inbox)"
lines "list -l inbox shows one list" "$out" 1

if "$cairn" task add -l kitchen Buy grout >/dev/null 2>&1; then
    fail "add -l kitchen must fail, because a project is not a list" ""
fi
steps=$((steps + 1))
echo "ok  a project name is not a list"

echo
echo "== tag, untag, and next =="
out="$("$cairn" task tag todo:2 @waiting)"
has "tag adds a context" "$out" "Quote from Ann +kitchen @waiting"
out="$("$cairn" task tag todo:3 t:2099-01-01)"
has "tag adds a defer date" "$out" "t:2099-01-01"

out="$("$cairn" task next)"
lines "next hides the waiting task and the deferred task" "$out" 1
has "next shows the active task" "$out" "Order the tiles"
out="$("$cairn" task list)"
lines "list still shows every task" "$out" 4

out="$("$cairn" task untag todo:2 @waiting)"
lacks "untag removes the context" "$out" "@waiting"
out="$("$cairn" task next)"
lines "next shows the task again" "$out" 2

out="$("$cairn" task tag todo:2 due:2026-12-20)"
has "tag sets a due date" "$out" "due:2026-12-20"
out="$("$cairn" task untag todo:2 due)"
lacks "untag removes a tag by its key" "$out" "due:"

echo
echo "== settings change what next hides =="
cat >"$config" <<EOF
vault = "$vault"

[tags]
due = ["截止", "due"]

[next]
hide_contexts = ["phone"]
hide_tags = []
EOF
out="$("$cairn" task next)"
lines "with no hidden tag, the deferred task is a next action" "$out" 3
"$cairn" task move inbox:1 todo >/dev/null
out="$("$cairn" task next)"
lacks "next hides the context from the settings" "$out" "@phone"
"$cairn" task add -l todo 交报告 截止:2026-12-01 >/dev/null
out="$("$cairn" task agenda --days 3650)"
has "the agenda reads a due date under another key" "$out" "交报告"
has "the agenda still reads the default key" "$out" "Order the tiles"
"$cairn" task rm todo:5 >/dev/null
"$cairn" task move todo:4 inbox >/dev/null

# Back to the default settings.
cat >"$config" <<EOF
vault = "$vault"
EOF

echo
echo "== projects, agenda, and review =="
out="$("$cairn" task projects)"
has "projects counts the open tasks and the next actions" "$out" "kitchen  2 open, 2 next"
out="$("$cairn" task agenda --days 3650)"
has "agenda shows the task with a due date" "$out" "Order the tiles"
lines "agenda shows only tasks with a due date" "$out" 1
out="$("$cairn" task review)"
has "review counts the inbox" "$out" "Inbox: 1 to process"
has "review has a section for a hidden context" "$out" "@waiting: 0"
has "review has a section for a hidden tag" "$out" "t: 1"

echo
echo "== done, repeat, and archive =="
out="$("$cairn" task done todo:1)"
has "done completes the task" "$out" "done  todo:1  x "
"$cairn" task add -l todo Water plants due:2026-01-01 rec:1w >/dev/null
out="$("$cairn" task done todo:4)"
has "done adds the next task of a repeating task" "$out" "next  todo:5"
out="$("$cairn" task archive)"
has "archive moves the completed tasks" "$out" "archived 2 completed tasks"
lines "done.txt has the completed tasks" "$(cat "$vault/done.txt")" 2
has "todo.txt keeps the next repeating task" "$(cat "$vault/todo.txt")" "Water plants"
lacks "todo.txt has no completed task" "$(cat "$vault/todo.txt")" "x 20"

echo
echo "== inbox answers =="
out="$(printf '+kitchen @errands\n' | "$cairn" task inbox)"
has "inbox reports what is left" "$out" "0 left in the inbox"
has "an answer of words adds them" "$(cat "$vault/todo.txt")" "@phone +kitchen @errands"

echo
echo "== notes =="
out="$("$cairn" note new --no-edit --type permanent -t sync Sync design)"
has "note new prints the path" "$out" "-sync-design.md"
note="$vault/$out"
exists "$note"
out="$("$cairn" note list)"
has "note list shows the title" "$out" "Sync design"
out="$("$cairn" note list --tag sync)"
lines "note list --tag filters" "$out" 1
out="$("$cairn" note show "sync design")"
has "note show finds a note by its title" "$out" "title: Sync design"
printf 'See [[Sync design]] and [[missing note]].\n' >"$vault/notes/other.md"
out="$("$cairn" note backlinks "Sync design")"
has "note backlinks finds the linking note" "$out" "other"
out="$("$cairn" note check)"
has "note check reports a broken link" "$out" "[[missing note]]"

echo
echo "== pomodoro timer =="
out="$("$cairn" pomo status)"
has "status reports no timer" "$out" "no timer runs"
out="$("$cairn" pomo start todo:1)"
has "start shows the phase and the length" "$out" "work 25:00"
has "start shows the task" "$out" "Quote from Ann"
exists "$XDG_STATE_HOME/cairn/pomo.state"
out="$("$cairn" pomo status)"
has "status shows the timer that runs" "$out" "work 2"
out="$("$cairn" pomo status --short)"
lines "status --short prints one line" "$out" 1
if "$cairn" pomo start >/dev/null 2>&1; then
    fail "a second start must fail while a timer runs" ""
fi
steps=$((steps + 1))
echo "ok  a second timer cannot start"
out="$("$cairn" pomo stop)"
has "stop reports a session that stopped early" "$out" "The log does not get a session"
out="$("$cairn" pomo break --long)"
has "break --long starts a long break" "$out" "long-break 15:00"
"$cairn" pomo stop >/dev/null
out="$("$cairn" pomo log)"
has "log counts the sessions" "$out" "work sessions: 0, breaks: 0, minutes: 0"

echo
echo "== skill =="
out="$("$cairn" skill)"
has "skill prints the skill" "$out" "name: cairn"

echo
echo "All $steps checks passed."
