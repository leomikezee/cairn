# Installs the `cairn` command for every user of a NixOS system. The config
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

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
  };
}
