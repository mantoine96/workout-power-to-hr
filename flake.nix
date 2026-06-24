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

        # Source for native (core) builds: cargo sources plus the test fixtures
        # (.zwo / .fit) that the core tests embed via include_str!/include_bytes!
        # (crane's cleanCargoSource would otherwise strip them).
        coreSrc = pkgs.lib.cleanSourceWith {
          src = ./.;
          filter =
            path: type:
            (builtins.match ".*\\.(zwo|fit)$" path != null) || (craneLib.filterCargoSources path type);
          name = "core-source";
        };

        # Native build/checks cover the core library plus the CLI binary. The
        # wasm-only web crate (`workout-web`) is built separately via Trunk
        # (see the `web` package, added in the web packaging step).
        commonArgs = {
          pname = "workout-core";
          version = "0.1.0";
          src = coreSrc;
          strictDeps = true;
          cargoExtraArgs = "--package workout-core";
        };

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;

        workout-core = craneLib.buildPackage (commonArgs // { inherit cargoArtifacts; });

        # CLI binary (`workout`) — depends on `workout-core` and shares its
        # dependency cache (`cargoArtifacts`) so we don't rebuild the world.
        cliArgs = commonArgs // {
          pname = "workout-cli";
          cargoExtraArgs = "--package workout-cli";
        };

        workout-cli = craneLib.buildPackage (cliArgs // { inherit cargoArtifacts; });

        # Source for the web build. crane's `cleanCargoSource` strips non-Rust
        # assets (html/css/scss/ico), which Trunk needs, so we build a tailored
        # source that keeps those alongside the cargo sources.
        webSrc = pkgs.lib.cleanSourceWith {
          src = ./.;
          filter =
            path: type:
            (builtins.match ".*\\.(html|css|scss|ico)$" path != null)
            || (craneLib.filterCargoSources path type);
          name = "web-source";
        };

        # Wasm dependency artifacts, kept separate (distinct `pname`) from the
        # native core artifacts so the two don't collide in the store.
        webCargoArtifacts = craneLib.buildDepsOnly {
          pname = "workout-web-deps";
          version = "0.1.0";
          src = webSrc;
          strictDeps = true;
          doCheck = false;
          CARGO_BUILD_TARGET = "wasm32-unknown-unknown";
          cargoExtraArgs = "--package workout-web";
        };

        # Build the static site. `publicUrl` is the asset base path; "/" for
        # root hosting, or e.g. "/workout-power-to-hr/" for a GitHub Pages
        # project site. Override at the call site, e.g.:
        #   nix build --expr '(builtins.getFlake (toString ./.)).legacyPackages.${builtins.currentSystem}'
        # or simply build the exposed `packages.web` (root) below. For a
        # subpath, evaluate `mkWeb "/workout-power-to-hr/"`.
        mkWeb =
          publicUrl:
          craneLib.buildTrunkPackage {
            pname = "workout-web";
            version = "0.1.0";
            src = webSrc;
            cargoArtifacts = webCargoArtifacts;
            strictDeps = true;
            CARGO_BUILD_TARGET = "wasm32-unknown-unknown";
            cargoExtraArgs = "--package workout-web";
            # Trunk expects the current directory to be the crate to compile,
            # so we descend into the web crate and use a crate-relative index.
            preBuild = ''
              cd crates/web
            '';
            postBuild = ''
              mv ./dist ../..
              cd ../..
            '';
            trunkIndexPath = "index.html";
            trunkExtraBuildArgs = "--public-url ${publicUrl}";
            # Must match the locked `wasm-bindgen = "=0.2.121"` crate.
            wasm-bindgen-cli = pkgs.wasm-bindgen-cli;
            # `wasm-opt` for release size optimization.
            nativeBuildInputs = [ pkgs.binaryen ];
          };

        workout-web = mkWeb "/";
        # Example: a GitHub Pages project-site build carrying the repo prefix.
        #   nix build .#web-pages
        workout-web-pages = mkWeb "/workout-power-to-hr/";
      in
      {
        packages.default = workout-core;
        packages.cli = workout-cli;
        packages.web = workout-web;
        packages.web-pages = workout-web-pages;

        checks = {
          inherit workout-core workout-cli;
          web = workout-web;

          clippy = craneLib.cargoClippy (
            commonArgs
            // {
              inherit cargoArtifacts;
              # Lint the whole native workspace (core + cli) in one pass.
              cargoExtraArgs = "--workspace --exclude workout-web";
              cargoClippyExtraArgs = "--all-targets -- --deny warnings";
            }
          );

          test = craneLib.cargoNextest (
            commonArgs
            // {
              inherit cargoArtifacts;
              cargoExtraArgs = "--workspace --exclude workout-web";
            }
          );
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
