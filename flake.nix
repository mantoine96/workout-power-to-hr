{
  description = "workout-hr-to-watts: convert power-targeted FIT workouts to heart-rate targets";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      rust-overlay,
      crane,
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ (import rust-overlay) ];
        };

        # Stable toolchain, with the wasm target pre-staged for the next
        # workstream (the Leptos/Dioxus web app).
        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          targets = [ "wasm32-unknown-unknown" ];
          extensions = [
            "rust-src"
            "rust-analyzer"
            "clippy"
          ];
        };

        craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;

        # Native build/checks are scoped to the core crate; the wasm-only web
        # crate (`workout-web`) is built separately via Trunk (see the `web`
        # package, added in the web packaging step).
        commonArgs = {
          pname = "workout-core";
          version = "0.1.0";
          src = craneLib.cleanCargoSource ./.;
          strictDeps = true;
          cargoExtraArgs = "--package workout-core";
        };

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;

        workout-core = craneLib.buildPackage (commonArgs // { inherit cargoArtifacts; });
      in
      {
        packages.default = workout-core;

        checks = {
          inherit workout-core;

          clippy = craneLib.cargoClippy (
            commonArgs
            // {
              inherit cargoArtifacts;
              cargoClippyExtraArgs = "--all-targets -- --deny warnings";
            }
          );

          test = craneLib.cargoNextest (commonArgs // { inherit cargoArtifacts; });
        };

        devShells.default = craneLib.devShell {
          checks = self.checks.${system};
          packages = with pkgs; [
            cargo-nextest
            # Web (wasm) toolchain. `wasm-bindgen-cli` is pinned by nixpkgs to
            # 0.2.121, matched by the `wasm-bindgen = "=0.2.121"` crate pin so
            # Trunk uses this CLI instead of downloading another version.
            trunk
            wasm-bindgen-cli
            binaryen
            leptosfmt
          ];
        };
      }
    );
}
