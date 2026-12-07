# Installs the `cairn` command for one user, writes the config file of
# Cairn from `programs.cairn.settings`, and can run `cairn serve` as a
# service of the user. `docs/command-reference.md` lists the settings. Cairn
# reports a setting that it does not know as an error.
self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.cairn;
  serve = cfg.serve;
  common = import ./common.nix self { inherit lib pkgs; };
  isDarwin = pkgs.stdenv.hostPlatform.isDarwin;
  toml = pkgs.formats.toml { };
  # Cairn reads `cairn/config.toml` in the config directory of the
  # platform: `~/.config` on Linux, and `~/Library/Application Support` on
  # macOS.
  configDir = if isDarwin then "Library/Application Support" else config.xdg.configHome;
  file = toml.generate "cairn-config.toml" cfg.settings;

  # The arguments of `cairn serve`. Without them, the vault and the address
  # come from the config file.
  serveArgs =
    lib.optionals (serve.vault != null) [
      "--vault"
      serve.vault
    ]
    ++ [ "serve" ]
    ++ lib.optionals (serve.listen != null) [
      "--listen"
      serve.listen
    ];

  serveScript = common.serveScript {
    inherit (cfg) package;
    args = serveArgs;
    tokenFile = lib.mapNullable lib.escapeShellArg serve.tokenFile;
  };
in
{
  options.programs.cairn = {
    enable = lib.mkEnableOption "Cairn, a plain-text tool for GTD, a Zettelkasten, and the pomodoro technique";

    package = common.packageOption;

    settings = lib.mkOption {
      inherit (toml) type;
      default = { };
      example = lib.literalExpression ''
        {
          vault = "/home/you/vault";
          tui = {
            preview_command = "bat --color=always --style=plain --paging=never";
            theme.preset = "catppuccin-mocha";
          };
          pomo = {
            work = 50;
            on_finish = "notify-send Cairn";
          };
          serve = {
            theme = "material";
            mode = "auto";
          };
        }
      '';
      description = ''
        The settings of `config.toml`. Without settings, the module writes
        no config file, and `cairn init` can write one. With settings, the
        file is in the Nix store and cannot be written, so set the vault
        here instead of with `cairn init`. The Nix store is readable by
        every user, so put the token of `cairn serve` in
        `serve.tokenFile`, not in `serve.token` of these settings.
      '';
    };

    serve = {
      enable = lib.mkEnableOption "`cairn serve`, the web app of Cairn, as a service of this user: a systemd user service on Linux and a launchd agent on macOS";

      vault = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "/home/you/vault";
        description = "The vault folder. Without it, the vault comes from `vault` in the config file.";
      };

      listen = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "100.64.0.1:4127";
        description = ''
          The IP address and the port. Without it, the address comes from
          `listen` in the `[serve]` table of the config file, which is
          `127.0.0.1:4127` by default. An address that other computers can
          reach needs a token.
        '';
      };

      tokenFile = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "/run/agenix/cairn-token";
        description = ''
          A file that holds the token and nothing else. The service reads it
          when it starts, so the token stays out of the Nix store. The token
          overrides `token` in the config file. Give a path as a string, so
          that Nix does not copy the file into the store.
        '';
      };
    };
  };

  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      { home.packages = [ cfg.package ]; }
      (lib.mkIf (cfg.settings != { }) {
        home.file."${configDir}/cairn/config.toml".source = file;
      })
      (lib.mkIf (serve.enable && !isDarwin) {
        systemd.user.services.cairn-serve = {
          Unit = {
            Description = "Cairn web app (cairn serve)";
            After = [ "network.target" ];
          };
          Service = {
            ExecStart = "${serveScript}";
            Restart = "on-failure";
            RestartSec = 5;
          };
          Install.WantedBy = [ "default.target" ];
        };
      })
      (lib.mkIf (serve.enable && isDarwin) {
        launchd.agents.cairn-serve = {
          enable = true;
          config = {
            ProgramArguments = [ "${serveScript}" ];
            RunAtLoad = true;
            KeepAlive = true;
            StandardOutPath = "${config.home.homeDirectory}/Library/Logs/cairn-serve.log";
            StandardErrorPath = "${config.home.homeDirectory}/Library/Logs/cairn-serve.log";
          };
        };
      })
    ]
  );
}
