{ pkgs, lib, inputs, ... }:
let
  isLinux = pkgs.stdenv.hostPlatform.isLinux;
  system = pkgs.stdenv.hostPlatform.system;
  bloodPkg = inputs.blood-nix.packages.${system}.blood;
  bloodLld = bloodPkg.lld;
  bloodUi = inputs.blood-nix.packages.${system}.blood-ui;

  uiLibs = lib.optionals isLinux [
    bloodUi
    pkgs.fontconfig
    pkgs.freetype
    pkgs.harfbuzz
    pkgs.libxcb
    pkgs.libxkbcommon
    pkgs.wayland
    pkgs.zstd
    pkgs.zlib
    pkgs.libarchive
    pkgs.dbus
    pkgs.vulkan-loader
  ];

  uiRuntimePath = lib.makeLibraryPath (map lib.getLib uiLibs);
  uiLdFlags = lib.concatMapStringsSep " " (p: "-L${lib.getLib p}/lib") uiLibs;
  uiCFlags =
    lib.concatStringsSep " " (
      [
        "-isystem ${lib.getDev pkgs.harfbuzz}/include/harfbuzz"
        "-isystem ${lib.getDev pkgs.freetype}/include/freetype2"
        "-DUI_LINUX_HAS_SHELL=1"
        "-DUI_LINUX_HAS_TEXT=1"
        "-DUI_LINUX_HAS_WGPU=1"
      ]
      ++ map (p: "-isystem ${lib.getDev p}/include") uiLibs
    );
  uiPkgConfigPath =
    lib.concatStringsSep ":" (
      map (p: "${lib.getDev p}/lib/pkgconfig") uiLibs
      ++ [ "${lib.getDev pkgs.zlib}/share/pkgconfig" ]
    );
in
{
  cachix.pull = [
    "devenv"
    "nix-community"
    "baxter-society"
  ];

  packages =
    [
      bloodPkg
      bloodLld
      pkgs.git
      pkgs.just
      pkgs.python3
    ]
    ++ lib.optionals isLinux [
      pkgs.clang
      pkgs.pkg-config
      pkgs.libwebp
      pkgs.vulkan-tools
    ];

  env = {
    BLOOD_NIX_SKILL = "${bloodPkg.skill}";
  } // lib.optionalAttrs isLinux {
    INCLUDE = "${lib.getDev bloodUi}/include";
    PKG_CONFIG_PATH = uiPkgConfigPath;
    NIX_CFLAGS_COMPILE = uiCFlags;
    NIX_LDFLAGS = uiLdFlags;
    LD_LIBRARY_PATH = uiRuntimePath;
  };

  enterShell = ''
    echo "shiv $(blood --version)"
    echo "just ci                         — check, lint, test, guards"
    echo "just build                      — build target/shiv (release)"
    echo "just run                        — launch the app (release)"
    echo "just diff-parity                — Rust v0.34.0 vs Blood oracle"
  '';

  enterTest = ''
    blood --version
    just check
    just guards
  '';
}
