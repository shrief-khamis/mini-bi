# AGENTS.md

Instructions for coding agents working in this repository.

## Project

miniBI is a lightweight desktop app for building charts and dashboards from clean data files. It is not a data-wrangling tool: it expects clean input and does grouping and aggregation at most.

```
Cargo.toml                         Cargo workspace (virtual, no root package)
crates/minibi-engine/              Rust library: all data logic
apps/minibi-desktop/               Tauri v2 + Angular desktop app
apps/minibi-desktop/src-tauri/     Rust shell crate for the desktop app
```

## Architecture rules

- **All data logic lives in `minibi-engine`**: file reading, type inference, columns, filtering, grouping, aggregation, and later database connectors.
- **`minibi-engine` must not depend on Tauri, Angular, or any UI crate.** It must make sense with no UI at all.
- **The Tauri shell is a thin adapter.** Commands convert arguments, call the engine, and convert results and errors for the frontend. If a command needs more than a few lines of logic, that logic belongs in the engine.
- **Only import previews and query results cross the IPC boundary.** A query result holds just the columns the query asked for, which may be raw values. Never send columns the frontend did not ask for.

### Frontend structure

The Angular app in `apps/minibi-desktop/src/app/` has three layers:

- **`models/`**: zod schemas and the types inferred from them, plus any other type shared across the app. Every IPC payload has a schema here and is validated with it before use.
- **`services/`**: all logic. IPC calls, Tauri APIs (windows, dialogs, events), state held in signals, and reshaping data for display.
- **`components/`**: UI only. A component renders service state and calls service methods. It declares no types, reshapes no data, and never calls `invoke` or other Tauri APIs directly.

Dependencies point one way: components use services and models, services use models, and models use nothing else in the app.

## Workflow

- **Do not start implementing until the plan is agreed.** For any non-trivial change, propose the approach first and wait for confirmation.
- **Do not add dependencies without asking.** Name the crate or package, what it is for, and why the standard library or an existing dependency is not enough.
- **Do not commit.** The user reviews and commits.
- Stay within the scope of the task. Note unrelated problems you find instead of fixing them.

## Searching the codebase

This repo uses [graphify](https://github.com/Graphify-Labs/graphify), a code knowledge graph in `graphify-out/`.

- **Query the graph before grepping or reading files one by one:**
  - `graphify query "<question>"` for open questions ("where are CSV files parsed?")
  - `graphify explain "<Name>"` for a specific function, type, or module
  - `graphify path "<A>" "<B>"` for how two parts of the code connect
- Fall back to grep or reading files only when the graph has no answer.
- **After every edit, run `graphify update .`** so the graph stays current.

## Tauri documentation
 
The full Tauri v2 documentation is saved locally at `docs/vendor/tauri-llms`. It is gitignored, so search tools that respect `.gitignore` will skip it: always search it by its explicit path.
 
- For any Tauri question (APIs, configuration, plugins, permissions and capabilities), search this file before relying on memory. Tauri v2 differs substantially from v1, and v1 patterns are wrong here.
- The file is large (over 2 MB). Never read it whole: search it for the specific API, config key, or plugin name, then read only the matching sections.

## Code standards

- **Rust:** document every public item with rustdoc comments (`///`), including `# Errors`, `# Panics`, and `# Examples` sections where they apply. Examples should be runnable doctests.
- **TypeScript:** document components, services, and exported functions with JSDoc comments.
- The engine returns typed errors (an error enum per module or crate). No `unwrap()` or `expect()` outside tests unless the reason is stated in a comment.
- Any lint suppression (`#[allow(...)]`) must have a comment explaining why.
- New engine behaviour comes with unit tests.

## Checks before finishing

From the repo root:

```bash
cargo build
cargo test
cargo clippy --all-targets
```

For frontend changes, also run `npm run build` from `apps/minibi-desktop/`.

Report any check that fails or any new warning. Do not hide or suppress warnings to make checks pass.

## Summary format

End every task with a summary that lists **every file you created, changed, or deleted, in the order the user should review them**, with one line per file explaining what changed and why. Order them so each file can be understood from the ones before it:

1. Types, data models, and error types
2. Public function and method signatures (traits, module APIs)
3. Core logic that implements them
4. Call sites: Tauri commands, wiring, state
5. Frontend changes
6. Tests
7. Configuration and manifests (`Cargo.toml`, `package.json`, `tauri.conf.json`)

Then list separately:

- Any `unwrap()`, `expect()`, `.clone()` of non-trivial data, `unsafe`, or lint suppression you added, each with its justification.
- Decisions you made that were not covered by the agreed plan.
- Check results (build, tests, clippy), including warnings.

## Commit messages
 
Only write a commit message when the user asks for one. Give it as text for the user to copy; never run `git commit` yourself.
 
Follow [Conventional Commits](https://www.conventionalcommits.org):
 
```
<type>(<scope>): <subject>
 
<body>
```
 
- **type:** `feat` (new behaviour), `fix` (bug fix), `refactor` (no behaviour change), `perf`, `test`, `docs`, `build` (manifests, dependencies, build config), `ci`, `chore` (anything else).
- **scope:** the part of the repo affected: `engine`, `desktop` (Tauri shell), `ui` (Angular frontend), `workspace` (root config). A single change that spans several parts lists them comma-separated (`feat(engine,desktop,ui): ...`). Omit the scope if the change touches everything.
- **subject:** imperative mood ("add", not "added"), lowercase, no trailing period, at most 72 characters including the prefix.
- **body:** optional, separated from the subject by a blank line. Write it as a bulleted list (`- ` per item), one point per bullet: what changed in behaviour, why, and anything a future reader needs to know. Describe changes, not files. Don't include quotes/quotation marks or ticks in the message. Wrap at 72 characters, indenting continuation lines by two spaces. Don't add a footer line suggesting claude as the co-author!
 
Example:
 
```
feat(engine,desktop,ui): add column type preview
 
- Infer column types from the first 1000 rows of a CSV file
- Expose inferred types through a new `preview_file` Tauri command
- Show detected types in the import preview table so users can
  correct them before loading
```
- Breaking changes: add `!` after the scope (`feat(engine)!: ...`) and a `BREAKING CHANGE:` line in the body.
- **One commit is one logical change, even across scopes.** A feature that changes the engine, the Tauri commands, and the frontend types together belongs in one commit, so the backend/frontend contract never drifts between commits. Only suggest splitting when the changes are unrelated to each other.