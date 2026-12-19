import { computed, DestroyRef, inject, Injectable, signal } from "@angular/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";

import { ImportStep } from "../models/import.model";
import {
  DataType,
  DataTypeSchema,
  Preview,
  PreviewCell,
  PreviewColumn,
  PreviewHeader,
  PreviewRows,
} from "../models/preview.model";
import { EngineService } from "./engine.service";

/**
 * State and behaviour of the import window: receiving a file by drop or picker,
 * loading its preview, changing column types, and closing the window.
 *
 * Provide it in the import component's `providers`, so it lives exactly as
 * long as the window's content and its drop listener is removed with it.
 */
@Injectable()
export class ImportService {
  private readonly engine = inject(EngineService);
  private readonly destroyRef = inject(DestroyRef);

  private readonly previewState = signal<Preview | null>(null);
  private readonly stepState = signal<ImportStep>("pick");
  private readonly draggingState = signal(false);
  private readonly loadingState = signal(false);
  private readonly errorState = signal<string | null>(null);
  /** Path of the file being previewed, kept to re-read it when a type changes. */
  private readonly pathState = signal<string | null>(null);
  /** Types chosen per column, by position; `null` keeps the inferred type. */
  private readonly columnTypesState = signal<(DataType | null)[]>([]);
  /** Type being requested while a re-read is in flight, so the select shows it until it settles. */
  private readonly pendingTypeState = signal<{ index: number; type: DataType } | null>(null);

  /** Current step: picking a file, or showing its preview. */
  readonly step = this.stepState.asReadonly();
  /** `true` while files are dragged over the window during the pick step. */
  readonly dragging = this.draggingState.asReadonly();
  /** `true` while the engine is reading a file. */
  readonly loading = this.loadingState.asReadonly();
  /** Message for the last failed attempt, or `null`. */
  readonly error = this.errorState.asReadonly();

  /**
   * The preview laid out for rendering as a table: a header per column with
   * its type select and conflict count, and the rows of cells. A cell that
   * did not fit its column's type shows its original text and the reason.
   */
  readonly previewRows = computed<PreviewRows>(() => {
    const columns = this.previewState()?.columns ?? [];
    const pending = this.pendingTypeState();
    const rowCount = columns[0]?.values.length ?? 0;
    const cells = columns.map(columnCells);
    return {
      headers: columns.map((column, index) =>
        header(column, pending?.index === index ? pending.type : column.dataType),
      ),
      rows: Array.from({ length: rowCount }, (_, row) =>
        cells.map((column) => column[row] ?? { kind: "null" }),
      ),
    };
  });

  /** Line shown under the preview table describing how many rows it shows. */
  readonly summary = computed(() => {
    const preview = this.previewState();
    const rowCount = this.previewRows().rows.length;
    if (!preview || rowCount === 0) {
      return "No data rows";
    }
    if (preview.truncated) {
      return `Showing first ${rowCount} rows`;
    }
    return rowCount === 1 ? "1 row" : `${rowCount} rows`;
  });

  /** Starts listening for files dropped on the window. Call once, when the window's content is created. */
  start(): void {
    let unlisten: (() => void) | null = null;
    let destroyed = false;
    this.destroyRef.onDestroy(() => {
      destroyed = true;
      unlisten?.();
    });

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const accepting = this.stepState() === "pick" && !this.loadingState();
        switch (event.payload.type) {
          case "enter":
          case "over":
            this.draggingState.set(accepting);
            break;
          case "leave":
            this.draggingState.set(false);
            break;
          case "drop":
            this.draggingState.set(false);
            if (accepting) {
              void this.handlePaths(event.payload.paths);
            }
            break;
        }
      })
      .then((stop) => {
        // The window may have closed before the listener was registered.
        if (destroyed) {
          stop();
        } else {
          unlisten = stop;
        }
      });
  }

  /** Loads the single dropped file, or reports an error if there is not exactly one. */
  async handlePaths(paths: string[]): Promise<void> {
    if (paths.length !== 1) {
      this.errorState.set("Drop one file at a time.");
      return;
    }
    await this.load(paths[0]);
  }

  /** Opens the native file picker (CSV files only) and loads the chosen file. Cancelling does nothing. */
  async pickFile(): Promise<void> {
    if (this.stepState() !== "pick" || this.loadingState()) {
      return;
    }
    const path = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (path !== null) {
      await this.load(path);
    }
  }

  /**
   * Re-reads the preview with column `index` read as `type`. Picking the
   * column's detected type removes its override.
   *
   * The new types and preview replace the current ones only if the read
   * succeeds; otherwise both are kept and the error is shown. Ignored while
   * another read is in flight.
   */
  async setColumnType(index: number, type: DataType): Promise<void> {
    const path = this.pathState();
    const column = this.previewState()?.columns[index];
    if (path === null || column === undefined || this.loadingState()) {
      return;
    }
    if (type === column.dataType) {
      return;
    }
    const candidate = Array.from(
      { length: Math.max(this.columnTypesState().length, index + 1) },
      (_, i) => this.columnTypesState()[i] ?? null,
    );
    candidate[index] = type === column.inferredType ? null : type;

    this.errorState.set(null);
    this.loadingState.set(true);
    this.pendingTypeState.set({ index, type });
    try {
      const result = await this.engine.previewFile(path, { columnTypes: candidate });
      if (result.ok) {
        this.previewState.set(result.preview);
        this.columnTypesState.set(candidate);
      } else {
        this.errorState.set(result.message);
      }
    } finally {
      this.pendingTypeState.set(null);
      this.loadingState.set(false);
    }
  }

  /** Closes the import window. */
  async close(): Promise<void> {
    await getCurrentWindow().close();
  }

  /**
   * Asks the engine for the preview of `path`, with every type inferred, and
   * moves to the preview step on success.
   */
  private async load(path: string): Promise<void> {
    this.errorState.set(null);
    this.loadingState.set(true);
    try {
      const result = await this.engine.previewFile(path, { columnTypes: [] });
      if (result.ok) {
        this.previewState.set(result.preview);
        this.pathState.set(path);
        this.columnTypesState.set([]);
        this.stepState.set("preview");
      } else {
        this.errorState.set(result.message);
      }
    } finally {
      this.loadingState.set(false);
    }
  }
}

/** Header of `column`, with `selected` shown in its type select. */
function header(column: PreviewColumn, selected: DataType): PreviewHeader {
  const count = column.conflicts.length;
  return {
    name: column.name,
    dataType: column.dataType,
    inferredType: column.inferredType,
    selectLabel: `Type of column ${column.name}`,
    options: DataTypeSchema.options.map((type) => ({
      value: type,
      label: type === column.inferredType ? `${type} (detected)` : type,
      selected: type === selected,
    })),
    conflictMessage:
      count === 0 ? null : count === 1 ? "1 value became null" : `${count} values became null`,
  };
}

/** The cells of `column` in row order, with conflicts showing their original text. */
function columnCells(column: PreviewColumn): PreviewCell[] {
  const conflicts = new Map(column.conflicts.map(({ row, value }) => [row, value]));
  const reason = `Not a valid ${column.dataType}, read as null`;
  return column.values.map((value, row): PreviewCell => {
    if (value !== null) {
      return { kind: "value", text: value };
    }
    const original = conflicts.get(row);
    return original === undefined
      ? { kind: "null" }
      : { kind: "conflict", text: original, reason };
  });
}
