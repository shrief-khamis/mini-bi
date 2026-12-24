import { Component, inject, OnInit } from "@angular/core";

import { ImportService } from "../../services/import.service";
import { PreviewTableComponent } from "../preview-table/preview-table.component";

/**
 * Content of the "Import data" window. First a drop area that fills the
 * window (drop a file anywhere, or click to pick one), then a preview of the
 * file, where each column's type and date order can be changed, with an OK
 * button. OK sends the dataset to the main window and closes this one; Escape
 * closes it without importing.
 */
@Component({
  selector: "app-import",
  imports: [PreviewTableComponent],
  providers: [ImportService],
  templateUrl: "./import.component.html",
  styleUrl: "./import.component.css",
  host: {
    "(document:keydown.escape)": "importer.close()",
  },
})
export class ImportComponent implements OnInit {
  /** State and actions of the import window. */
  protected readonly importer = inject(ImportService);

  /** Starts listening for dropped files. */
  ngOnInit(): void {
    this.importer.start();
  }
}
