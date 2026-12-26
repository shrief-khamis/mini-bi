import { afterRenderEffect, Component, ElementRef, inject, input, viewChild } from "@angular/core";

import { ChartDrawing } from "../../models/chart.model";
import { ChartPlotService } from "../../services/chart-plot.service";

/**
 * Draws a chart, filling the size its parent gives it. Only owns the element
 * the chart is drawn in: {@link ChartPlotService} does the drawing.
 *
 * The parent gives it an accessible name.
 */
@Component({
  selector: "app-chart-plot",
  providers: [ChartPlotService],
  templateUrl: "./chart-plot.component.html",
  styleUrl: "./chart-plot.component.css",
  // Not `img`, which would hide the toolbar's buttons from assistive technology.
  host: { role: "group" },
})
export class ChartPlotComponent {
  /** The chart to draw. */
  readonly drawing = input.required<ChartDrawing>();

  /** Draws the chart, and knows whether that failed. */
  protected readonly plot = inject(ChartPlotService);
  private readonly canvas = viewChild.required<ElementRef<HTMLElement>>("canvas");

  constructor() {
    afterRenderEffect(() => {
      void this.plot.show(this.canvas().nativeElement, this.drawing());
    });
  }
}
