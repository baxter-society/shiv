{
  description = "Shiv — native Deadlock mod manager written in Blood";

  inputs = {
    blood-nix.url = "github:grisetio/blood-nix/40f6e6e652f96ac43daf1692b8e2359e31df7a5c";
    nixpkgs.follows = "blood-nix/nixpkgs";
  };

  outputs = {
    self,
    nixpkgs,
    blood-nix,
  }: let
    systems = ["x86_64-linux" "aarch64-linux" "aarch64-darwin"];
    forAllSystems = nixpkgs.lib.genAttrs systems;

    runtimeDeps = pkgs:
      nixpkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux (with pkgs; [
        blood-nix.packages.${pkgs.stdenv.hostPlatform.system}.blood-ui
        zstd
        zlib
        libarchive
        dbus.lib
        vulkan-loader
      ]);

    shivPackage = system: let
      pkgs = nixpkgs.legacyPackages.${system};
    in
      blood-nix.lib.${system}.buildBloodPackage {
        pname = "shiv";
        version = "0.1.0";
        src = ./.;
        entry = "shiv_ui.main";
        release = true;
        extraTestFlags = [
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
        buildInputs = runtimeDeps pkgs;
        nativeBuildInputs = nixpkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
          pkgs.pkg-config
        ];
        postInstall = nixpkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
          if [ -f ${./packaging/flatpak/io.github.baxter_society.shiv.128.png} ]; then
            install -Dm644 ${./packaging/flatpak/io.github.baxter_society.shiv.128.png} \
              "$out/share/icons/hicolor/128x128/apps/io.github.baxter_society.shiv.png"
          fi
        '';
        meta = with pkgs.lib; {
          description = "Native Deadlock mod manager written in Blood";
          homepage = "https://github.com/baxter-society/shiv";
          license = licenses.gpl3Only;
          mainProgram = "shiv";
          platforms = platforms.linux ++ platforms.darwin;
        };
      };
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
        packages = nixpkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
          pkgs.pkg-config
          pkgs.python3
          pkgs.just
          pkgs.libwebp
          pkgs.vulkan-tools
        ];
      };
    });
  };
}
