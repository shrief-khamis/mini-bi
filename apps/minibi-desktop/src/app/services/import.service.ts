import { computed, DestroyRef, inject, Injectable, signal } from "@angular/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";

import { ImportStep } from "../models/import.model";
import { Preview, PreviewRows } from "../models/preview.model";
import { EngineService } from "./engine.service";

/**
 * State and behaviour of the import window: receiving a file by drop or picker,
 * loading its preview, and closing the window.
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

  /** Current step: picking a file, or showing its preview. */
  readonly step = this.stepState.asReadonly();
  /** `true` while files are dragged over the window during the pick step. */
  readonly dragging = this.draggingState.asReadonly();
  /** `true` while the engine is reading a file. */
  readonly loading = this.loadingState.asReadonly();
  /** Message for the last failed attempt, or `null`. */
  readonly error = this.errorState.asReadonly();

  /** The preview as typed headers plus rows, for rendering as a table. Null cells stay `null`. */
  readonly previewRows = computed<PreviewRows>(() => {
    const columns = this.previewState()?.columns ?? [];
    const rowCount = columns[0]?.values.length ?? 0;
    return {
      headers: columns.map(({ name, dataType }) => ({ name, dataType })),
      rows: Array.from({ length: rowCount }, (_, row) =>
        columns.map((column) => column.values[row] ?? null),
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

  /** Closes the import window. */
  async close(): Promise<void> {
    await getCurrentWindow().close();
  }

  /** Asks the engine for the preview of `path` and moves to the preview step on success. */
  private async load(path: string): Promise<void> {
    this.errorState.set(null);
    this.loadingState.set(true);
    try {
      const result = await this.engine.previewFile(path);
      if (result.ok) {
        this.previewState.set(result.preview);
        this.stepState.set("preview");
      } else {
        this.errorState.set(result.message);
      }
    } finally {
      this.loadingState.set(false);
    }
  }
}
