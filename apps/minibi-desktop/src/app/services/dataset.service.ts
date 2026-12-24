import { computed, inject, Injectable, signal } from "@angular/core";
import { Router } from "@angular/router";
import { isTauri } from "@tauri-apps/api/core";
import { emitTo } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

import { ColumnItem, Dataset, DatasetColumn, DatasetSchema } from "../models/dataset.model";
import { MAIN_WINDOW_LABEL } from "./import-window.service";

/** Event that carries a confirmed import from the import window to the main window. */
const DATASET_IMPORTED_EVENT = "dataset-imported";

/**
 * The imported dataset, and its handoff between windows.
 *
 * Each window has its own instance of this service, so the import window calls
 * {@link send} and the main window, after {@link start}, receives the dataset
 * and shows the home screen. Only the main window's {@link dataset} is ever set.
 */
@Injectable({ providedIn: "root" })
export class DatasetService {
  private readonly router = inject(Router);

  private readonly datasetState = signal<Dataset | null>(null);

  /** The current dataset, or `null` until something is imported. */
  readonly dataset = this.datasetState.asReadonly();

  /** Name of the imported file without its folder, or an empty string without a dataset. */
  readonly fileName = computed(() => this.dataset()?.path.split(/[/\\]/).at(-1) ?? "");

  /** The dataset's columns in file order, labelled for display. */
  readonly columnItems = computed(() => columnItems(this.dataset()?.columns ?? []));

  /** Sends `dataset` to the main window. Rejects if the event could not be emitted. */
  async send(dataset: Dataset): Promise<void> {
    await emitTo(MAIN_WINDOW_LABEL, DATASET_IMPORTED_EVENT, dataset);
  }

  /**
   * Starts receiving datasets. Call once, when the app starts. Does nothing
   * outside Tauri or in any window other than the main one.
   */
  start(): void {
    if (!isTauri()) {
      return;
    }
    const current = getCurrentWebviewWindow();
    if (current.label !== MAIN_WINDOW_LABEL) {
      return;
    }
    // Not the global `listen`, which also receives events meant for other windows.
    // Never unlistened: it is needed for as long as the window exists.
    current
      .listen<unknown>(DATASET_IMPORTED_EVENT, (event) => this.receive(event.payload))
      .catch((error: unknown) => {
        console.error("Could not listen for imported datasets", error);
      });
  }

  /** Replaces the dataset with `payload` and shows the home screen. An invalid payload is only logged. */
  private receive(payload: unknown): void {
    const parsed = DatasetSchema.safeParse(payload);
    if (!parsed.success) {
      console.error("Received an invalid dataset", parsed.error);
      return;
    }
    this.datasetState.set(parsed.data);
    // Replaces the URL so that going back does not return to the welcome screen.
    void this.router.navigateByUrl("/home", { replaceUrl: true });
  }
}

/**
 * Display entries for `columns`. A repeated name also shows its 1-based
 * position, and an empty name is replaced by it.
 */
function columnItems(columns: DatasetColumn[]): ColumnItem[] {
  const counts = new Map<string, number>();
  for (const { name } of columns) {
    counts.set(name, (counts.get(name) ?? 0) + 1);
  }
  return columns.map(({ name, dataType }, index) => {
    let label = name;
    if (name === "") {
      label = `Column ${index + 1}`;
    } else if ((counts.get(name) ?? 0) > 1) {
      label = `${name} (column ${index + 1})`;
    }
    return { index, label, dataType };
  });
}
