import { computed, DestroyRef, inject, Injectable, signal } from "@angular/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";

import { Dataset } from "../models/dataset.model";
import { ImportStep } from "../models/import.model";
import {
  ColumnTypeChange,
  DataType,
  DataTypeSchema,
  DateOrder,
  DateOrderChange,
  DateOrderControl,
  DateOrderSchema,
  ImportOptions,
  Preview,
  PreviewCell,
  PreviewColumn,
  PreviewHeader,
  PreviewRows,
} from "../models/preview.model";
import { DatasetService } from "./dataset.service";
import { EngineService } from "./engine.service";

/** Labels of the date order select. */
const DATE_ORDER_LABELS: Record<DateOrder, string> = {
  dayFirst: "day first",
  monthFirst: "month first",
};

/** Options of a newly opened file: nothing chosen. */
const NO_CHOICES: ImportOptions = { columnTypes: [], dateOrders: [] };

/**
 * State and behaviour of the import window: receiving a file by drop or picker,
 * loading its preview, changing column types and date orders, and either
 * confirming the import, which sends the dataset to the main window, or cancelling it.
 *
 * Provide it in the import component's `providers`, so it lives exactly as
 * long as the window's content and its drop listener is removed with it.
 */
@Injectable()
export class ImportService {
  private readonly engine = inject(EngineService);
  private readonly datasets = inject(DatasetService);
  private readonly destroyRef = inject(DestroyRef);

  private readonly previewState = signal<Preview | null>(null);
  private readonly stepState = signal<ImportStep>("pick");
  private readonly draggingState = signal(false);
  private readonly loadingState = signal(false);
  private readonly errorState = signal<string | null>(null);
  /** Path of the file being previewed, kept to re-read it when a choice changes. */
  private readonly pathState = signal<string | null>(null);
  /** Types and date orders chosen per column, as last read successfully. */
  private readonly optionsState = signal<ImportOptions>(NO_CHOICES);
  /**
   * Type or date order being requested while a re-read is in flight, so its
   * select shows it until it settles.
   */
  private readonly pendingState = signal<ColumnTypeChange | DateOrderChange | null>(null);

  /** Set once a confirm starts, so a double-click on OK sends the dataset once. */
  private confirming = false;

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
   * its selects and conflict count, and the rows of cells. A cell that
   * did not fit its column's type shows its original text and the reason.
   */
  readonly previewRows = computed<PreviewRows>(() => {
    const columns = this.previewState()?.columns ?? [];
    const pending = this.pendingState();
    const rowCount = columns[0]?.values.length ?? 0;
    const cells = columns.map(columnCells);
    return {
      headers: columns.map((column, index) =>
        header(column, pending?.index === index ? pending : null),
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
   * A chosen date order is kept when switching between Date and Timestamp, and
   * cleared by any other type and by the detected type. See {@link reread} for
   * what happens on failure.
   */
  async setColumnType(index: number, type: DataType): Promise<void> {
    const column = this.previewState()?.columns[index];
    if (column === undefined || type === column.dataType) {
      return;
    }
    const { columnTypes, dateOrders } = this.optionsState();
    const detected = type === column.inferredType;
    const keepOrder = !detected && (type === "date" || type === "timestamp");
    await this.reread(
      {
        columnTypes: withChoice(columnTypes, index, detected ? null : type),
        dateOrders: keepOrder ? dateOrders : withChoice(dateOrders, index, null),
      },
      { index, type },
    );
  }

  /**
   * Re-reads the preview with the dates of column `index` read in `order`,
   * keeping its type. See {@link reread} for what happens on failure.
   */
  async setDateOrder(index: number, order: DateOrder): Promise<void> {
    const current = this.previewState()?.columns[index]?.dateOrder;
    if (!current || order === current.order) {
      return;
    }
    const { columnTypes, dateOrders } = this.optionsState();
    await this.reread(
      { columnTypes, dateOrders: withChoice(dateOrders, index, order) },
      { index, order },
    );
  }

  /**
   * Sends the previewed file to the main window as a dataset, then closes the
   * import window. If sending fails, the window stays open and shows an error.
   *
   * Does nothing without a preview, while a read is in flight, or if a confirm
   * is already running.
   */
  async confirm(): Promise<void> {
    const path = this.pathState();
    const preview = this.previewState();
    if (path === null || preview === null || this.loadingState() || this.confirming) {
      return;
    }
    this.confirming = true;
    this.errorState.set(null);
    try {
      await this.datasets.send(toDataset(path, this.optionsState(), preview));
    } catch (error) {
      console.error("Could not send the dataset to the main window", error);
      this.errorState.set("Could not import the file. Try again.");
      this.confirming = false;
      return;
    }
    await this.close();
  }

  /** Closes the import window without importing anything. */
  async close(): Promise<void> {
    await getCurrentWindow().close();
  }

  /**
   * Re-reads the current file with `options`, showing `pending` in its select
   * meanwhile.
   *
   * The new options and preview replace the current ones only if the read
   * succeeds; otherwise both are kept and the error is shown. Ignored while
   * another read is in flight.
   */
  private async reread(
    options: ImportOptions,
    pending: ColumnTypeChange | DateOrderChange,
  ): Promise<void> {
    const path = this.pathState();
    if (path === null || this.loadingState()) {
      return;
    }
    this.pendingState.set(pending);
    try {
      await this.read(path, options);
    } finally {
      this.pendingState.set(null);
    }
  }

  /** Loads `path` with nothing chosen, and moves to the preview step on success. */
  private async load(path: string): Promise<void> {
    if (await this.read(path, NO_CHOICES)) {
      this.pathState.set(path);
      this.stepState.set("preview");
    }
  }

  /**
   * Asks the engine for the preview of `path` and, on success, keeps it with
   * the `options` it was read with. On failure only the error changes.
   *
   * @returns whether the read succeeded.
   */
  private async read(path: string, options: ImportOptions): Promise<boolean> {
    this.errorState.set(null);
    this.loadingState.set(true);
    try {
      const result = await this.engine.previewFile(path, options);
      if (result.ok) {
        this.previewState.set(result.preview);
        this.optionsState.set(options);
      } else {
        this.errorState.set(result.message);
      }
      return result.ok;
    } finally {
      this.loadingState.set(false);
    }
  }
}

/**
 * The dataset described by `preview`, read from `path` with `options`.
 *
 * Records the type and date order in effect for every column, since the engine
 * inferred them from the first rows only and a full read could infer others.
 */
function toDataset(path: string, options: ImportOptions, preview: Preview): Dataset {
  return {
    path,
    options,
    columns: preview.columns.map(({ name, dataType, dateOrder }) => ({
      name,
      dataType,
      dateOrder: dateOrder?.order ?? null,
    })),
  };
}

/** A copy of `choices` with `choice` at `index`, filled with `null` up to it if shorter. */
function withChoice<T>(choices: (T | null)[], index: number, choice: T | null): (T | null)[] {
  const length = Math.max(choices.length, index + 1);
  return Array.from({ length }, (_, i) => (i === index ? choice : (choices[i] ?? null)));
}

/** Header of `column`, with the `pending` choice, if any, shown in its select. */
function header(
  column: PreviewColumn,
  pending: ColumnTypeChange | DateOrderChange | null,
): PreviewHeader {
  const selected = pending !== null && "type" in pending ? pending.type : column.dataType;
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
    dateOrder: dateOrderControl(
      column,
      pending !== null && "order" in pending ? pending.order : null,
    ),
    conflictMessage:
      count === 0 ? null : count === 1 ? "1 value became null" : `${count} values became null`,
  };
}

/**
 * Date order select of `column`, showing `pending` or else the order in effect.
 * `null` if the engine reports no order.
 */
function dateOrderControl(
  column: PreviewColumn,
  pending: DateOrder | null,
): DateOrderControl | null {
  if (column.dateOrder === null) {
    return null;
  }
  const selected = pending ?? column.dateOrder.order;
  return {
    selectLabel: `Day and month order of column ${column.name}`,
    options: DateOrderSchema.options.map((order) => ({
      value: order,
      label: DATE_ORDER_LABELS[order],
      selected: order === selected,
    })),
    hint: column.dateOrder.ambiguous ? "Day and month could be swapped" : null,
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
