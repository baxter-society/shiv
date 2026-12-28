{ pkgs, lib, inputs, ... }:
let
  isLinux = pkgs.stdenv.hostPlatform.isLinux;
  system = pkgs.stdenv.hostPlatform.system;
  bloodPkg = inputs.blood-nix.packages.${system}.blood;
  bloodLld = bloodPkg.lld;
  bandageSources = {
    "x86_64-linux" = {
      url = "https://github.com/anveld-dev/bandage/releases/download/v0.2.1/bandage-linux-x86_64.tar.gz";
      sha256 = "92348da06fc14528dc875fb6c1228c603b8c05235d4ddd63274ee32e7fdd3328";
    };
    "aarch64-linux" = {
      url = "https://github.com/anveld-dev/bandage/releases/download/v0.2.1/bandage-linux-arm64.tar.gz";
      sha256 = "8c58f475f627d9fd1dbd0720f78f66e6ee039dd6f205b873315d575fa8cd68ce";
    };
    "aarch64-darwin" = {
      url = "https://github.com/anveld-dev/bandage/releases/download/v0.2.1/bandage-macos-arm64.tar.gz";
      sha256 = "e1488acb1da2da1181a6c737e68321811309519941bcfb06bb6e88bc0c05d2c8";
    };
  };
  bandagePkg = pkgs.stdenv.mkDerivation {
    pname = "bandage";
    version = "0.2.1";
    src = pkgs.fetchurl bandageSources.${system};
    sourceRoot = ".";
    dontConfigure = true;
    dontBuild = true;
    nativeBuildInputs = lib.optionals isLinux [ pkgs.autoPatchelfHook ];
    installPhase = ''
      install -Dm755 bandage "$out/bin/bandage"
    '';
  };

  uiLibs = lib.optionals isLinux [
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
    pkgs.libglvnd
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
        "-DUI_LINUX_HAS_GLES=1"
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
      bandagePkg
      pkgs.git
      pkgs.just
      pkgs.python3
    ]
    ++ lib.optionals isLinux [
      pkgs.clang
      pkgs.pkg-config
      pkgs.libwebp
    ];

  env = {
    BLOOD_NIX_SKILL = "${bloodPkg.skill}";
  } // lib.optionalAttrs isLinux {
    PKG_CONFIG_PATH = uiPkgConfigPath;
    NIX_CFLAGS_COMPILE = uiCFlags;
    NIX_LDFLAGS = uiLdFlags;
    LD_LIBRARY_PATH = uiRuntimePath;
  };

  enterShell = ''
    echo "shiv $(blood --version)"
    echo "just ci                         — check, lint, test, guards, bandage"
    echo "just install-hooks              — enable .githooks (pre-commit / pre-push)"
    echo "just build                      — build target/shiv (release)"
    echo "just run                        — launch the app (release)"
    echo "just diff-parity                — Rust v0.34.0 vs Blood oracle"
  '';

  enterTest = ''
    blood --version
    just check
    just guards
    just bandage
  '';
}
