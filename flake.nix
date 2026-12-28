{
  description = "Rust Builder, Runner and DevShell";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    crane.url = "github:ipetkov/crane";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, crane, flake-utils }:
    let
      # CONSTRAINT: application/Cargo.toml の version と一致させなくてはならない。
      # REASON: 乖離すると Nix メタデータと lnix --version の出力が食い違うため。
      pname = "lnix";
      version = "0.8.0";

      releaseSystems = {
        x86_64-linux = {
          system = "x86_64-linux";
          rustTarget = "x86_64-unknown-linux-gnu";
        };
        aarch64-linux = {
          system = "aarch64-linux";
          rustTarget = "aarch64-unknown-linux-gnu";
        };
        aarch64-darwin = {
          system = "aarch64-darwin";
          rustTarget = "aarch64-apple-darwin";
        };
      };

      mkPackageForSystem = { system, rustTarget }: let
        # NOTE: aarch64-linux is cross-compiled from x86_64-linux.
        pkgs = if system == "aarch64-linux"
          then import nixpkgs {
            system = "x86_64-linux";
            crossSystem = {
              config = rustTarget;
            };
          }
          else import nixpkgs {
            inherit system;
          };

        craneLib = crane.mkLib pkgs;

        # NOTE: templates and README are embedded, so keep them in src.
        src = pkgs.lib.cleanSourceWith {
          src = ./application;
          filter = path: type:
            (craneLib.filterCargoSources path type)
            || (builtins.match ".*crates/lnix-infra/templates/.*" path != null)
            || (builtins.match ".*/README\.md$" path != null);
        };

        commonArgs = {
          inherit src;
          strictDeps = true;

          inherit pname version;

          CARGO_BUILD_TARGET = rustTarget;

          buildInputs = pkgs.lib.optionals pkgs.stdenv.isDarwin [
            pkgs.libiconv
          ];
        };

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;
      in
        craneLib.buildPackage (commonArgs // {
          inherit cargoArtifacts;
          # NOTE: tests need the nix command, so they run in CI, not here.
          doCheck = false;
        });
    in
    {
      releasePackages = {
        x86_64-linux = {
          rust_builder = mkPackageForSystem releaseSystems.x86_64-linux;
        };
        aarch64-linux = {
          rust_builder = mkPackageForSystem releaseSystems.aarch64-linux;
        };
        aarch64-darwin = {
          rust_builder = mkPackageForSystem releaseSystems.aarch64-darwin;
        };
      };
    }
    // flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs {
          inherit system;
        };

        craneLib = crane.mkLib pkgs;

        # NOTE: templates and README are embedded, so keep them in src.
        src = pkgs.lib.cleanSourceWith {
          src = ./application;
          filter = path: type:
            (craneLib.filterCargoSources path type)
            || (builtins.match ".*crates/lnix-infra/templates/.*" path != null)
            || (builtins.match ".*/README\.md$" path != null);
        };

        commonArgs = {
          inherit src;
          strictDeps = true;

          inherit pname version;

          buildInputs = pkgs.lib.optionals pkgs.stdenv.isDarwin [
            pkgs.libiconv
          ];
        };

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;

        rustBuilder = craneLib.buildPackage (commonArgs // {
          inherit cargoArtifacts;
          # NOTE: tests need the nix command, so they run in CI, not here.
          doCheck = false;
        });

      in
      {
        devShells.default = craneLib.devShell {
          checks = self.checks.${system} or {};

          packages = with pkgs; [
            cargo
            rustc
            rust-analyzer
            clippy
            rustfmt
          ];

          shellHook = ''
            echo "Rust Builder Dev Environment"
            rustc --version
            cargo --version
          '';
        };

        packages = {
          default = rustBuilder;
          rust_builder = rustBuilder;
        };

        apps.default = flake-utils.lib.mkApp {
          drv = rustBuilder;
        };

        checks = {
          inherit rustBuilder;

          rust-builder-clippy = craneLib.cargoClippy (commonArgs // {
            inherit cargoArtifacts;
            cargoClippyExtraArgs = "--all-targets -- --deny warnings";
          });

          rust-builder-fmt = craneLib.cargoFmt {
            inherit (commonArgs) src;
          };
        };
      }
    );
}
