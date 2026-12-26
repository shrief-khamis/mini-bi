import { Component, input } from "@angular/core";

import { ChartDrawing, ChartView } from "../../models/chart.model";
import { ChartPlotComponent } from "../chart-plot/chart-plot.component";

/**
 * Area where the current chart is shown: the plot, and below it how many rows
 * it shows and what was left out.
 *
 * Has no service dependencies.
 */
@Component({
  selector: "app-chart-area",
  imports: [ChartPlotComponent],
  templateUrl: "./chart-area.component.html",
  styleUrl: "./chart-area.component.css",
})
export class ChartAreaComponent {
  /** The chart to show, or `null` if there is none. */
  readonly view = input.required<ChartView | null>();
  /** What to draw for the chart, or `null` if none of its rows can be drawn. */
  readonly drawing = input.required<ChartDrawing | null>();
  /** Shows that data is being read, instead of the chart. */
  readonly loading = input(false);
  /** Message shown above the chart, or `null`. */
  readonly error = input<string | null>(null);
}
