# miniBI

A lightweight desktop app for building charts and dashboards from clean data.

miniBI is for people who need simple graphs and dashboards but are stuck with heavyweight BI suites built mainly for data wrangling. It expects data that is already clean (the "gold" layer of a data pipeline) and does grouping and aggregation at most.

**Status:** early development. The app currently shows a static welcome screen.

## Planned features

- Read CSV and Parquet files, with more formats and database connectors later
- Import preview with detected column types and configurable null values
- Group-by and aggregation (sum, count, mean, and similar)
- Charts and dashboards with cross-filtering
- Save and reopen dashboards; export charts as images

## Project structure

```
crates/minibi-engine/              Rust library: reading, typing, and aggregating data
apps/minibi-desktop/               Desktop app: Tauri v2 shell with an Angular frontend
apps/minibi-desktop/src-tauri/     Rust side of the desktop app (calls the engine)
```

All data logic lives in `minibi-engine`, which has no UI dependencies. The desktop app is a thin layer on top of it.

## Prerequisites

- [Rust](https://rustup.rs) (stable)
- [Node.js](https://nodejs.org) (LTS) and npm
- The Tauri system dependencies for your platform: see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

## Development

Install the frontend dependencies once:

```bash
npm --prefix apps/minibi-desktop install
```

Run the desktop app in development mode:

```bash
npm --prefix apps/minibi-desktop run tauri dev
```

Build, test, and lint the Rust code from the repo root:

```bash
cargo build
cargo test
cargo clippy --all-targets
```

## License

miniBI is released under the [MIT License](LICENSE).
