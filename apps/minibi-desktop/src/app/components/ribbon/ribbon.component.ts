import { Component, output } from "@angular/core";

/**
 * Ribbon at the top of the home screen, split into labelled sections: Data and
 * Charts. Only "Import data" works so far; the other buttons are disabled.
 *
 * Has no service dependencies: a press on "Import data" is emitted as `importData`.
 */
@Component({
  selector: "app-ribbon",
  templateUrl: "./ribbon.component.html",
  styleUrl: "./ribbon.component.css",
})
export class RibbonComponent {
  /** Emitted when the user asks to import a file. */
  readonly importData = output<void>();
}
