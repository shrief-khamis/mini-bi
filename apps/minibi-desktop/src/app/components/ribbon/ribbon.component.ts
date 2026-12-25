import { Component, output } from "@angular/core";

import { ChartType } from "../../models/chart.model";

/**
 * Ribbon at the top of the home screen, split into labelled sections: Data and
 * Charts. Only "Import data" and "Scatter" work so far; the other buttons are
 * disabled.
 *
 * Has no service dependencies: a press on "Import data" is emitted as
 * `importData`, and one on a chart type as `chartChosen`.
 */
@Component({
  selector: "app-ribbon",
  templateUrl: "./ribbon.component.html",
  styleUrl: "./ribbon.component.css",
})
export class RibbonComponent {
  /** Emitted when the user asks to import a file. */
  readonly importData = output<void>();
  /** Emitted with the chart type the user picks. */
  readonly chartChosen = output<ChartType>();
}
