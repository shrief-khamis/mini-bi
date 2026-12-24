import { Component, input } from "@angular/core";

import { ColumnItem } from "../../models/dataset.model";

/**
 * List of a dataset's columns, each with its label and type. Scrolls inside
 * its own box, and long labels are cut off with the full label as the title.
 *
 * Has no service dependencies.
 */
@Component({
  selector: "app-column-list",
  templateUrl: "./column-list.component.html",
  styleUrl: "./column-list.component.css",
})
export class ColumnListComponent {
  /** Columns to show, in file order. */
  readonly columns = input.required<ColumnItem[]>();
}
