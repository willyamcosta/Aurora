{
  lib,
  rustPlatform,
  src,
  # A path in the flake, not inside src: reading src at eval time would need it
  # built first.
  cargoLockFile,
  version,
  pkg-config,
  cmake,
  protobuf,
  makeWrapper,
  copyDesktopItems,
  makeDesktopItem,
  openssl,
  dbus,
  udev,
  gtk3,
  xdotool,
  libayatana-appindicator,
  libxkbcommon,
  wayland,
  libGL,
  vulkan-loader,
  libx11,
  libxcursor,
  libxi,
  libxrandr,
  libpulseaudio,
  webkitgtk_4_1,
  glib,
  sdl3,
  ffmpeg-headless,
  steamclient64 ? null,
  steamclient32 ? null,
}:
let
  # Loaded with dlopen (winit, glow, cpal, and aurora-html-helper's GTK
  # WebKit), so linking alone doesn't find them.
  runtimeLibs = [
    libxkbcommon
    wayland
    libGL
    vulkan-loader
    libx11
    libxcursor
    libxi
    libxrandr
    libpulseaudio
    glib
    gtk3
    webkitgtk_4_1
  ];
in
rustPlatform.buildRustPackage {
  pname = "aurora";
  inherit version src;

  cargoLock.lockFile = cargoLockFile;

  env = {
    CARGO_PROFILE_RELEASE_LTO = "off";
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16";
  };

  cargoBuildFlags = [
    "-p"
    "aurora"
    "-p"
    "steamhost"
    "-p"
    "vk_overlay"
    "-p"
    "html_shim"
    "-p"
    "html_helper"
  ];

  nativeBuildInputs = [
    pkg-config
    cmake
    protobuf
    makeWrapper
    copyDesktopItems
  ];
  buildInputs = [
    openssl
    dbus
    udev
    gtk3
    xdotool
    libayatana-appindicator
    libxkbcommon
    wayland
  ];

  # Upstream's test suites hit the network and the GPU; CI runs them instead.
  doCheck = false;

  # aurora finds steamhost, the overlay layer, the html shim and libSDL3 beside
  # its own (symlink-resolved) executable, so they share one directory.
  postInstall = ''
    appdir=$out/libexec/aurora
    mkdir -p $appdir
    mv $out/bin/* $appdir/
    mv $out/lib/*.so $appdir/
    rmdir $out/lib
    ln -s ${sdl3}/lib/libSDL3.so.0 $appdir/libSDL3.so.0
    ${lib.optionalString (
      steamclient64 != null
    ) "ln -s ${steamclient64}/lib/steamclient64.dll $appdir/steamclient64.dll"}
    ${lib.optionalString (
      steamclient32 != null
    ) "ln -s ${steamclient32}/lib/steamclient32.dll $appdir/steamclient32.dll"}

    makeWrapper $appdir/aurora $out/bin/aurora \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs} \
      --set-default STEAMINRUST_FFMPEG ${lib.getExe ffmpeg-headless}

    install -Dm644 assets/icon-256.png $out/share/icons/hicolor/256x256/apps/aurora.png
  '';

  desktopItems = [
    (makeDesktopItem {
      name = "aurora";
      desktopName = "Aurora";
      genericName = "Steam client";
      comment = "Unofficial native Steam client written in Rust";
      exec = "aurora";
      icon = "aurora";
      categories = [ "Game" ];
      startupWMClass = "SteamInRust";
    })
  ];

  passthru = {
    inherit runtimeLibs steamclient64 steamclient32;
  };

  meta = {
    description = "Fast, lightweight native Steam client written in Rust";
    homepage = "https://github.com/mollie2999/Aurora";
    license = lib.licenses.mit;
    mainProgram = "aurora";
    platforms = [ "x86_64-linux" ];
  };
}
