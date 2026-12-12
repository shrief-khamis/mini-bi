import { Component } from "@angular/core";
import { WelcomeComponent } from "./welcome/welcome.component";

/** Root shell of the miniBI desktop app. For now it only hosts the welcome screen. */
@Component({
  selector: "app-root",
  imports: [WelcomeComponent],
  templateUrl: "./app.component.html",
  styleUrl: "./app.component.css",
})
export class AppComponent {}
