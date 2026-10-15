# Keystone for iPad: engine feasibility spike

This spike checks one question: can the Keystone Rust engine run on an iPad,
called from a native SwiftUI app, and give the same numbers as on the Mac?
It can. The engine compiled for iOS without any source changes. A small
SwiftUI app runs analysis and design on the iPad simulator, and the results
match the Mac build bit for bit.

There is no 3D view and no egui here. This folder contains only the engine and
a thin Swift UI.

## Structure

```
crates/keystone-core, -solver, -design, -io   the engine, shared unchanged with the desktop app
crates/keystone-ffi                            the Swift-facing API (UniFFI 0.32.2, proc-macro style)
  src/lib.rs                                   load_model / model_from_template, KeystoneModel
                                               (summary, run_analysis, run_design, results_json)
  src/bin/uniffi-bindgen-swift.rs              binding generator, built only with --features bindgen
  examples/engine_bench.rs                     the same calls on the Mac, for comparisons
  tests/ffi.rs                                 API tests (run in the normal workspace tests)
apps/ipad/
  build-engine.sh                              iOS static libraries, xcframework, Swift bindings, example models
  check-on-simulator.sh                        headless simulator run, plus a number comparison with the Mac
  compare-results.py                           compares two results JSON files value by value
  Keystone.xcodeproj                           hand-written minimal project (no XcodeGen needed)
  Keystone/                                    SwiftUI sources (KeystoneApp, ContentView, EngineStore, Theme)
  Keystone/Generated/, Keystone/Models/, build/   generated, not committed
  screenshots/                                 simulator screenshots from the spike
```

- **The Rust engine is shared.** The iPad links the same `keystone-*` crates
  as the desktop app and the CLI. `keystone-ffi` adds no engine logic: it
  reads `.ksm` text, runs `keystone_solver::analyze` and the steel/concrete
  design with the settings saved in the file, and returns small summaries.
- **Results stay in Rust.** `KeystoneModel` holds the model, its design
  settings and the analysis results behind a mutex. Swift only receives
  records (`ModelSummary`, `AnalysisSummary`, `DesignSummary`). It can ask
  for the full results as JSON, which is the same document that
  `keystone run --json` writes.
- **Swift is UI only.** `EngineStore` runs the engine calls off the main
  thread (`Task.detached`) and publishes the summaries to SwiftUI.
- **UniFFI** generates `keystone_ffi.swift`, the C header and the modulemap
  from the compiled library's metadata (library mode), so the API is defined
  in Rust alone. The version is pinned to `=0.32.2`.
- `keystone-ffi` has no Apple-specific code. Its normal build type is
  `lib`, so the workspace build on Linux and Windows CI does not link large
  libraries. The build script asks for `staticlib` with
  `cargo rustc --crate-type`.

## Build and run

Requirements: Xcode (tested with Xcode 27.0 and the iOS 27.0 simulator
runtime), Rust via rustup and Python 3. The script installs the iOS Rust
targets.

```sh
apps/ipad/build-engine.sh          # release engine for aarch64-apple-ios + aarch64-apple-ios-sim,
                                   # KeystoneEngine.xcframework, Swift bindings, example models
open apps/ipad/Keystone.xcodeproj  # then run on an iPad simulator, or:
apps/ipad/check-on-simulator.sh    # headless: build, install, -autorun, screenshots, compare with Mac
```

`CARGO_BUILD_JOBS` defaults to 2 so the machine stays responsive.
`CARGO_TARGET_DIR` is respected.

Command-line build of the app only:

```sh
xcodebuild -project apps/ipad/Keystone.xcodeproj -scheme Keystone -configuration Release \
  -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' -derivedDataPath apps/ipad/build/DerivedData build
```

### Launch arguments

- `-autorun`: analyses every bundled model 5 times (to time it), designs it,
  and writes `Documents/autorun.json` (summaries and timings),
  `Documents/autorun.log` and `Documents/results/<model>.json` (full
  results) into the app container. When it finishes, it writes
  `Documents/autorun.done`.
- `-repeats N`: number of analysis runs per model (default 5).
- `-select portal|building|slab`: the model shown when the automatic run
  ends.

Bundled models: `verification/portal.ksm`, plus `building.ksm` and
`slab.ksm` from `keystone new building` and `keystone new slab`.

## What the spike showed (2026-10-16)

- **Portability:** `keystone-core`, `-solver`, `-design` and `-io` build for
  `aarch64-apple-ios` and `aarch64-apple-ios-sim` without code changes. rayon,
  nalgebra, serde and imbl all work on iOS. The release static library is
  about 15 MB per slice and the app is 4.9 MB. The app also builds and links
  for a real iPad (`-sdk iphoneos`, signing turned off).
- **Same numbers:** the full results JSON from the iPad simulator was compared
  value by value with the Mac. The Mac side used the same `keystone-ffi`
  calls and also the desktop `keystone run --json`, with only timing fields
  left out:

  | Model    | Joints / frames / areas | Equations | Values compared | Max relative difference |
  |----------|-------------------------|-----------|-----------------|-------------------------|
  | portal   | 20 / 28 / 0             | 48        | 74,566          | 0 (bit-identical)       |
  | building | 96 / 200 / 0            | 480       | 544,644         | 0 (bit-identical)       |
  | slab     | 363 / 87 / 288          | 1,062     | 529,860         | 0 (bit-identical)       |

  The design summaries also match: the largest ratios are 0.277, 0.424 and
  0.309, with no failing members.
- **Timings:** median of 5 analysis calls, release build, ms. The
  "simulator" column ran on the same M3 Max Mac, because the simulator runs
  arm64 code natively. It shows that the integration adds no measurable
  overhead. It is not a real iPad measurement:

  | Model    | Analysis, simulator | Analysis, Mac | Design, simulator | Design, Mac |
  |----------|---------------------|---------------|-------------------|-------------|
  | portal   | 4.5                 | 5.4           | 2.3               | 1.9         |
  | building | 21.3                | 19.0          | 10.9              | 10.8        |
  | slab     | 64.4                | 57.8          | 4.7               | 4.7         |

  Recent iPad Pro and iPad Air models use M-series chips, so device numbers
  should be about the same. They still need to be measured on hardware.

## Next steps

1. **Real device:** set a development team in the project (Signing &
   Capabilities), connect an iPad and run. A free Apple ID is enough for
   personal on-device testing. TestFlight or the App Store needs the paid
   Apple Developer Program.
2. **Rendering:** reuse the desktop `wgpu` renderer and draw into a
   `CAMetalLayer` hosted in a `UIViewRepresentable`. The Rust side gets a
   raw window handle for the layer. Camera and selection stay in Rust; Swift
   forwards size changes and touches.
3. **Touch and Pencil UI:** pinch and rotate gestures for orbit and zoom,
   tap or lasso selection, Pencil for drawing frames on grid lines, and
   SwiftUI inspectors in place of the desktop egui panels.
4. **Files:** declare a `.ksm` UTType (exported type identifier, conforming
   to `public.json`), adopt `DocumentGroup` / `FileDocument` so models open
   from the Files app and iCloud Drive, and save the design settings with the
   model (`keystone_io::document_to_string`).
5. **API growth:** add result queries (frame forces at stations,
   deformed-shape buffers for the renderer) and editing operations to
   `keystone-ffi` as the UI needs them. Keep returning summaries or flat
   numeric buffers, not whole models.
6. **Builds:** add an `x86_64-apple-ios` simulator slice if Intel Macs
   matter. Add a macOS CI job that runs `build-engine.sh` and an
   `xcodebuild` simulator build.
