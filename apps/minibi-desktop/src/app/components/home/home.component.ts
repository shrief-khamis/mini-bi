import { Component, inject } from "@angular/core";

import { ChartService } from "../../services/chart.service";
import { DatasetService } from "../../services/dataset.service";
import { ImportWindowService } from "../../services/import-window.service";
import { ChartAreaComponent } from "../chart-area/chart-area.component";
import { ChartConfigComponent } from "../chart-config/chart-config.component";
import { ColumnListComponent } from "../column-list/column-list.component";
import { RibbonComponent } from "../ribbon/ribbon.component";

/**
 * Home screen, shown once a dataset is imported: the ribbon, the dataset's
 * file name and columns, and the chart area. "Import data" (or ⌘O / Ctrl+O)
 * opens the import window to replace the dataset, and choosing a chart type
 * opens the configuration panel next to the chart area.
 */
@Component({
  selector: "app-home",
  imports: [ChartAreaComponent, ChartConfigComponent, ColumnListComponent, RibbonComponent],
  templateUrl: "./home.component.html",
  styleUrl: "./home.component.css",
  host: {
    "(document:keydown)": "importWindow.handleShortcut($event)",
  },
})
export class HomeComponent {
  /** The imported dataset. */
  protected readonly datasets = inject(DatasetService);
  /** The current chart and its configuration panel. */
  protected readonly charts = inject(ChartService);
  /** Opens or focuses the import window. */
  protected readonly importWindow = inject(ImportWindowService);
}
