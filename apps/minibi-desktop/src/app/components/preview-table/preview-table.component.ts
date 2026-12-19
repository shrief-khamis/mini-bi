import { Component, input, output } from "@angular/core";

import { ColumnTypeChange, PreviewRows } from "../../models/preview.model";

/**
 * Table of a file preview: a sticky header row with each column's name, a
 * select for its type and its conflict count, then the data rows. Cells that
 * did not fit their column's type show their original text struck through.
 *
 * Has no service dependencies: type choices are emitted as `typeChange`.
 */
@Component({
  selector: "app-preview-table",
  templateUrl: "./preview-table.component.html",
  styleUrl: "./preview-table.component.css",
})
export class PreviewTableComponent {
  /** Headers and rows to show. */
  readonly data = input.required<PreviewRows>();
  /** Disables the type selects, e.g. while the preview is being re-read. */
  readonly disabled = input(false);
  /** Emitted when the user picks a type for a column. */
  readonly typeChange = output<ColumnTypeChange>();
}
