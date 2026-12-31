{
  description = "Shiv — native Deadlock mod manager written in Blood";

  inputs = {
    blood-nix.url = "github:grisetio/blood-nix/06963999ff090ad0bbe278b5c8b381f9b06e3e0e";
    nixpkgs.follows = "blood-nix/nixpkgs";
  };

  outputs = {
    self,
    nixpkgs,
    blood-nix,
  }: let
    systems = ["x86_64-linux" "aarch64-linux" "aarch64-darwin"];
    forAllSystems = nixpkgs.lib.genAttrs systems;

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

    bandagePackage = system: let
      pkgs = nixpkgs.legacyPackages.${system};
    in
      pkgs.stdenv.mkDerivation {
        pname = "bandage";
        version = "0.2.1";
        src = pkgs.fetchurl bandageSources.${system};
        sourceRoot = ".";
        dontConfigure = true;
        dontBuild = true;
        nativeBuildInputs = nixpkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [pkgs.autoPatchelfHook];
        installPhase = ''
          install -Dm755 bandage "$out/bin/bandage"
        '';
      };

    runtimeDeps = pkgs:
      nixpkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux (with pkgs; [
        fontconfig
        freetype
        harfbuzz
        libxcb
        libxkbcommon
        wayland
        zstd
        zlib
        libarchive
        dbus.lib
        libglvnd
      ]);

    shivPackage = system: let
      pkgs = nixpkgs.legacyPackages.${system};
      testFiles = [
        "blood/kv_parser/tests/kv_parser_parity_tests.blood"
        "blood/kv_parser/tests/kv_parser_tests.blood"
        "blood/vpk_parser/vpk_parser_parity_tests.blood"
        "blood/vpk_parser/vpk_parser_tests.blood"
        "blood/source2/source2_parity_tests.blood"
        "blood/source2/source2_tests.blood"
        "blood/shiv_platform/platform_tests.blood"
        "blood/shiv_api/api_tests.blood"
        "blood/shiv_api/parity_tests.blood"
        "blood/shiv_core/tests/complock_steam_health_tests.blood"
        "blood/shiv_core/tests/config_tests.blood"
        "blood/shiv_core/tests/core_tests.blood"
        "blood/shiv_core/tests/parity_tests.blood"
        "blood/shiv_core/tests/profiles_tests.blood"
        "blood/shiv_core/tests/slots_and_shards_tests.blood"
        "blood/shiv_core/tests/vault_profiles_share_tests.blood"
        "blood/shiv_repair/tests/parity_extra_tests.blood"
        "blood/shiv_repair/tests/parity_tests.blood"
        "blood/shiv_repair/tests/repair_tests.blood"
        "blood/shiv_app/tests/cache_tests.blood"
        "blood/shiv_app/tests/core_app_tests.blood"
        "blood/shiv_app/tests/media_rpc_bridge_tests.blood"
        "blood/shiv_app/tests/parity_tests.blood"
        "blood/shiv_ui/tests/app_journey_tests.blood"
        "blood/shiv_ui/tests/catalog_ui_tests.blood"
        "blood/shiv_ui/tests/complock_parity_tests.blood"
        "blood/shiv_ui/tests/crosshair_parity_tests.blood"
        "blood/shiv_ui/tests/i18n_tests.blood"
        "blood/shiv_ui/tests/live_fixes_tests.blood"
        "blood/shiv_ui/tests/media_runtime_tests.blood"
        "blood/shiv_ui/tests/parity_invariants_tests.blood"
        "blood/shiv_ui/tests/screen_audit_tests.blood"
        "blood/shiv_ui/tests/screens_tests.blood"
        "blood/shiv_ui/tests/shell_tests.blood"
        "blood/shiv_ui/tests/ui_headless_tests.blood"
        "blood/shiv_ui/tests/worker_matrix_tests.blood"
        "blood/shiv_ui/tests/worker_tests.blood"
        "blood/shiv_tool/shiv_tool_tests.blood"
      ];
      checkPkgs = [
        "kv_parser"
        "vpk_parser"
        "source2"
        "shiv_platform"
        "shiv_api"
        "shiv_core"
        "shiv_repair"
        "shiv_app"
        "shiv_ui"
        "shiv_tool"
      ];
    in
      (blood-nix.lib.${system}.buildBloodPackage {
        pname = "shiv";
        version = "0.34.0";
        src = ./.;
        entry = "shiv_ui.main";
        release = true;
        doCheck = false;
        buildInputs = runtimeDeps pkgs;
        nativeBuildInputs = nixpkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
          pkgs.pkg-config
          pkgs.makeWrapper
        ];
        env = nixpkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          NIX_CFLAGS_COMPILE = builtins.concatStringsSep " " [
            "-isystem ${pkgs.lib.getDev pkgs.harfbuzz}/include/harfbuzz"
            "-isystem ${pkgs.lib.getDev pkgs.freetype}/include/freetype2"
            "-DUI_LINUX_HAS_SHELL=1"
            "-DUI_LINUX_HAS_TEXT=1"
            "-DUI_LINUX_HAS_GLES=1"
          ];
        };
        postInstall = nixpkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
          mkdir -p "$out/share/shiv"
          cp -r ${./blood/shiv_ui/assets} "$out/share/shiv/ui-assets"
          cp -r ${./blood/shiv_repair/assets} "$out/share/shiv/assets"
          if [ -f ${./packaging/flatpak/io.github.baxter_society.shiv.128.png} ]; then
            install -Dm644 ${./packaging/flatpak/io.github.baxter_society.shiv.128.png} \
              "$out/share/icons/hicolor/128x128/apps/io.github.baxter_society.shiv.png"
          fi
          if [ -f ${./style/svg/shiv-icon.svg} ]; then
            install -Dm644 ${./style/svg/shiv-icon.svg} \
              "$out/share/icons/hicolor/scalable/apps/io.github.baxter_society.shiv.svg"
          fi
          wrapProgram "$out/bin/shiv" \
            --prefix LD_LIBRARY_PATH : "${pkgs.lib.makeLibraryPath [pkgs.libarchive pkgs.libglvnd pkgs.wayland]}"
        '';
        meta = with pkgs.lib; {
          description = "Native Deadlock mod manager written in Blood";
          homepage = "https://github.com/baxter-society/shiv";
          license = licenses.gpl3Only;
          mainProgram = "shiv";
          platforms = platforms.linux ++ platforms.darwin;
        };
      }).overrideAttrs (_: {
        doCheck = true;
        checkInputs = [(bandagePackage system)];
        checkPhase = ''
          runHook preCheck
          ${pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
            export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath [pkgs.libarchive pkgs.libglvnd pkgs.wayland]}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
          ''}
          blood check ${pkgs.lib.escapeShellArgs checkPkgs}
          blood lint ${pkgs.lib.escapeShellArgs checkPkgs}
          export SHIV_TEST_BLOCK_HOST_OPEN=1
          blood test ${pkgs.lib.escapeShellArgs testFiles}
          mkdir -p target
          blood build shiv_tool.main -o target/shiv-tool
          ./target/shiv-tool guards . --strict
          ${bandagePackage system}/bin/bandage --fail-on warn blood --top 0
          ${bandagePackage system}/bin/bandage complexity --fail-on warn blood --top 0
          runHook postCheck
        '';
      });
  in {
    packages = forAllSystems (system: {
      default = shivPackage system;
      shiv = shivPackage system;
    });

    checks = forAllSystems (system: {
      shiv = shivPackage system;
    });

    devShells = forAllSystems (system: let
      pkgs = nixpkgs.legacyPackages.${system};
    in {
      default = blood-nix.lib.${system}.mkDevShell {
        src = ./.;
        buildInputs = runtimeDeps pkgs;
        packages =
          [(bandagePackage system)]
          ++ nixpkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
            pkgs.pkg-config
            pkgs.python3
            pkgs.just
            pkgs.libwebp
          ];
      };
    });
  };
}
