{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.aurora;
  steamCfg = config.programs.steam;
in
{
  options.programs.aurora = {
    enable = lib.mkEnableOption "Aurora, a native Steam client";

    package = lib.mkOption {
      type = lib.types.package;
      description = "The unwrapped Aurora package; the module runs it inside {option}`programs.aurora.steamRun`.";
    };

    steamclient = {
      enable = lib.mkEnableOption "Aurora's steamclient DLLs for Proton games" // {
        default = true;
      };

      package64 = lib.mkOption {
        type = lib.types.nullOr lib.types.package;
        default = null;
        description = "The 64-bit steamclient DLL package.";
      };

      package32 = lib.mkOption {
        type = lib.types.nullOr lib.types.package;
        default = null;
        description = "The optional 32-bit steamclient DLL package.";
      };
    };

    steamRun = lib.mkOption {
      type = lib.types.package;
      default = if steamCfg.enable then steamCfg.package.run else steamCfg.package.run-free;
      defaultText = lib.literalExpression "if config.programs.steam.enable then config.programs.steam.package.run else config.programs.steam.package.run-free";
      description = ''
        The Steam FHS environment Aurora runs in. Proton launches through
        pressure-vessel, which NixOS can only exec inside one.

        The default reuses {option}`programs.steam.package`, so Aurora gets the
        same profile, bind mounts and environment as the official client,
        including `STEAM_EXTRA_COMPAT_TOOLS_PATHS` from
        {option}`programs.steam.extraCompatPackages`. With Steam enabled it is
        `run`, which also holds the official client Aurora starts for games
        that need it; otherwise `run-free`, which needs no unfree package.
      '';
    };

    finalPackage = lib.mkOption {
      type = lib.types.package;
      readOnly = true;
      default = pkgs.callPackage ./fhs.nix {
        aurora-unwrapped = cfg.package.override {
          steamclient64 = if cfg.steamclient.enable then cfg.steamclient.package64 else null;
          steamclient32 = if cfg.steamclient.enable then cfg.steamclient.package32 else null;
        };
        steam-run-free = cfg.steamRun;
      };
      defaultText = lib.literalMD "{option}`programs.aurora.package` wrapped with {option}`programs.aurora.steamRun`";
      description = "The wrapped Aurora that is installed.";
    };
  };

  # The system-side half of programs.steam, set the same way it does, so
  # Aurora works without the official client and agrees with it when both are
  # enabled. Games need 32-bit GL and audio; controllers need Steam's udev rules.
  config = lib.mkIf cfg.enable {
    hardware.graphics = {
      enable = true;
      enable32Bit = true;
    };
    hardware.steam-hardware.enable = true;
    services.pulseaudio.support32Bit = config.services.pulseaudio.enable;
    services.pipewire.alsa.support32Bit = config.services.pipewire.alsa.enable;

    environment.systemPackages = [ cfg.finalPackage ];
  };
}
