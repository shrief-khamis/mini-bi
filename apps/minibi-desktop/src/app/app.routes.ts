import { Routes } from "@angular/router";

import { ImportComponent } from "./components/import/import.component";
import { WelcomeComponent } from "./components/welcome/welcome.component";

/**
 * Routes of the app. Each Tauri window loads the same app on its own route:
 * the main window on `""`, the import window on `"import"`.
 */
export const routes: Routes = [
  { path: "", component: WelcomeComponent },
  { path: "import", component: ImportComponent, title: "Import data" },
];
