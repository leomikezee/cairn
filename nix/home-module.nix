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
  isDarwin = pkgs.stdenv.hostPlatform.isDarwin;
  toml = pkgs.formats.toml { };
  # Cairn reads `cairn/config.toml` in the config directory of the
  # platform: `~/.config` on Linux, and `~/Library/Application Support` on
  # macOS.
  configFile = "cairn/config.toml";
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

  # Starts `cairn serve`. The token goes from its file to the environment
  # variable CAIRN_TOKEN when the service starts, so it is never in the Nix
  # store and never on a command line.
  serveScript = pkgs.writeShellScript "cairn-serve" ''
    ${lib.optionalString (serve.tokenFile != null) ''
      CAIRN_TOKEN="$(< ${lib.escapeShellArg serve.tokenFile})"
      export CAIRN_TOKEN
    ''}
    exec ${lib.getExe cfg.package} ${lib.escapeShellArgs serveArgs}
  '';
in
{
  options.programs.cairn = {
    enable = lib.mkEnableOption "Cairn, a plain-text tool for GTD, a Zettelkasten, and the pomodoro technique";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "cairn.packages.\${pkgs.stdenv.hostPlatform.system}.default";
      description = "The package that provides the `cairn` command.";
    };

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
      (lib.mkIf (cfg.settings != { } && !isDarwin) {
        xdg.configFile.${configFile}.source = file;
      })
      (lib.mkIf (cfg.settings != { } && isDarwin) {
        home.file."Library/Application Support/${configFile}".source = file;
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
