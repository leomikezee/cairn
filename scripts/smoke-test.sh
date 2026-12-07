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

echo "Building cairn..."
cargo build --quiet --manifest-path "$repo/Cargo.toml"
cairn="$repo/target/debug/cairn"

# Keep cairn away from your own config file. Linux finds it through the XDG
# variables, and macOS finds it through HOME. Set HOME after the build,
# because cargo needs your own HOME.
export HOME="$work/home"
export XDG_CONFIG_HOME="$work/config"
# The config file selects the vault, so CAIRN_VAULT must not override it.
# Without CAIRN_TOKEN, cairn serve has no token, as the checks expect.
# With no editor variable, no command starts an editor.
unset CAIRN_VAULT CAIRN_TOKEN VISUAL EDITOR

vault="$work/vault"
# `cairn init` writes the config file in `config_dir`.
if [ "$(uname -s)" = Darwin ]; then
    config_dir="$HOME/Library/Application Support/cairn"
else
    config_dir="$XDG_CONFIG_HOME/cairn"
fi
config="$config_dir/config.toml"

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

# Prints one line of a file. The first line is 1.
#   line_of <file> <line number>
line_of() {
    local number=0 line
    while IFS= read -r line || [ -n "$line" ]; do
        number=$((number + 1))
        if [ "$number" -eq "$2" ]; then
            printf '%s\n' "$line"
            return
        fi
    done <"$1"
}

# Replaces one line of a file, as a person does in an editor.
#   edit_line <file> <line number> <new text>
edit_line() {
    local number=0 line edited="$work/edited.txt"
    : >"$edited"
    while IFS= read -r line || [ -n "$line" ]; do
        number=$((number + 1))
        if [ "$number" -eq "$2" ]; then
            line="$3"
        fi
        printf '%s\n' "$line" >>"$edited"
    done <"$1"
    mv "$edited" "$1"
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

# Checks that a path does not exist.
#   absent <path>
absent() {
    steps=$((steps + 1))
    if [ -e "$1" ]; then
        fail "expected $1 not to exist" "$(cat "$1" 2>&1)"
    fi
    echo "ok  ${1#"$work"/} does not exist"
}

echo
echo "== init =="
out="$("$cairn" init "$vault")"
has "init reports the vault" "$out" "vault:"
for name in inbox.txt todo.txt done.txt cairn.toml notes journal notes/templates; do
    exists "$vault/$name"
done
has "init reports the settings file" "$out" "created: cairn.toml"
exists "$config"
settings="$(cat "$config")"
for part in "[tui]" "mouse = true" "color = true" 'preview_command = ""' "[pomo]" 'on_finish = ""' "[editor]" 'line_arg = "+{line}"'; do
    has "the config file has $part" "$settings" "$part"
done
lacks "the config file has no setting of the vault" "$settings" "[next]"
shared="$(cat "$vault/cairn.toml")"
for part in "[calendar]" "ganzhi = false" "[pomo]" "work = 25" "[next]" "[list]" "[agenda]" "hide_contexts" "hide_tags"; do
    has "the settings file of the vault has $part" "$shared" "$part"
done

# A second init keeps the files and creates nothing.
out="$("$cairn" init "$vault")"
lacks "a second init creates nothing" "$out" "created:"

# Init edits the config file and keeps what you wrote in it.
echo "# my comment" >>"$config"
"$cairn" init "$vault" >/dev/null
has "init keeps a comment in the config file" "$(cat "$config")" "# my comment"

# A setting that Cairn does not know is an error, so a misspelled name does
# not go unnoticed.
cp "$config" "$work/config.toml.saved"
printf '\n[pomodoro]\nwork = 50\n' >>"$config"
if "$cairn" task list >/dev/null 2>&1; then
    fail "a config file with the unknown table [pomodoro] must fail" ""
fi
steps=$((steps + 1))
echo "ok  an unknown setting is an error"
# Init checks the config file before it creates anything.
if "$cairn" init "$work/second" >/dev/null 2>&1; then
    fail "init with a config file that is not valid must fail" ""
fi
if [ -e "$work/second" ]; then
    fail "init with a config file that is not valid must not create the vault" ""
fi
steps=$((steps + 1))
echo "ok  init creates nothing when the config file is not valid"
cp "$work/config.toml.saved" "$config"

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
if "$cairn" task add -l done Buy grout >/dev/null 2>&1; then
    fail "add -l done must fail, because a new task does not go to the archive" ""
fi
steps=$((steps + 1))
echo "ok  a new task does not go to the archive"

# `--top` puts a task on the first line. The task goes away again, so the
# line numbers below stay as they are.
"$cairn" task add -l todo --top Top task >/dev/null
has "add --top puts the task on the first line" "$(line_of "$vault/todo.txt" 1)" "Top task"
"$cairn" task move todo:1 inbox --top >/dev/null
has "move --top puts the task on the first line" "$(line_of "$vault/inbox.txt" 1)" "Top task"
"$cairn" task rm inbox:1 >/dev/null
lacks "rm removes the task" "$(cat "$vault/inbox.txt" "$vault/todo.txt")" "Top task"

echo
echo "== another vault =="
# `--vault` and CAIRN_VAULT choose a vault other than the one in the config
# file.
other="$work/other"
mkdir -p "$other/notes" "$other/journal"
touch "$other/inbox.txt" "$other/todo.txt" "$other/done.txt"
"$cairn" --vault "$other" task add Other vault task >/dev/null
has "--vault writes to the other vault" "$(cat "$other/inbox.txt")" "Other vault task"
lacks "--vault leaves the config vault alone" "$(cat "$vault/inbox.txt")" "Other vault task"
out="$(CAIRN_VAULT="$other" "$cairn" task list)"
has "CAIRN_VAULT reads the other vault" "$out" "Other vault task"
out="$("$cairn" task list)"
lacks "without them, the config file chooses the vault" "$out" "Other vault task"

echo
echo "== edit and next =="
# `task edit` runs the editor with the line number and the path. `echo` as
# the editor prints them.
out="$(EDITOR=echo "$cairn" task edit todo:2)"
has "edit passes the line to the editor" "$out" "+2 "
has "edit passes the todo file to the editor" "$out" "todo.txt"
if EDITOR=echo "$cairn" task edit todo:99 >/dev/null 2>&1; then
    fail "edit of a line past the end must fail" ""
fi
steps=$((steps + 1))
echo "ok  edit refuses a line that is not a task"

# Edit the lines as a person does in the editor.
quote="$(line_of "$vault/todo.txt" 2)"
renew="$(line_of "$vault/todo.txt" 3)"
edit_line "$vault/todo.txt" 2 "$quote @waiting"
edit_line "$vault/todo.txt" 3 "$renew t:2099-01-01"

out="$("$cairn" task next)"
lines "next hides the waiting task and the deferred task" "$out" 1
has "next shows the active task" "$out" "Order the tiles"
out="$("$cairn" task list)"
lines "list still shows every task" "$out" 4

edit_line "$vault/todo.txt" 2 "$quote"
out="$("$cairn" task next)"
lines "next shows the task again" "$out" 2

echo
echo "== settings change what next hides =="
# A setting of the vault in the config file is an error that names the
# settings file.
cp "$config" "$work/config.toml.saved"
printf '\n[next]\nhide_tags = []\n' >>"$config"
out="$("$cairn" task next 2>&1 || true)"
has "the error names the settings file" "$out" "cairn.toml"
cp "$work/config.toml.saved" "$config"

cp "$vault/cairn.toml" "$work/cairn.toml.saved"
cat >"$vault/cairn.toml" <<EOF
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
lacks "the agenda reads no due date under another key" "$out" "交报告"
has "the agenda reads the due: key" "$out" "Order the tiles"
"$cairn" task rm todo:5 >/dev/null
"$cairn" task move todo:4 inbox >/dev/null

# Go back to the default settings.
cp "$work/cairn.toml.saved" "$vault/cairn.toml"

echo
echo "== projects, agenda, and review =="
out="$("$cairn" task projects)"
has "projects counts the open tasks and the next actions" "$out" "kitchen  2 open, 2 next"
out="$("$cairn" task agenda --days 3650)"
has "agenda shows the task with a due date" "$out" "Order the tiles"
lines "agenda shows only tasks with a due date" "$out" 1
out="$("$cairn" task review)"
has "review counts the inbox" "$out" "Inbox: 1"
has "review has a section for the last week" "$out" "Done in the last 7 days:"
has "review has a section for a hidden context" "$out" "@waiting: 0"
has "review has a section for a hidden tag" "$out" "t: 1"

echo
echo "== complete, repeat, reopen, and archive =="
out="$("$cairn" task move todo:1 done)"
has "a move to done prints the reference with its code" "$out" "done:1:"
has "a move to done completes the task" "$out" "  x "
"$cairn" task add -l todo Water plants due:2026-01-01 rec:1w >/dev/null
out="$("$cairn" task move todo:3 done)"
has "a move to done adds the next task of a repeating task" "$out" "next  todo:3:"
# The creation date of the next task is today, so check only its text.
next_line="$(grep '^next' <<<"$out")"
has "the next task has the text of the task" "$next_line" "Water plants due:"
lacks "the next task is open" "$next_line" "x 20"
out="$("$cairn" task move done:1 todo)"
has "a move out of done reopens the task" "$out" "todo:4:"
lacks "the reopened task has no completion mark" "$out" "x 20"
lines "done.txt has the completed task" "$(cat "$vault/done.txt")" 1
out="$("$cairn" task list -l done)"
lines "list -l done shows the archive" "$out" 1
has "list -l done shows the completed task" "$out" "  x "

# A reference with the code from a listing refuses a line that another
# program changed after the listing.
out="$("$cairn" task list -l todo)"
first="${out%%$'\n'*}"
reference="${first%% *}"
has "list prints a reference with a code" "$reference" "todo:1:"
quote="$(line_of "$vault/todo.txt" 1)"
edit_line "$vault/todo.txt" 1 "$quote @changed"
if "$cairn" task rm "$reference" >/dev/null 2>&1; then
    fail "rm with the code of a line that changed must fail" ""
fi
steps=$((steps + 1))
echo "ok  a reference with an old code changes nothing"
has "the changed line is still there" "$(cat "$vault/todo.txt")" "@changed"
edit_line "$vault/todo.txt" 1 "$quote"

# A task that a person completes in an editor stays in todo.txt until
# archive moves it.
printf 'x 2026-01-02 Paid the bill\n' >>"$vault/todo.txt"
out="$("$cairn" task archive)"
has "archive moves the task completed by hand" "$out" "archived 1 completed tasks"
lines "done.txt has the completed tasks" "$(cat "$vault/done.txt")" 2
has "todo.txt keeps the next repeating task" "$(cat "$vault/todo.txt")" "Water plants"
lacks "todo.txt has no completed task" "$(cat "$vault/todo.txt")" "x 20"

echo
echo "== notes =="
out="$("$cairn" note add --no-edit --type permanent -t sync Sync design)"
has "note add prints the path" "$out" "-sync-design.md"
note="$vault/$out"
exists "$note"
out="$("$cairn" note list)"
has "note list shows the title" "$out" "Sync design"
out="$("$cairn" note list --tag sync)"
lines "note list --tag filters" "$out" 1
out="$("$cairn" note list sync design)"
has "note list with words finds the note" "$out" "Sync design"
out="$("$cairn" note list no-such-word)"
lines "note list with words leaves out the other notes" "$out" 0
out="$("$cairn" note show "sync design")"
has "note show finds a note by its title" "$out" "title: Sync design"
# `echo` as the editor prints the file that the editor gets.
out="$(EDITOR=echo "$cairn" note edit "sync design")"
has "note edit passes the note to the editor" "$out" "-sync-design.md"
printf 'See [[Sync design]] and [[missing note]].\n' >"$vault/notes/other.md"
out="$("$cairn" note related "Sync design")"
has "note related shows the linking note" "$out" "Linked from: 1"
has "note related names the linking note" "$out" "other"
out="$("$cairn" note check)"
has "note check reports a broken link" "$out" "[[missing note]]"
out="$("$cairn" note add --no-edit --dir projects/kitchen Tile choices)"
has "note add --dir puts the note in the folder" "$out" "notes/projects/kitchen/"
exists "$vault/$out"
out="$("$cairn" note journal 2026-11-27 --no-edit)"
has "note journal prints the path" "$out" "journal/2026-11-27.md"
exists "$vault/journal/2026-11-27.md"
printf '# Friday\n' >"$vault/journal/2026-11-27.md"
"$cairn" note journal 2026-11-27 --no-edit >/dev/null
has "note journal keeps a note that exists" "$(cat "$vault/journal/2026-11-27.md")" "# Friday"
# A note in a subfolder of the journal is not the note of a day.
mkdir -p "$vault/journal/2026"
printf '# Old Saturday\n' >"$vault/journal/2026/2026-11-28.md"
out="$("$cairn" note journal 2026-11-28 --no-edit)"
has "note journal uses only the journal folder itself" "$out" "journal/2026-11-28.md"
lacks "note journal skips a subfolder" "$out" "journal/2026/"
rm "$vault/journal/2026-11-28.md" "$vault/journal/2026/2026-11-28.md"
rmdir "$vault/journal/2026"
out="$("$cairn" note related other)"
has "note related shows a link to a note" "$out" "Sync design"
has "note related shows a link without a note" "$out" "missing note  (no such note)"
has "note related counts the tasks" "$out" "Tasks: 0"
# `echo` as the editor prints the file that the editor gets.
out="$(EDITOR=echo "$cairn" note template edit meeting)"
has "note template edit prints the path" "$out" "notes/templates/meeting.md"
lines "note template edit passes the file to the editor" "$out" 2
exists "$vault/notes/templates/meeting.md"
printf -- '---\nid: "{{id}}"\ntitle: "{{title}}"\ntype: meeting\n---\n\n# {{title}} ({{date}})\n' >"$vault/notes/templates/meeting.md"
EDITOR=true "$cairn" note template edit meeting >/dev/null
has "note template edit keeps a template that exists" "$(cat "$vault/notes/templates/meeting.md")" "type: meeting"
out="$("$cairn" note template list)"
has "note template list lists templates" "$out" "meeting"
out="$("$cairn" note add --no-edit --template meeting Weekly sync)"
has "note add --template creates the note" "$out" "-weekly-sync.md"
has "template rendered the title" "$(cat "$vault/$out")" "# Weekly sync ("

echo
echo "== pomodoro timer =="
out="$("$cairn" pomo status)"
has "status reports no timer" "$out" "no timer runs"
out="$("$cairn" pomo start todo:1)"
has "start shows the phase and the length" "$out" "work 25:00"
has "start shows the task" "$out" "Quote from Ann"
exists "$vault/pomodoro.state"
out="$("$cairn" pomo status)"
has "status shows the timer that runs" "$out" "work 2"
out="$("$cairn" pomo status --short)"
lines "status --short prints one line" "$out" 1
if "$cairn" pomo start >/dev/null 2>&1; then
    fail "a second start must fail while a timer runs" ""
fi
steps=$((steps + 1))
echo "ok  a second timer cannot start"
if "$cairn" pomo break --minutes 0 >/dev/null 2>&1; then
    fail "break --minutes 0 must fail, because a timer needs 1 minute or more" ""
fi
steps=$((steps + 1))
echo "ok  a timer of 0 minutes cannot start"
out="$("$cairn" pomo stop)"
has "stop reports a session that stopped early" "$out" "The log does not get a session"
absent "$vault/pomodoro.state"
out="$("$cairn" pomo break --long)"
has "break --long starts a long break" "$out" "long-break 15:00"
"$cairn" pomo stop >/dev/null
out="$("$cairn" pomo start --minutes 1)"
has "start --minutes sets the length" "$out" "work 01:00"
"$cairn" pomo stop >/dev/null
out="$("$cairn" pomo log)"
has "log counts the sessions" "$out" "work sessions: 0, breaks: 0, minutes: 0"
out="$("$cairn" pomo log --days 7)"
has "log --days counts the sessions of more days" "$out" "work sessions: 0, breaks: 0, minutes: 0"
if "$cairn" pomo wait >/dev/null 2>&1; then
    fail "wait must fail when no timer runs" ""
fi
steps=$((steps + 1))
echo "ok  wait fails when no timer runs"

echo
echo "== web app =="
if "$cairn" serve --listen 0.0.0.0:47127 >/dev/null 2>&1; then
    fail "serve on an address for other computers must fail without a token" ""
fi
steps=$((steps + 1))
echo "ok  serve needs a token for an address that other computers reach"
port=47128
"$cairn" serve --listen "127.0.0.1:$port" >"$work/serve.log" 2>&1 &
server=$!
# Stop the server also when a check below fails.
trap 'kill "$server" 2>/dev/null || true; rm -rf "$work"' EXIT
out=""
for _ in $(seq 50); do
    if out="$(curl --silent --fail "http://127.0.0.1:$port/api/status")"; then
        break
    fi
    sleep 0.1
done
has "serve answers /api/status" "$out" '"vault":"vault"'
has "serve prints its address" "$(cat "$work/serve.log")" "http://127.0.0.1:$port"
out="$(curl --silent --fail "http://127.0.0.1:$port/api/next")"
has "serve answers /api/next" "$out" '"name":"next","tasks":['
out="$(curl --silent --fail -H 'Content-Type: application/json' \
    -d '{"text":"Captured from the web app"}' "http://127.0.0.1:$port/api/tasks/add")"
has "serve adds a task" "$out" '"message":"added to inbox"'
has "the task from the web app is in inbox.txt" "$(cat "$vault/inbox.txt")" "Captured from the web app"
out="$(curl --silent --fail -H 'Content-Type: application/json' -d '{}' "http://127.0.0.1:$port/api/timer/start")"
has "serve starts the timer of the vault" "$out" '"phase":"work"'
out="$("$cairn" pomo status)"
has "the timer of the web app shows in cairn pomo" "$out" "work 2"
out="$(curl --silent --fail -H 'Content-Type: application/json' -d '{}' "http://127.0.0.1:$port/api/timer/stop")"
has "serve stops the timer" "$out" '"timer":null'
absent "$vault/pomodoro.state"
out="$(curl --silent --fail "http://127.0.0.1:$port/manifest.webmanifest")"
has "serve serves the manifest of the PWA" "$out" '"display": "standalone"'
out="$(curl --silent --fail "http://127.0.0.1:$port/sw.js")"
lacks "the service worker has the version of the app" "$out" "__CAIRN_VERSION__"
out="$(curl --silent --fail "http://127.0.0.1:$port/")"
has "serve serves the page of the app" "$out" '<script type="module" src="/app.js">'
kill "$server"
wait "$server" 2>/dev/null || true

echo
echo "== skill =="
out="$("$cairn" skill)"
has "skill prints the skill" "$out" "name: cairn"

echo
echo "All $steps checks passed."
