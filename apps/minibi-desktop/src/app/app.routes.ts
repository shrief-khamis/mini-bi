import { inject } from "@angular/core";
import { CanActivateFn, Router, Routes } from "@angular/router";

import { HomeComponent } from "./components/home/home.component";
import { ImportComponent } from "./components/import/import.component";
import { WelcomeComponent } from "./components/welcome/welcome.component";
import { DatasetService } from "./services/dataset.service";

/**
 * Redirects to the welcome screen when there is no dataset. The dataset lives
 * only in memory, so it is gone after a reload of the home screen.
 */
const requireDataset: CanActivateFn = () =>
  inject(DatasetService).dataset() !== null || inject(Router).createUrlTree(["/"]);

/**
 * Routes of the app. Each Tauri window loads the same app on its own route:
 * the main window on `""` (welcome), moving to `"home"` once a dataset is
 * imported, and the import window on `"import"`.
 */
export const routes: Routes = [
  { path: "", component: WelcomeComponent },
  { path: "home", component: HomeComponent, canActivate: [requireDataset] },
  { path: "import", component: ImportComponent, title: "Import data" },
];
