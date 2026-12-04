{
  lib,
  rustPlatform,
  src,
  cargoLockFile,
  version,
  target,
  dllName,
}:
rustPlatform.buildRustPackage {
  pname = dllName;
  inherit version src;

  cargoLock.lockFile = cargoLockFile;
  cargoBuildFlags = [
    "-p"
    "steamclient"
    "--target"
    target
  ];
  cargoTestFlags = [
    "-p"
    "steamclient"
    "--target"
    target
  ];
  doCheck = false;

  installPhase = ''
    runHook preInstall
    install -Dm644 target/${target}/release/steamclient.dll $out/lib/${dllName}.dll
    runHook postInstall
  '';

  meta = {
    description = "Aurora steamclient for ${target}";
    license = lib.licenses.mit;
    platforms = lib.platforms.windows;
  };
}
