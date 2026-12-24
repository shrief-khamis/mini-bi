import { Injectable } from "@angular/core";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";

/** Label of the import window. Must match `src-tauri/capabilities/import.json`. */
const IMPORT_WINDOW_LABEL = "import";

/** Label of the main window, which owns the import window and receives imported datasets. */
export const MAIN_WINDOW_LABEL = "main";

/** Starting size of the import window, in logical pixels. */
const IMPORT_WINDOW_SIZE = { width: 720, height: 520 };

/**
 * Logical position that centres a window of `width` × `height` over `parent`.
 *
 * Tauri's `center` option centres on the primary display, not on the parent,
 * so with several monitors the window could open on a different screen.
 */
async function centeredOver(
  parent: WebviewWindow,
  width: number,
  height: number,
): Promise<{ x: number; y: number }> {
  const [position, size, scale] = await Promise.all([
    parent.outerPosition(),
    parent.outerSize(),
    parent.scaleFactor(),
  ]);
  // Position and size are physical pixels on the parent's monitor; window options are logical.
  return {
    x: Math.round(position.x / scale + (size.width / scale - width) / 2),
    y: Math.round(position.y / scale + (size.height / scale - height) / 2),
  };
}

/**
 * Returns `true` for the "Import data from file" shortcut: ⌘O on macOS,
 * Ctrl+O elsewhere. ⇧⌘O is a different shortcut, so Shift must not be held.
 */
function isOpenShortcut(event: KeyboardEvent): boolean {
  return (
    (event.metaKey || event.ctrlKey) &&
    !event.shiftKey &&
    !event.altKey &&
    event.key.toLowerCase() === "o"
  );
}

/** Opens the import window, or focuses it if it is already open. */
@Injectable({ providedIn: "root" })
export class ImportWindowService {
  /** Set while a window is being created, so a quick second request does not create another. */
  private opening = false;

  /** Opens the import window if `event` is the open-file shortcut; ignores any other key. */
  handleShortcut(event: KeyboardEvent): void {
    if (isOpenShortcut(event)) {
      event.preventDefault();
      void this.openImportWindow();
    }
  }

  /** Opens the "Import data" window in front of the main window, or focuses the existing one. */
  async openImportWindow(): Promise<void> {
    if (this.opening) {
      return;
    }
    this.opening = true;
    try {
      const existing = await WebviewWindow.getByLabel(IMPORT_WINDOW_LABEL);
      if (existing) {
        await existing.setFocus();
        return;
      }
      const main = await WebviewWindow.getByLabel(MAIN_WINDOW_LABEL);
      const position = main
        ? await centeredOver(
            main,
            IMPORT_WINDOW_SIZE.width,
            IMPORT_WINDOW_SIZE.height,
          )
        : undefined;
      const window = new WebviewWindow(IMPORT_WINDOW_LABEL, {
        // Hash route: works in dev and in a production build without a server-side fallback.
        url: "/#/import",
        title: "Import data",
        ...IMPORT_WINDOW_SIZE,
        ...(position ?? { center: true }),
        resizable: true,
        parent: MAIN_WINDOW_LABEL,
      });
      await new Promise<void>((resolve) => {
        void window.once("tauri://created", () => resolve());
        void window.once("tauri://error", (event) => {
          console.error("Could not open the import window", event.payload);
          resolve();
        });
      });
    } finally {
      this.opening = false;
    }
  }
}
