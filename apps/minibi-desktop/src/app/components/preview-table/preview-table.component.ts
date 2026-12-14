import { Component, input } from "@angular/core";

import { PreviewRows } from "../../models/preview.model";

/** Read-only table of a file preview: a sticky header row with each column's type, and the data rows. */
@Component({
  selector: "app-preview-table",
  templateUrl: "./preview-table.component.html",
  styleUrl: "./preview-table.component.css",
})
export class PreviewTableComponent {
  /** Header and rows to show. */
  readonly data = input.required<PreviewRows>();
}
