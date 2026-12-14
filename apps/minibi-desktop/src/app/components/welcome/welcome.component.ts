import { Component, inject } from "@angular/core";

import {
  ImportWindowService,
  isOpenShortcut,
} from "../../services/import-window.service";

/**
 * Welcome screen shown when miniBI opens: start actions and recent files.
 * "Import data from file…" (or ⌘O / Ctrl+O) opens the import window; the
 * other actions and the recent list are not wired up yet.
 */
@Component({
  selector: "app-welcome",
  templateUrl: "./welcome.component.html",
  styleUrl: "./welcome.component.css",
  host: {
    "(document:keydown)": "onKeydown($event)",
  },
})
export class WelcomeComponent {
  /** Opens or focuses the import window. */
  protected readonly importWindow = inject(ImportWindowService);  /** Opens the import window on the open-file shortcut. */
  protected onKeydown(event: KeyboardEvent): void {
    if (isOpenShortcut(event)) {
      event.preventDefault();
      void this.importWindow.openImportWindow();
    }
  }
}
