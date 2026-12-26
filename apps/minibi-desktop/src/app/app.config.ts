import {
  ApplicationConfig,
  provideBrowserGlobalErrorListeners,
} from "@angular/core";
import { provideRouter, withHashLocation } from "@angular/router";

import { routes } from "./app.routes";
import { ChartRenderer } from "./services/chart-renderer";
import { PlotlyChartRenderer } from "./services/plotly-chart-renderer";

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    // Hash URLs (`#/import`) let a window open a route in a production build,
    // where Tauri serves static files with no server-side route fallback.
    provideRouter(routes, withHashLocation()),
    // The library that draws the charts is chosen here, and nowhere else.
    { provide: ChartRenderer, useClass: PlotlyChartRenderer },
  ],
};
