# workout-hr-to-watts

Convert a structured, power-targeted cycling workout
(`.fit` or Zwift `.zwo`) into a heart-rate-targeted `.fit` file,
using an athlete profile you control.

The motivating use case: indoor workouts authored for a power meter
that you want to ride outdoors on HR, or push to a head unit that
does not pair with the trainer.

**Live app:** <https://mantoine96.github.io/workout-power-to-hr/>

Everything runs locally — the web build is a static SPA, and no
workout file ever leaves the browser.

## What it does

Each power step is mapped to a target heart-rate band derived from
your physiological anchors (FTP, FCmin, LTHR, FCmax). The output
preserves the original step structure (duration, intensity, repeats)
and is re-encoded as a standard FIT workout.

Steps that are not power-targeted (HR, cadence, open) pass through
unchanged. Supra-threshold steps still get a target, but are flagged
as approximate — see [docs/model.md](docs/model.md) for why.

## Repository layout

```
crates/
  core/  — platform-agnostic Rust library: domain model, FIT/ZWO I/O,
           conversion logic, HR model. Pure logic, wasm-safe, no I/O.
  web/   — Leptos (CSR) SPA that wires the core library to a file
           input and a results table. Built with Trunk to wasm.
fixtures/  — sample `.fit` and `.zwo` workouts used by core tests.
docs/      — model and usage documentation.
flake.nix  — Nix builds for the core crate, the web bundle, and a
             dev shell pinned to a wasm-bindgen-cli matching the crate.
```

## Building locally

The repo is Nix-first; the dev shell is the supported path and pins
the toolchain (including `wasm-bindgen-cli`, which must match the
crate version exactly).

```sh
# Tests + clippy on the core crate
nix flake check

# Static web bundle (root-hosted)
nix build .#web

# Static web bundle for the GH Pages project site
nix build .#web-pages

# Iterate on the web app
nix develop --command trunk serve crates/web/index.html --open
```

The dev shell exposes `cargo`, `cargo-nextest`, `trunk`,
`wasm-bindgen-cli`, `binaryen`, and `leptosfmt`.

## Documentation

- [`docs/usage.md`](docs/usage.md) — end-user guide: configuring your
  profile, uploading a workout, reading the results table.
- [`docs/model.md`](docs/model.md) — the HR mapping: the
  LTHR-anchored linear model, the confidence band, and where the
  model stops being trustworthy.

## License

MIT.
