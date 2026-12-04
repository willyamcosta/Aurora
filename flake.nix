{
  description = "Aurora, a native Steam client written in Rust";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      systems = [ "x86_64-linux" ];
      forAllSystems = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      cargoToml = lib.importTOML ./Cargo.toml;
      version = cargoToml.workspace.package.version;
      src = import ./packaging/nix/source.nix { inherit lib; };
      auroraPackages =
        pkgs:
        let
          steamclientFor =
            cross: target: dllName:
            cross.callPackage ./packaging/nix/steamclient.nix {
              inherit
                src
                version
                target
                dllName
                ;
              cargoLockFile = ./Cargo.lock;
            };
          steamclient64 =
            steamclientFor pkgs.pkgsCross.mingw-msvcrt-x86_64 "x86_64-pc-windows-gnu"
              "steamclient64";
          aurora-unwrapped = pkgs.callPackage ./packaging/nix/package.nix {
            inherit src version;
            cargoLockFile = ./Cargo.lock;
            inherit steamclient64;
          };
        in
        {
          inherit aurora-unwrapped steamclient64;
          aurora = pkgs.callPackage ./packaging/nix/fhs.nix { inherit aurora-unwrapped; };
        };
    in
    {
      overlays.default = final: _prev: auroraPackages final;

      packages = forAllSystems (
        pkgs:
        let
          built = auroraPackages pkgs;
        in
        built // { default = built.aurora; }
      );

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = lib.getExe self.packages.${pkgs.stdenv.hostPlatform.system}.aurora;
          meta.description = "Run Aurora inside a Steam FHS environment";
        };
      });

      nixosModules.default =
        { pkgs, ... }:
        {
          imports = [ ./packaging/nix/module.nix ];
          programs.aurora.package =
            lib.mkDefault
              self.packages.${pkgs.stdenv.hostPlatform.system}.aurora-unwrapped;
          programs.aurora.steamclient.package64 =
            lib.mkDefault
              self.packages.${pkgs.stdenv.hostPlatform.system}.steamclient64;
        };

      checks = forAllSystems (pkgs: import ./packaging/nix/checks.nix { inherit pkgs self nixpkgs; });

      devShells = forAllSystems (
        pkgs:
        let
          unwrapped = self.packages.${pkgs.stdenv.hostPlatform.system}.aurora-unwrapped;
        in
        {
          default = pkgs.mkShell {
            inputsFrom = [ unwrapped ];
            packages = [
              pkgs.rust-analyzer
              pkgs.clippy
              pkgs.rustfmt
            ];
            LD_LIBRARY_PATH = lib.makeLibraryPath (
              unwrapped.buildInputs ++ unwrapped.passthru.runtimeLibs ++ [ pkgs.sdl3 ]
            );
          };
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
