{
  description = "Cairn: plain-text GTD, Zettelkasten, and pomodoro";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      forEachPkgs = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      cargoToml = lib.importTOML ./Cargo.toml;

      # The `cairn` command. Only the files that the build reads are in the
      # source, so a change to the documents does not build it again.
      cairnFor =
        pkgs:
        pkgs.rustPlatform.buildRustPackage {
          pname = "cairn";
          inherit (cargoToml.workspace.package) version;
          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./crates
              # `cairn skill` prints this file, and the build embeds it.
              ./skills
              # The web app embeds these icons for the PWA.
              ./icons/icon_128.png
              ./icons/icon_256.png
              ./icons/icon_512.png
            ];
          };
          cargoLock.lockFile = ./Cargo.lock;
          # The build script of cairn-serve bundles the web UI with esbuild.
          nativeBuildInputs = [ pkgs.esbuild ];
          meta = {
            description = "Plain-text GTD, Zettelkasten, and pomodoro";
            license = lib.licenses.agpl3Plus;
            mainProgram = "cairn";
            platforms = systems;
          };
        };
    in
    {
      packages = forEachPkgs (pkgs: {
        cairn = cairnFor pkgs;
        default = self.packages.${pkgs.stdenv.hostPlatform.system}.cairn;
      });

      overlays.default = final: _prev: { cairn = cairnFor final; };

      nixosModules = {
        cairn = import ./nix/nixos-module.nix self;
        default = self.nixosModules.cairn;
      };

      homeModules = {
        cairn = import ./nix/home-module.nix self;
        default = self.homeModules.cairn;
      };
      # The older name of the output, which some configurations still use.
      homeManagerModules = self.homeModules;

      devShells = forEachPkgs (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            rustc
            clippy
            rustfmt
            rust-analyzer
            git
            # The web UI: esbuild bundles it, and tsc checks its types.
            esbuild
            typescript
          ];
          RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
        };
      });

      formatter = forEachPkgs (pkgs: pkgs.nixfmt);
    };
}
