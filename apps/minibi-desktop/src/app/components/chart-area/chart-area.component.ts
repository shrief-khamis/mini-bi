import { Component, input } from "@angular/core";

import { ChartView } from "../../models/chart.model";

/**
 * Area where the current chart is shown. Charts are not drawn yet: it shows
 * the chart's titles, how many rows can be drawn, and what was left out.
 *
 * Has no service dependencies.
 */
@Component({
  selector: "app-chart-area",
  templateUrl: "./chart-area.component.html",
  styleUrl: "./chart-area.component.css",
})
export class ChartAreaComponent {
  /** The chart to show, or `null` if there is none. */
  readonly view = input.required<ChartView | null>();
  /** Shows that data is being read, instead of the chart. */
  readonly loading = input(false);
  /** Message shown above the chart, or `null`. */
  readonly error = input<string | null>(null);
}
