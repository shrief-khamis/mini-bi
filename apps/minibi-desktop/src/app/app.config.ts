import {
  ApplicationConfig,
  provideBrowserGlobalErrorListeners,
} from "@angular/core";
import { provideRouter, withHashLocation } from "@angular/router";

import { routes } from "./app.routes";

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    // Hash URLs (`#/import`) let a window open a route in a production build,
    // where Tauri serves static files with no server-side route fallback.
    provideRouter(routes, withHashLocation()),
  ],
};
