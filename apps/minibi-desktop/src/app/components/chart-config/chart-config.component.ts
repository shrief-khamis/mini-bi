import { Component, inject, input, OnInit, output } from "@angular/core";

import { ChartPanel, ChartSpec } from "../../models/chart.model";
import { ChartConfigService } from "../../services/chart-config.service";

/**
 * Panel to configure a chart: a column select per field of the chart type, and
 * optional titles. Which fields there are comes from the chart definition.
 *
 * Does not know where it is shown: it depends only on its inputs and its own
 * {@link ChartConfigService}, and emits `confirmed` and `closed`.
 *
 * The draft starts from `panel` once, when the component is created, and later
 * changes of `panel` are ignored. To configure another chart type, the parent
 * must create a new instance.
 */
@Component({
  selector: "app-chart-config",
  providers: [ChartConfigService],
  templateUrl: "./chart-config.component.html",
  styleUrl: "./chart-config.component.css",
})
export class ChartConfigComponent implements OnInit {
  /** Chart type, columns and initial settings. Read once. */
  readonly panel = input.required<ChartPanel>();
  /** Disables confirming, e.g. while the chart's data is being read. */
  readonly busy = input(false);
  /** Emitted with the settings when the user confirms them. */
  readonly confirmed = output<ChartSpec>();
  /** Emitted when the user closes the panel. */
  readonly closed = output<void>();

  /** The draft and the controls that show it. */
  protected readonly config = inject(ChartConfigService);

  /** Starts the draft. */
  ngOnInit(): void {
    this.config.start(this.panel());
  }

  /** Emits the settings if they are complete, instead of submitting the form to a server. */
  protected submit(event: Event): void {
    event.preventDefault();
    const spec = this.config.spec();
    if (spec !== null && !this.busy()) {
      this.confirmed.emit(spec);
    }
  }
}
