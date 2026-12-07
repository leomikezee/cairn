# Installs the `cairn` command for every user of a NixOS system, and can run
# `cairn serve` as a system service for the vault of one user. The config
# file of Cairn belongs to each user, so the Home Manager module in
# `home-module.nix` is the one that writes it.
self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.cairn;
  serve = config.services.cairn-serve;

  # The port at the end of the address, such as 4127 in 127.0.0.1:4127 or
  # in [::]:4127.
  port = lib.toInt (lib.last (lib.splitString ":" serve.listen));

  # Starts `cairn serve`. systemd copies the token file to a place that only
  # the service can read, so the file can belong to root, as a secret of
  # agenix or sops-nix does. The token goes to the environment variable
  # CAIRN_TOKEN, so it is never in the Nix store and never on a command line.
  serveScript = pkgs.writeShellScript "cairn-serve" ''
    ${lib.optionalString (serve.tokenFile != null) ''
      CAIRN_TOKEN="$(< "$CREDENTIALS_DIRECTORY/token")"
      export CAIRN_TOKEN
    ''}
    exec ${lib.getExe serve.package} --vault ${lib.escapeShellArg serve.vault} serve --listen ${lib.escapeShellArg serve.listen}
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
  };

  options.services.cairn-serve = {
    enable = lib.mkEnableOption "`cairn serve`, the web app of Cairn, as a system service";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "cairn.packages.\${pkgs.stdenv.hostPlatform.system}.default";
      description = "The package that provides the `cairn` command.";
    };

    user = lib.mkOption {
      type = lib.types.str;
      example = "you";
      description = ''
        The user that owns the vault. The service runs as this user, so the
        files that it writes belong to the user, and it reads the config file
        of Cairn of the user for the theme and the mode.
      '';
    };

    vault = lib.mkOption {
      type = lib.types.str;
      example = "/home/you/vault";
      description = "The vault folder. The service can write only in this folder.";
    };

    listen = lib.mkOption {
      type = lib.types.str;
      default = "127.0.0.1:4127";
      example = "100.64.0.1:4127";
      description = ''
        The IP address and the port. An address that other computers can
        reach needs a token, from `tokenFile` or from the config file of the
        user.
      '';
    };

    tokenFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/run/agenix/cairn-token";
      description = ''
        A file that holds the token and nothing else. The file can belong to
        root. The token overrides `token` in the config file of the user.
        Give a path as a string, so that Nix does not copy the file into the
        store.
      '';
    };

    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Opens the port of `listen` in the firewall.";
    };
  };

  config = lib.mkMerge [
    (lib.mkIf cfg.enable {
      environment.systemPackages = [ cfg.package ];
    })
    (lib.mkIf serve.enable {
      networking.firewall.allowedTCPPorts = lib.mkIf serve.openFirewall [ port ];

      systemd.services.cairn-serve = {
        description = "Cairn web app (cairn serve)";
        wantedBy = [ "multi-user.target" ];
        after = [ "network.target" ];
        serviceConfig = {
          ExecStart = "${serveScript}";
          User = serve.user;
          Restart = "on-failure";
          RestartSec = 5;
          LoadCredential = lib.mkIf (serve.tokenFile != null) [ "token:${serve.tokenFile}" ];

          # The service reads the config file in the home folder of the user
          # and writes only in the vault.
          ProtectSystem = "strict";
          ProtectHome = "read-only";
          ReadWritePaths = [ serve.vault ];
          PrivateTmp = true;
          NoNewPrivileges = true;
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictSUIDSGID = true;
          LockPersonality = true;
        };
      };
    })
  ];
}
