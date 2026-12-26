import { inject, Injectable, OnDestroy, signal } from "@angular/core";

import { ChartDrawing } from "../models/chart.model";
import { ChartRenderer } from "./chart-renderer";

/**
 * Keeps one plot up to date: draws it, draws it again when the system switches
 * between light and dark mode, and clears it at the end.
 *
 * Provide it in the plot component's `providers`, so it lives as long as the
 * element it draws in.
 */
@Injectable()
export class ChartPlotService implements OnDestroy {
  private readonly renderer = inject(ChartRenderer);
  private readonly darkMode = window.matchMedia("(prefers-color-scheme: dark)");

  /** What is shown, or about to be. A new object for every attempt to draw. */
  private current: { host: HTMLElement; drawing: ChartDrawing } | null = null;
  private readonly failedState = signal(false);

  /** `true` if the last attempt to draw failed, which leaves the host empty. */
  readonly failed = this.failedState.asReadonly();

  constructor() {
    this.darkMode.addEventListener("change", this.redraw);
  }

  /**
   * Draws `drawing` in `host`, replacing what it shows. If the previous drawing
   * is still waiting for the library to load, it is skipped.
   */
  async show(host: HTMLElement, drawing: ChartDrawing): Promise<void> {
    const attempt = { host, drawing };
    this.current = attempt;
    this.failedState.set(false);
    try {
      await this.renderer.draw(host, drawing);
    } catch (error) {
      // A later attempt reports its own outcome.
      if (this.current !== attempt) {
        return;
      }
      console.error("Could not draw the chart", error);
      this.renderer.clear(host);
      this.failedState.set(true);
    }
  }

  /** Clears the plot and stops following the colour scheme. */
  ngOnDestroy(): void {
    this.darkMode.removeEventListener("change", this.redraw);
    if (this.current !== null) {
      this.renderer.clear(this.current.host);
      this.current = null;
    }
  }

  /** Draws the same chart again, with the colours now in effect. */
  private readonly redraw = (): void => {
    if (this.current !== null) {
      void this.show(this.current.host, this.current.drawing);
    }
  };
}
