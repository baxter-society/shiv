{ pkgs ? import <nixpkgs> {} }:

let
  llvm = pkgs.llvmPackages_latest;
  dlopenLibs = pkgs.lib.makeLibraryPath [
    pkgs.vulkan-loader
    pkgs.wayland
    pkgs.libxkbcommon
    pkgs.fontconfig
    pkgs.stdenv.cc.cc.lib
    pkgs.x264
    pkgs.libopus
    pkgs.alsa-lib
  ];
in
pkgs.mkShell {
  name = "shiv-fframes-showcase";

  buildInputs = [
    pkgs.ffmpeg.dev
    pkgs.ffmpeg
    pkgs.x264.dev
    pkgs.x264
    pkgs.libopus
    pkgs.libopus.dev
    pkgs.alsa-lib
    pkgs.alsa-lib.dev
    llvm.libclang
    pkgs.stdenv.cc.cc.lib
    pkgs.vulkan-loader
    pkgs.wayland
    pkgs.libxkbcommon
    pkgs.fontconfig
  ];

  nativeBuildInputs = [
    pkgs.ninja
    pkgs.pkg-config
    pkgs.yasm
    pkgs.nasm
    llvm.clang
    pkgs.cmake
    pkgs.git
    pkgs.perl
  ];

  LIBCLANG_PATH = "${llvm.libclang.lib}/lib";
  LD_LIBRARY_PATH = dlopenLibs;
  FFMPEG_FORCE_BUILD = "1";
}
