# Set up the development environment

This guide gives you a shell with the Rust tools and shows you how to run
the tests. You need Nix with flakes enabled. direnv is optional.

## Load the tools

`flake.nix` names the tools, and `flake.lock` pins their versions:
`cargo`, `rustc`, `clippy`, `rustfmt`, `rust-analyzer`, `git`, `esbuild`,
and `typescript`. The build of `cairn-serve` runs `esbuild` to bundle the
web UI, so `cargo build` and `cargo test` need the shell of the flake.

If you use direnv, do these steps:

1. Go to the repository.

   ```sh
   cd cairn
   ```

2. Allow direnv to load the flake. You do this one time.

   ```sh
   direnv allow
   ```

direnv now loads the tools each time you enter the folder.

If you do not use direnv, choose one of these:

- To open a shell that has the tools, run `nix develop`.
- To run one command with the tools, put `nix develop -c` before the
  command.

## Run the tests

```sh
cargo test
```

Each group of tests in the output ends with a line that starts with
`test result: ok`.

## Check your change before you commit

Run each command in the
[table of commands](../AGENTS.md#commands), except the benchmark.

`cargo clippy` prints nothing after `Finished` when the code has no lint
warnings.

`scripts/smoke-test.sh` builds the `cairn` command and runs it against a
temporary vault and a temporary config directory. It does not read or
change your own vault or your own config file. The last line of its output
is `All N checks passed.` If a check fails, the script stops and prints the
output that it checked.

## Measure the commands on a large vault

```sh
scripts/bench-index.sh              # 5000 notes and 2000 open tasks
scripts/bench-index.sh 20000 5000   # 20000 notes and 5000 open tasks
```

The script generates a vault of random notes and tasks in a temporary
folder, builds `cairn` in release mode, and prints the mean time of each
command in milliseconds. It does not read or change your own vault or your
own config file.

| Variable | Effect |
|---|---|
| `KEEP=1` | Keeps the generated vault and prints its path |
| `RUNS=N` | Runs each command `N` times. The default is 5. |
| `CAIRN=PATH` | Uses this `cairn` binary and does not build one |

## If Nix cannot find a new file

Nix reads only the files that git tracks. Run `git add` on the new file, then
run the `nix` command again.

## Related documents

- [Source layout](source-layout.md) lists the source files.
- [Rules for work on Cairn](../AGENTS.md) has the rules for code and for
  commit messages.
