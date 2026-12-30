# Development guidance

For implementation, design, review, and refactoring work, read and apply both available skills:

- `clean-architecture:clean-architecture` (Clean Architecture): keep dependencies pointing inward and inject concrete adapters at the application entry point.
- `kent-beck-style:kent-beck-style` (Kent Beck style): make small changes, reveal intent, remove duplication, and prefer the fewest abstractions that solve the current problem.

Resolve skills through the session's available-skills catalog. Do not hardcode a machine-specific skill path. If a required skill is unavailable, report that before proceeding with dependent work.

## Module boundaries

- `src/domain.rs`: circuit layout and its validity rules; no GPUI, serde, process, filesystem, socket, or adapter imports.
- `src/application.rs`: ports needed by the application (`Simulator`, `LayoutStore`) and simple boundary data. No concrete adapter or GPUI imports.
- `src/infrastructure/`: esp-emu lifecycle, TCP/protobuf transport, and JSON/filesystem persistence. Implements application ports; never imports presentation.
- `src/presentation/`: GPUI event handling, UI state, and rendering. Depends on domain and application ports; never creates or imports concrete infrastructure adapters.
- `src/main.rs`: composition root. Chooses adapters, injects them into the UI, binds keys, and opens the window.
- `parts/`: our own esp-emu parts, separate WebAssembly crates. Build them with `scripts/build-parts.sh`; the results are committed in `assets/parts`.
- `examples/c6-gpio-demo/`: separate embedded firmware project; preserve the esp-generate structure.

Keep protocol and persistence formats in adapters. Preserve the existing circuit JSON format and keyboard shortcuts during refactoring. Keep blocking I/O off the GPUI executor; move only event data across the thread boundary.

Extract cohesive methods and modules when a function mixes responsibilities. Use descriptive names. Avoid speculative interfaces, wrapper-only layers, and new dependencies without a concrete need. Prefer narrow ports over exposing processes, sockets, or serializers to presentation.

## Validation

After Rust changes, run `cargo fmt --check` and `cargo check --all-targets`. Run `cargo build --bin esp-sim` for desktop integration or dependency changes. Use focused behavior checks for simulation, persistence, and lifecycle changes; do not add tests that merely duplicate implementation. Build firmware from its own project directory so Cargo reads its target configuration.

Summarize behavior changes, checks performed, and any remaining limitations. Do not commit or publish unless requested.
