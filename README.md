<p align="center">
  <img src="icons/icon_original.jpeg" alt="Cairn icon" width="160">
</p>

# Cairn

Cairn is a plain-text tool for GTD task management, a Zettelkasten, and the
pomodoro technique. Your tasks are [todo.txt](http://todotxt.org/) files and
your notes are Markdown files. Both are in one folder that you own, called
the vault.

- On a computer, you use Cairn in the terminal, as commands and as a
  full-screen interface.
- In a browser, or installed as a PWA on a computer or a phone, you use a
  self-hosted web app to capture, view, and make small edits.
- Both front ends use the same core library, so the rules are the same
  everywhere.

## What exists now

The core library, the `cairn` command, the full-screen interface, and the
web app exist. The [roadmap](designs/roadmap.md) lists the phases.

Cairn does not sync vaults itself. Use git, Syncthing, or a cloud drive to
sync the vault folder across devices.

## Try the command

```sh
cargo run -- init ~/vault
cargo run -- task add Call Bob about the tiles @phone
cargo run -- task list -l inbox
cargo run -- task next
cargo run -- note add Kitchen plan
```

The [command reference](docs/command-reference.md) lists every command.

## What a vault contains

A vault has three todo.txt files, the log of the pomodoro timer, and two
folders of Markdown notes. A task is one line, and words in the line say
what the task belongs to:

```
Order the tiles +kitchen @computer due:2026-12-05
```

These documents have the details:

- The [vault format](specs/vault-format.md) lists the files and the rules
  for the todo lists.
- The [todo file format](specs/todo-format.md) specifies a task line and
  its words.
- The [note format](specs/note-format.md) specifies a note.

## Where things are in this repository

| Path | Contents |
|---|---|
| `crates/cairn-core` | The core library, in Rust |
| `crates/cairn-serve` | The web app: the HTTP server of `cairn serve` and the TypeScript web UI |
| `crates/cairn-cli` | The `cairn` command |
| `specs/` | The files in a vault and what Cairn reads from each one |
| `designs/` | The architecture and the roadmap |
| `docs/` | Guides and reference for people who work on Cairn |
| `skills/cairn/` | A skill that teaches an LLM the vault format and the commands |
| `scripts/` | The smoke test and the benchmark of the `cairn` command, and the script that fetches the CodeMirror packages |
| `nix/` | The NixOS module and the Home Manager module |
| `AGENTS.md` | Rules for coding agents that work in this repository |

## Install with Nix

The flake has the package, `packages.<system>.default`, an overlay, a
NixOS module, and a Home Manager module. Add the flake to the inputs of
your own flake. Replace the URL with the location of your copy of Cairn:

```nix
inputs.cairn = {
  url = "git+file:///path/to/cairn";
  inputs.nixpkgs.follows = "nixpkgs";
};
```

The Home Manager module installs `cairn` for one user and can write its
config file. The `settings` option takes the settings of `config.toml`,
which the
[command reference](docs/command-reference.md#the-config-file-of-a-device)
lists. The settings that every device shares are in `cairn.toml` in the
vault, so they are not part of the module:

```nix
# In the modules of home-manager.users.you, or of a standalone Home
# Manager configuration:
imports = [ inputs.cairn.homeModules.default ];
programs.cairn = {
  enable = true;
  settings = {
    vault = "/home/you/vault";
    tui.theme.preset = "catppuccin-mocha";
  };
};
```

With `settings`, the config file is in the Nix store, so `cairn init`
cannot change it. Without `settings`, the module writes no config file,
and `cairn init` writes one as usual.

The Home Manager module can also run the web app, `cairn serve`, as a
service of the user. The service is a systemd user service on Linux and a
launchd agent on macOS. The theme and the address can be in `settings`:

```nix
programs.cairn = {
  enable = true;
  settings.serve.theme = "material";
  serve = {
    enable = true;
    vault = "/home/you/vault";
    # Optional. An address that other computers reach needs a token.
    listen = "100.64.0.1:4127";
    tokenFile = "/run/agenix/cairn-token";
  };
};
```

The NixOS module installs `cairn` for every user, and can run `cairn serve`
as a system service for the vault of one user. The service runs as that
user and can write only in the vault:

```nix
# In the modules of nixosSystem:
imports = [ inputs.cairn.nixosModules.default ];
programs.cairn.enable = true;
services.cairn-serve = {
  enable = true;
  user = "you";
  vault = "/home/you/vault";
  # Optional, for another computer or a phone on your network or VPN.
  listen = "0.0.0.0:4127";
  tokenFile = "/run/agenix/cairn-token";
  openFirewall = true;
};
```

The token file holds the token and nothing else. Both modules read it when
the service starts, so the token never goes into the Nix store. Give the
path as a string, so that Nix does not copy the file into the store.

A phone installs a web app only from HTTPS. To install the app on a phone,
reach the server over HTTPS, for example with `tailscale serve` or a
reverse proxy. The
[command reference](docs/command-reference.md#web-app-settings) has the
details.

## Build and test

To install the tools and run the tests, follow
[Set up the development environment](docs/development-setup.md).

## License

Cairn is free software under the GNU Affero General Public License, version
3 or later. The [LICENSE](LICENSE) file has the full text.

You may use, change, and share Cairn. If you distribute a changed version,
or let people use a changed version over a network, you must give them your
source code under the same license.
