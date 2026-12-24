import { Component, inject } from "@angular/core";

import { ImportWindowService } from "../../services/import-window.service";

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
    "(document:keydown)": "importWindow.handleShortcut($event)",
  },
})
export class WelcomeComponent {
  /** Opens or focuses the import window. */
  protected readonly importWindow = inject(ImportWindowService);
}
