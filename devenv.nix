{ pkgs, config, ... }:

let
  espToolchainVersion = "1.100.0.0";
  bitterVariableFont = ./assets/fonts/Bitter-wght.ttf;
  bitterBlackSubset =
    pkgs.runCommand "energy-display-bitter-black.ttf"
      {
        nativeBuildInputs = [ pkgs.python3Packages.fonttools ];
      }
      ''
        fonttools varLib.instancer "${bitterVariableFont}" \
          wght=900 \
          --static \
          --update-name-table \
          --output "$TMPDIR/Bitter-Black.ttf"
        pyftsubset "$TMPDIR/Bitter-Black.ttf" \
          --output-file="$out" \
          --unicodes=U+0020-007E,U+00B0,U+2191,U+2193 \
          --no-ignore-missing-unicodes \
          '--name-IDs=*' \
          --name-legacy \
          '--name-languages=*'
      '';
  materialDesignIconsFont = "${pkgs.material-design-icons}/share/fonts/truetype/materialdesignicons-webfont.ttf";
  materialDesignIconsSubset =
    pkgs.runCommand "energy-display-material-design-icons.ttf"
      {
        nativeBuildInputs = [ pkgs.python3Packages.fonttools ];
      }
      ''
        pyftsubset "${materialDesignIconsFont}" \
          --output-file="$out" \
          --unicodes=U+F09A0,U+F139D,U+F140B,U+F1A74,U+F1AAF \
          --no-ignore-missing-unicodes
      '';
  overviewBoldSubset =
    pkgs.runCommand "energy-display-overview-bold.ttf"
      {
        nativeBuildInputs = [ pkgs.python3Packages.fonttools ];
      }
      ''
        pyftsubset "${pkgs.dejavu_fonts}/share/fonts/truetype/DejaVuSans-Bold.ttf" \
          --output-file="$out" \
          --unicodes=U+0020-007E,U+00B0,U+2191,U+2193 \
          --no-ignore-missing-unicodes \
          '--name-IDs=*' \
          --name-legacy \
          '--name-languages=*'
      '';
in
{
  packages = with pkgs; [
    SDL2
    cmake
    dbus
    espflash
    espup
    git
    gtk4
    libadwaita
    libdrm
    libgbm
    libva
    libxkbcommon
    llvmPackages.clang
    iproute2
    iptables
    just
    material-design-icons
    nasm
    pkg-config
    python3
    rustup
    vulkan-loader
    wayland
  ];

  # Keep all mutable Rust/ESP tooling inside devenv's ignored project state.
  env.WIFI_SSID = config.secretspec.secrets.WIFI_SSID;
  env.WIFI_PASSWORD = config.secretspec.secrets.WIFI_PASSWORD;
  env.MQTT_PASSWORD = config.secretspec.secrets.MQTT_PASSWORD;

  env.RUSTUP_HOME = config.env.DEVENV_STATE + "/rustup";
  env.RUSTUP_TOOLCHAIN = "esp";
  env.CARGO_HOME = config.env.DEVENV_STATE + "/cargo";
  env.ESPUP_EXPORT_FILE = config.env.DEVENV_STATE + "/export-esp.sh";
  env.ESPUP_TOOLCHAIN_VERSION = espToolchainVersion;
  env.BITTER_BLACK_FONT = bitterBlackSubset;
  env.OVERVIEW_BOLD_FONT = overviewBoldSubset;
  env.MATERIAL_DESIGN_ICONS_FONT = materialDesignIconsSubset;
  env."BINDGEN_EXTRA_CLANG_ARGS_${
    builtins.replaceStrings [ "-" ] [ "_" ] pkgs.stdenv.hostPlatform.config
  }" =
    "--target=${pkgs.stdenv.hostPlatform.config} -isystem ${pkgs.glibc.dev}/include";
  env.LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [
    pkgs.SDL2
    pkgs.stdenv.cc.cc.lib
    pkgs.vulkan-loader
    pkgs.zlib
  ];

  enterShell = ''
    mkdir -p "$DEVENV_STATE" "$DEVENV_STATE/home"
    if [ ! -f "$ESPUP_EXPORT_FILE" ] || ! HOME="$DEVENV_STATE/home" rustup run esp rustc --version 2>/dev/null | grep --fixed-strings --quiet "($ESPUP_TOOLCHAIN_VERSION)"; then
      HOME="$DEVENV_STATE/home" espup install \
        --targets esp32s3 \
        --toolchain-version "$ESPUP_TOOLCHAIN_VERSION" \
        --export-file "$ESPUP_EXPORT_FILE"
    fi
    . "$ESPUP_EXPORT_FILE"
    echo "Energy Display ESP32-S3 environment"
    echo "  validate: just validate"
    echo "  build:    just build"
    echo "  flash:    just flash"
    echo "  monitor:  just monitor"
    echo "  simulate: just sim"
  '';
}
