{
  lib,
  runCommand,
  makeWrapper,
  # The NixOS module passes `programs.steam.package.run`: it shares that Steam's
  # profile, bind mounts and environment, so Aurora's headless host and Proton
  # see the same ~/.steam the official client uses.
  steam-run-free,
  aurora-unwrapped,
}:
# Proton launches go through Steam Linux Runtime's pressure-vessel, a generic
# glibc binary that NixOS can't exec outside an FHS environment. nixpkgs'
# steam-run binds NixOS paths such as /etc/zoneinfo, so this is for NixOS.
runCommand
  ("aurora" + lib.optionalString (aurora-unwrapped ? version) "-${aurora-unwrapped.version}")
  {
    nativeBuildInputs = [ makeWrapper ];
    inherit (aurora-unwrapped) meta;
    passthru.unwrapped = aurora-unwrapped;
  }
  ''
    makeWrapper ${lib.getExe steam-run-free} $out/bin/aurora \
      --add-flags ${lib.getExe aurora-unwrapped}
    ln -s ${aurora-unwrapped}/share $out/share
  ''
