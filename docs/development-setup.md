# Set up the development environment

This guide gives you a shell with the Rust tools and shows you how to run
the tests. You need Nix with flakes enabled. direnv is optional.

## Load the tools

`flake.nix` pins the tools: `cargo`, `rustc`, `clippy`, `rustfmt`, and
`rust-analyzer`.

If you use direnv:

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

Run each of these commands.

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt
nix fmt
```

`cargo clippy` prints nothing after `Finished` when the code has no lint
warnings.

## If Nix cannot find a new file

Nix reads only the files that git tracks. Run `git add` on the new file, then
run the `nix` command again.

## Related documents

- [Source layout](source-layout.md) lists the source files.
- [Rules for work on Cairn](../AGENTS.md) has the rules for code and for
  commit messages.
