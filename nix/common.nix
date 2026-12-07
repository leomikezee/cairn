# The parts that the NixOS module and the Home Manager module share.
self:
{ lib, pkgs }:
{
  # The option for the package with the `cairn` command.
  packageOption = lib.mkOption {
    type = lib.types.package;
    default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
    defaultText = lib.literalExpression "cairn.packages.\${pkgs.stdenv.hostPlatform.system}.default";
    description = "The package that provides the `cairn` command.";
  };

  # The script that starts `cairn serve` with the arguments `args`.
  # `tokenFile` is the file with the token as a word of the shell, or null.
  # The token goes from the file to the environment variable CAIRN_TOKEN
  # when the service starts, so it is never in the Nix store and never on a
  # command line.
  serveScript =
    {
      package,
      args,
      tokenFile,
    }:
    pkgs.writeShellScript "cairn-serve" ''
      ${lib.optionalString (tokenFile != null) ''
        CAIRN_TOKEN="$(< ${tokenFile})"
        export CAIRN_TOKEN
      ''}
      exec ${lib.getExe package} ${lib.escapeShellArgs args}
    '';
}
