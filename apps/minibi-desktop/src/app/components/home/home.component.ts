import { Component, inject } from "@angular/core";

import { DatasetService } from "../../services/dataset.service";
import { ImportWindowService } from "../../services/import-window.service";
import { ColumnListComponent } from "../column-list/column-list.component";
import { RibbonComponent } from "../ribbon/ribbon.component";

/**
 * Home screen, shown once a dataset is imported: the ribbon, the dataset's
 * file name and columns, and the area where the chart will go. "Import data"
 * (or ⌘O / Ctrl+O) opens the import window to replace the dataset.
 */
@Component({
  selector: "app-home",
  imports: [ColumnListComponent, RibbonComponent],
  templateUrl: "./home.component.html",
  styleUrl: "./home.component.css",
  host: {
    "(document:keydown)": "importWindow.handleShortcut($event)",
  },
})
export class HomeComponent {
  /** The imported dataset. */
  protected readonly datasets = inject(DatasetService);
  /** Opens or focuses the import window. */
  protected readonly importWindow = inject(ImportWindowService);
}
