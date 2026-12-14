import { Component } from "@angular/core";
import { RouterOutlet } from "@angular/router";

/** Root of the miniBI desktop app. Shows the route of the current window (see `app.routes.ts`). */
@Component({
  selector: "app-root",
  imports: [RouterOutlet],
  templateUrl: "./app.component.html",
  styleUrl: "./app.component.css",
})
export class AppComponent {}
