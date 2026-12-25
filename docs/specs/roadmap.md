# miniBI roadmap

This document describes the order in which miniBI is built. It is a living document: it is reviewed at the end of each stage and revised based on what that stage taught us. Stages may be split, merged, reordered, or replaced.

## Principles

- **Vertical slices.** Each stage cuts through every layer (source, table, query, IPC, UI) and ends with the app running and doing something new. No layer is built in isolation ahead of its use.
- **Abstractions follow real cases.** A shared abstraction is introduced when a second concrete case needs it, not in anticipation of one.
- **The query boundary.** The desktop shell and frontend talk to the engine only through a declarative query. They never access loaded tables directly, so the query executor can change without affecting the layers above it.
- **Only import previews and query results cross IPC.** A query result holds just the columns the query asked for. Files are read when they are queried, not kept loaded.
- **Every stage ends tested.** New engine behaviour comes with tests before the stage is considered done.

## Stages

### 1. Walking skeleton

Open a CSV file and show its first 100 rows in the UI.

- Minimal `Column` and `Table` types; every column is read as text.
- `SourceSpec` enum with a single `Csv` variant.
- Engine error type.
- One Tauri command returning the rows; the frontend renders them in a table.

### 2. Types and preview

The import preview shows inferred column types, and the user can override them.

- Typed columns (integer, float, text, boolean) with nulls.
- Type inference from a sample of rows.
- `Preview` (sent to the user) and `ImportOptions` (returned by the user) as separate types.
- Configurable null markers.
- A defined policy for values that conflict with the inferred or chosen type.

### 3. First query and chart

Run the first query and display two numeric columns of a file as a scatter plot. Built in five steps:

1. Import handoff and home screen: the import window passes the dataset's description to the main window.
2. Query path: declarative `Query` and `QueryResult` types, returning the selected columns in full.
3. Chart definitions and configuration panel: miniBI's own chart spec, and the UI to edit it.
4. Plotly adapter: translates the chart spec and a query result into Plotly's configuration.
5. Changing the import settings of a dataset after it was imported.

Then group by one column, aggregate another (sum, count), and display the result as a bar chart.

### 4. Filters and cross-filtering

Selecting a value in one chart filters the other charts on the dashboard.

- Filter expressions as part of `Query`.
- Shared filter state in the frontend, applied to every chart's query.
- Reconsider a dataset registry in the desktop shell (dataset ID to loaded table) once several charts share a dataset. Until then, every query reads the file again.

### 5. Import selection

Choose which columns and which row range to load before loading.

- `ImportOptions` extended with column and row selection.
- Selection applied while reading, not after loading. Queries already read only the columns they need, so column selection here is about what the user sees and can choose from.

### 6. Parquet

Open Parquet files.

- A `Source` trait extracted from the CSV and Parquet readers.
- Parquet support behind a Cargo feature.
- Types and row counts taken from Parquet metadata where available.

### 7. Large files

Load files in the background while the UI stays responsive.

- Loading off the main thread, with progress reported to the frontend.
- Measurements on real file sizes to decide whether the in-memory executor is sufficient or needs to be replaced or complemented.

### 8. Saving dashboards

Save a dashboard to a file and reopen it.

- Serializable source specs, queries, and chart specs.
- A versioned dashboard file format.

## Later

- Database connectors, as further `Source` implementations.
- Export of charts as images.
- Additional file formats.

## Open questions

- **Data size.** Whether loaded data can be assumed to fit in memory, or whether the executor needs streaming or larger-than-memory support. To be answered by the measurements in stage 7.
- **Type conflicts.** Whether a value that does not match its column type fails the load, becomes null, or widens the column type. To be decided in stage 2.