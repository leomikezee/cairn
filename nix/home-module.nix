# Installs the `cairn` command for one user, and writes the config file of
# Cairn from `programs.cairn.settings`. `docs/command-reference.md` lists
# the settings. Cairn reports a setting that it does not know as an error.
self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.cairn;
  toml = pkgs.formats.toml { };
  # Cairn reads `cairn/config.toml` in the config directory of the
  # platform: `~/.config` on Linux, and `~/Library/Application Support` on
  # macOS.
  configFile = "cairn/config.toml";
  file = toml.generate "cairn-config.toml" cfg.settings;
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
        }
      '';
      description = ''
        The settings of `config.toml`. Without settings, the module writes
        no config file, and `cairn init` can write one. With settings, the
        file is in the Nix store and cannot be written, so set the vault
        here instead of with `cairn init`.
      '';
    };
  };

  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      { home.packages = [ cfg.package ]; }
      (lib.mkIf (cfg.settings != { } && !pkgs.stdenv.hostPlatform.isDarwin) {
        xdg.configFile.${configFile}.source = file;
      })
      (lib.mkIf (cfg.settings != { } && pkgs.stdenv.hostPlatform.isDarwin) {
        home.file."Library/Application Support/${configFile}".source = file;
      })
    ]
  );
}
