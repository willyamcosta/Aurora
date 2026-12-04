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
  withoutSteamclient = evalSystem { programs.aurora.steamclient.enable = false; };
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
  installed = config: config.programs.aurora.finalPackage.passthru.unwrapped;
in
{
  steamclient64-bundle =
    pkgs.runCommand "aurora-steamclient64-bundle-check"
      {
        nativeBuildInputs = [
          pkgs.file
          pkgs.binutils
        ];
      }
      ''
        dll=${self.packages.${system}.aurora-unwrapped}/libexec/aurora/steamclient64.dll
        test -f "$dll"
        test "$(readlink -f "$dll")" = ${self.packages.${system}.steamclient64}/lib/steamclient64.dll
        file -Lb "$dll" | grep -q 'PE32+ executable.*(DLL)'
        objdump -p "$dll" | grep -q ' CreateInterface$'
        objdump -p "$dll" | grep -q ' Steam_BGetCallback$'
        objdump -p "$dll" | grep -q ' Steam_GetAPICallResult$'
        test "$(objdump -p "$dll" | awk '/\[Ordinal\/Name Pointer\] Table/ { table = 1; next } table && /^\t\[/ { count++ } END { print count }')" = 41
        touch $out
      '';

  # Evaluates the module both ways and checks Aurora is wrapped with that
  # system's Steam environment, without building Aurora itself.
  module-eval =
    assert standalone.hardware.graphics.enable32Bit;
    assert lib.elem standalone.programs.aurora.finalPackage standalone.environment.systemPackages;
    assert standalone.programs.aurora.steamRun == standalone.programs.steam.package.run-free;
    assert (installed standalone).steamclient64 == self.packages.${system}.steamclient64;
    assert (installed standalone).steamclient32 == null;
    assert (installed withoutSteamclient).steamclient64 == null;
    assert (installed withoutSteamclient).steamclient32 == null;
    assert withSteam.programs.aurora.steamRun == withSteam.programs.steam.package.run;
    pkgs.writeText "aurora-module-eval" ''
      ${builtins.unsafeDiscardStringContext (wrapperOf standalone)}
      ${builtins.unsafeDiscardStringContext (wrapperOf withSteam)}
    '';
}
