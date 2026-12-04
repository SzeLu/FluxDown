# Rust crates

`engine` owns download protocols and persistence; `protocol` owns transport-independent wire contracts. Desktop and headless clients use `agent` (UI gateway, cloud and platform services) with `daemon` (download core). `api` exposes the shared HTTP compatibility surface, and `cli` supports HTTP or an embedded engine.

The Flutter/Rinf `hub` and the native mobile clients have been retired. `server` is frozen and is not built or released; new implementations must use agent + daemon. Shared assets and legacy data/theme upgrade compatibility remain in use.
