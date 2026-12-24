import * as z from "zod";

import {
  DataType,
  DataTypeSchema,
  DateOrderSchema,
  ImportOptionsSchema,
} from "./preview.model";

/**
 * One column of an imported dataset, with the type and date order fixed when
 * the import was confirmed.
 *
 * `dateOrder` is the day and month order in effect, or `null` if it makes no
 * difference to the column.
 */
export const DatasetColumnSchema = z.object({
  name: z.string(),
  dataType: DataTypeSchema,
  dateOrder: DateOrderSchema.nullable(),
});

/**
 * An imported file: a description of how to read it, not its data. Sent from
 * the import window to the main window.
 *
 * `options` holds only what the user chose, so detected settings can still be
 * told apart from chosen ones; `columns` holds the final settings of every
 * column, in file order. Names can repeat, so a column is identified by its
 * position.
 */
export const DatasetSchema = z.object({
  path: z.string(),
  options: ImportOptionsSchema,
  columns: z.array(DatasetColumnSchema),
});

/** A column of an imported dataset. */
export type DatasetColumn = z.infer<typeof DatasetColumnSchema>;
/** An imported file and how to read it. */
export type Dataset = z.infer<typeof DatasetSchema>;

/** One entry of the column list. */
export interface ColumnItem {
  /** 0-based position of the column in the file. */
  index: number;
  /** Text shown, e.g. `amount`, or `amount (column 5)` if the name repeats. */
  label: string;
  dataType: DataType;
}
