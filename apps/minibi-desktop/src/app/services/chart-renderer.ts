import { ChartDrawing } from "../models/chart.model";

/**
 * Draws charts into an element of the page. The only way the app reaches a
 * charting library: each library has its own implementation, and
 * `app.config.ts` chooses the one in use.
 */
export abstract class ChartRenderer {
  /**
   * Draws `drawing` in `host`, or updates the chart already drawn there. The
   * chart follows the size of `host` from then on, and takes its colours and
   * font from the CSS tokens that apply to `host` at the time of the call.
   *
   * The library may still have to load. If `draw` or {@link clear} is called
   * for the same `host` meanwhile, this call draws nothing and resolves.
   *
   * Rejects if the library can't be loaded or fails to draw. Calling it again
   * tries again.
   */
  abstract draw(host: HTMLElement, drawing: ChartDrawing): Promise<void>;

  /**
   * Removes the chart drawn in `host` and cancels any `draw` still waiting. Does
   * nothing if there is neither.
   */
  abstract clear(host: HTMLElement): void;
}
