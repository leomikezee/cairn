#!/usr/bin/env bash
# Generates a large vault of random notes and tasks, and measures how long
# the cairn commands take on it. The result shows whether Cairn needs the
# index cache that designs/architecture.md describes.
#
# Usage, from any directory:
#
#     scripts/bench-index.sh [NOTES] [TASKS]
#
# NOTES is the number of notes, and the default is 5000. TASKS is the number
# of open tasks in todo.txt, and the default is 2000.
#
# The script uses a temporary vault and a temporary config directory. It
# does not read or change your own vault or your own config file.
#
# Environment variables:
#
#     KEEP=1     Keep the generated vault and print its path.
#     RUNS=N     Run each command N times. The default is 5.
#     CAIRN=PATH Use this cairn binary and do not build one.

set -euo pipefail

notes="${1:-5000}"
tasks="${2:-2000}"
runs="${RUNS:-5}"

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
if [ "${KEEP:-0}" = 1 ]; then
    echo "The vault stays in $work/vault"
else
    trap 'rm -rf "$work"' EXIT
fi

unset VISUAL EDITOR
vault="$work/vault"

if [ -n "${CAIRN:-}" ]; then
    cairn="$CAIRN"
else
    # Build in release mode, because a debug build is several times slower
    # and does not show what a user gets.
    echo "Building cairn in release mode..."
    cargo build --quiet --release --manifest-path "$repo/Cargo.toml"
    cairn="$repo/target/release/cairn"
fi

# Keep cairn away from your own config file and your own vault. Linux finds
# the config file through the XDG variables, and macOS finds it through
# HOME. Set HOME after the build, because cargo needs your own HOME.
export HOME="$work/home"
export XDG_CONFIG_HOME="$work/config"
export XDG_STATE_HOME="$work/state"
export CAIRN_VAULT="$vault"

# The same seed gives the same vault, so two runs can be compared.
RANDOM=20261127

words=(
    sync merge vault note task inbox project context agenda review
    capture defer repeat archive link backlink index cache storage file
    order line edit tag format plain text markdown editor terminal
    phone browser server folder device conflict copy base remote adapter
    timer session focus break plan idea draft summary source quote
    design decision reason cost limit rule example question answer result
)
projects=(kitchen garden travel cairn taxes reading health car house work)
contexts=(phone home computer errands office waiting someday)

# Prints a random word.
word() {
    echo -n "${words[RANDOM % ${#words[@]}]}"
}

# Prints a sentence of random words.
sentence() {
    local count=$((6 + RANDOM % 10)) i
    for ((i = 0; i < count; i++)); do
        word
        echo -n " "
    done
}

# Prints the id of note number $1. The id has 12 digits, as a real id has.
note_id() {
    printf '2%011d' "$1"
}

echo "Generating $notes notes and $tasks tasks. This takes about half a minute..."
mkdir -p "$vault/notes" "$vault/journal"

# Build the paragraphs one time. Each note then picks some of them, so the
# generation stays fast.
paragraphs=()
for ((p = 0; p < 200; p++)); do
    text=""
    for ((s = 0; s < 5; s++)); do
        one="$(sentence)"
        text+="${one% }. "
    done
    paragraphs+=("$text")
done

types=(fleeting literature permanent)
for ((n = 1; n <= notes; n++)); do
    id="$(note_id "$n")"
    title="$(word) $(word) $(word) $n"
    slug="${title// /-}"
    {
        printf -- '---\nid: "%s"\ntitle: %s\ntype: %s\ntags: [%s, %s]\n---\n\n' \
            "$id" "$title" "${types[RANDOM % 3]}" "$(word)" "$(word)"
        printf '# %s\n\n' "$title"
        for ((p = 0; p < 6; p++)); do
            printf '%s\n\n' "${paragraphs[RANDOM % ${#paragraphs[@]}]}"
        done
        # Each note links to four other notes by id. One note in ten also
        # links to the previous note by title, and one in ten has a broken
        # link.
        for ((l = 0; l < 4; l++)); do
            printf 'See [[%s]].\n' "$(note_id $((1 + RANDOM % notes)))"
        done
        if ((n % 10 == 0)); then
            printf 'Also [[%s]].\n' "$previous_title"
        fi
        if ((n % 10 == 5)); then
            printf 'Later: [[a note that does not exist %s]].\n' "$n"
        fi
    } >"$vault/notes/$id-$slug.md"
    previous_title="$title"
done

# Prints one random task line.
task_line() {
    local line
    line="$(sentence)"
    line="${line% }"
    if ((RANDOM % 2 == 0)); then
        line+=" +${projects[RANDOM % ${#projects[@]}]}"
    fi
    if ((RANDOM % 2 == 0)); then
        line+=" @${contexts[RANDOM % ${#contexts[@]}]}"
    fi
    if ((RANDOM % 4 == 0)); then
        line+=" $(printf 'due:2026-%02d-%02d' $((1 + RANDOM % 12)) $((1 + RANDOM % 28)))"
    fi
    if ((RANDOM % 10 == 0)); then
        line+=" $(printf 't:2027-%02d-%02d' $((1 + RANDOM % 12)) $((1 + RANDOM % 28)))"
    fi
    echo "$line"
}

for ((t = 0; t < tasks; t++)); do
    task_line
done >"$vault/todo.txt"
for ((t = 0; t < 50; t++)); do
    task_line
done >"$vault/inbox.txt"
# The archive is larger than the todo list in a vault that is in use.
for ((t = 0; t < tasks * 2; t++)); do
    echo "x 2026-01-15 2026-01-01 $(task_line)"
done >"$vault/done.txt"

size="$(du -sh "$vault" | cut -f1)"
echo "The vault has $notes notes, $tasks open tasks, and is $size on disk."

# Prints the mean time of a command in milliseconds, over $runs runs.
#   measure <label> <command...>
measure() {
    local label="$1" start end total=0 i
    shift
    # Run the command one time without a measurement, so the operating
    # system has the files in memory. A session is in that state after its
    # first command.
    "$@" >/dev/null
    for ((i = 0; i < runs; i++)); do
        start="$(date +%s%N)"
        "$@" >/dev/null
        end="$(date +%s%N)"
        total=$((total + end - start))
    done
    printf '%-34s %6d ms\n' "$label" $((total / runs / 1000000))
}

some_id="$(note_id $((notes / 2)))"

echo
echo "Mean of $runs runs, with the files already in memory:"
echo
measure "cairn skill (start-up only)" "$cairn" skill
echo
echo "Tasks. These commands read the three todo files."
measure "cairn task list" "$cairn" task list
measure "cairn task next" "$cairn" task next
measure "cairn task list +kitchen @home" "$cairn" task list +kitchen @home
measure "cairn task agenda --days 365" "$cairn" task agenda --days 365
measure "cairn task review" "$cairn" task review
measure "cairn task projects" "$cairn" task projects
echo
echo "Notes. These commands read and parse every note."
measure "cairn note list" "$cairn" note list
measure "cairn note list --tag sync" "$cairn" note list --tag sync
measure "cairn note find merge conflict" "$cairn" note find merge conflict
measure "cairn note show <id>" "$cairn" note show "$some_id"
measure "cairn note backlinks <id>" "$cairn" note backlinks "$some_id"
measure "cairn note check" "$cairn" note check
echo
echo "A command feels instant below about 100 ms. If the note commands are"
echo "well above that, the index cache in designs/architecture.md is worth"
echo "building. Compare with 'cairn skill', which shows the start-up cost."
