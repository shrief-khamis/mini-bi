import { Component, inject } from "@angular/core";
import { RouterOutlet } from "@angular/router";

import { DatasetService } from "./services/dataset.service";

/**
 * Root of the miniBI desktop app. Shows the route of the current window (see
 * `app.routes.ts`) and starts receiving imported datasets, which can arrive on
 * any screen of the main window.
 */
@Component({
  selector: "app-root",
  imports: [RouterOutlet],
  templateUrl: "./app.component.html",
  styleUrl: "./app.component.css",
})
export class AppComponent {
  constructor() {
    inject(DatasetService).start();
  }
}
