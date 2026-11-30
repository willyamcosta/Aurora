{
  pkgs,
  self,
  nixpkgs,
}:
let
  inherit (pkgs) lib;
  system = pkgs.stdenv.hostPlatform.system;
  evalSystem =
    extraModule:
    (nixpkgs.lib.nixosSystem {
      inherit system;
      modules = [
        self.nixosModules.default
        {
          boot.isContainer = true;
          system.stateVersion = "25.11";
          programs.aurora.enable = true;
        }
        extraModule
      ];
    }).config;
  standalone = evalSystem { };
  # Only the official client is unfree; Aurora alone must evaluate without it.
  withSteam = evalSystem {
    nixpkgs.config.allowUnfreePredicate =
      pkg:
      lib.elem (lib.getName pkg) [
        "steam"
        "steam-unwrapped"
        "steam-run"
      ];
    programs.steam = {
      enable = true;
      extraCompatPackages = [ pkgs.proton-ge-bin ];
    };
  };
  wrapperOf = config: lib.getExe config.programs.aurora.finalPackage;
in
{
  # Evaluates the module both ways and checks Aurora is wrapped with that
  # system's Steam environment, without building Aurora itself.
  module-eval =
    assert standalone.hardware.graphics.enable32Bit;
    assert lib.elem standalone.programs.aurora.finalPackage standalone.environment.systemPackages;
    assert standalone.programs.aurora.steamRun == standalone.programs.steam.package.run-free;
    assert withSteam.programs.aurora.steamRun == withSteam.programs.steam.package.run;
    pkgs.writeText "aurora-module-eval" ''
      ${builtins.unsafeDiscardStringContext (wrapperOf standalone)}
      ${builtins.unsafeDiscardStringContext (wrapperOf withSteam)}
    '';
}
