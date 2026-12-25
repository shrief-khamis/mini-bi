// Namespace import, as the zod docs recommend: `import { z }` defeats tree-shaking and
// pulls all of zod (about 440 kB) into the bundle.
import * as z from "zod";

/** Type of a column, inferred by the engine or chosen by the user. Mirrors the engine's `DataType`. */
export const DataTypeSchema = z.enum([
  "boolean",
  "integer",
  "float",
  "date",
  "timestamp",
  "text",
]);

/**
 * Which number comes first in a date written as two numbers and a year, such as
 * `05/01/2024`. Mirrors the engine's `DateOrder`.
 */
export const DateOrderSchema = z.enum(["dayFirst", "monthFirst"]);

/**
 * The day and month order a column was read with. Mirrors the engine's `DateOrderInfo`.
 *
 * `ambiguous` is `true` if the values fit both orders equally well, so `order`
 * is only the default.
 */
export const DateOrderInfoSchema = z.object({
  order: DateOrderSchema,
  ambiguous: z.boolean(),
});

/**
 * A cell that had text in the file but did not fit the type chosen for its
 * column, so the engine read it as null. Mirrors the engine's `Conflict`.
 *
 * `row` is the 0-based data row index; `value` is the cell's original text.
 */
export const ConflictSchema = z.object({
  row: z.number().int().nonnegative(),
  value: z.string(),
});

/**
 * One column of a preview. Mirrors the engine's `PreviewColumn`.
 *
 * `dataType` is the type in effect (the chosen one, else the inferred one);
 * `inferredType` is what the engine detected. `values` are in row order and
 * already formatted as text by the engine; `null` is a null value (an empty
 * cell, or a conflict). `conflicts` lists the cells that became null because
 * they did not fit `dataType`. `dateOrder` is the day and month order in
 * effect, or `null` if it makes no difference to the column.
 */
export const PreviewColumnSchema = z.object({
  name: z.string(),
  dataType: DataTypeSchema,
  inferredType: DataTypeSchema,
  values: z.array(z.string().nullable()),
  conflicts: z.array(ConflictSchema),
  dateOrder: DateOrderInfoSchema.nullable(),
});

/** Success payload of the `preview_file` command. Mirrors the engine's `Preview`. */
export const PreviewSchema = z.object({
  columns: z.array(PreviewColumnSchema),
  /** `true` if the file has more rows than were returned. */
  truncated: z.boolean(),
});

/** Error categories the desktop shell can report. */
export const CommandErrorKindSchema = z.enum([
  "notFound",
  "io",
  "unsupportedFormat",
  "emptyFile",
  "parse",
  "invalidUtf8",
  "columnNotFound",
]);

/** Error payload of a failed command. `message` is meant for the user. */
export const CommandErrorSchema = z.object({
  kind: CommandErrorKindSchema,
  message: z.string(),
});

/**
 * Options sent with `preview_file` and `run_query`. Mirrors the engine's `ImportOptions`.
 *
 * `columnTypes[i]` is the type chosen for column `i`; `null`, or an index past
 * the end, keeps the inferred type. `dateOrders[i]` is the day and month order
 * chosen for column `i`; `null`, or an index past the end, lets the engine work
 * it out.
 */
export const ImportOptionsSchema = z.object({
  columnTypes: z.array(DataTypeSchema.nullable()),
  dateOrders: z.array(DateOrderSchema.nullable()),
});

/** Type of a column. */
export type DataType = z.infer<typeof DataTypeSchema>;
/** Order of day and month in dates written with numbers. */
export type DateOrder = z.infer<typeof DateOrderSchema>;
/** A cell that did not fit its column's chosen type. */
export type Conflict = z.infer<typeof ConflictSchema>;
/** A column of a preview. */
export type PreviewColumn = z.infer<typeof PreviewColumnSchema>;
/** Header and first rows of a file, as returned by `preview_file`. */
export type Preview = z.infer<typeof PreviewSchema>;
/** Types and date orders chosen by the user, per column. */
export type ImportOptions = z.infer<typeof ImportOptionsSchema>;
/** Error returned by a command. */
export type CommandError = z.infer<typeof CommandErrorSchema>;

/** Outcome of asking the engine for a preview: the preview, or a message to show. */
export type PreviewResult =
  | { ok: true; preview: Preview }
  | { ok: false; message: string };

/** One entry of a column's type select. */
export interface TypeOption {
  value: DataType;
  /** Text shown, e.g. `integer (detected)` for the inferred type. */
  label: string;
  /** `true` for the type the select shows. */
  selected: boolean;
}

/** One entry of a column's date order select. */
export interface DateOrderOption {
  value: DateOrder;
  /** Text shown, e.g. `day first`. */
  label: string;
  /** `true` for the order the select shows. */
  selected: boolean;
}

/** Date order select of a column, and the hint shown under it. */
export interface DateOrderControl {
  /** Accessible label of the select, e.g. `Day and month order of column due`. */
  selectLabel: string;
  /** Entries of the select, one per order. */
  options: DateOrderOption[];
  /** Warning that the order is only a default, or `null` when it is settled. */
  hint: string | null;
}

/**
 * Header cell of a preview table: the column name, its type select, its date
 * order select if the order matters, and its conflict count.
 */
export interface PreviewHeader {
  name: string;
  /** Type in effect for the column. */
  dataType: DataType;
  /** Type the engine detected. */
  inferredType: DataType;
  /** Accessible label of the type select, e.g. `Type of column id`. */
  selectLabel: string;
  /** Entries of the type select, one per type. */
  options: TypeOption[];
  /** Date order select, or `null` when the order makes no difference to the column. */
  dateOrder: DateOrderControl | null;
  /** E.g. `2 values became null`, or `null` when the column has no conflicts. */
  conflictMessage: string | null;
}

/**
 * One cell of a preview table: a value, an empty cell, or the original text of
 * a cell that did not fit its column's type, with the reason to show.
 */
export type PreviewCell =
  | { kind: "value"; text: string }
  | { kind: "null" }
  | { kind: "conflict"; text: string; reason: string };

/** A preview laid out row by row, ready to render as an HTML table. */
export interface PreviewRows {
  headers: PreviewHeader[];
  rows: PreviewCell[][];
}

/** Emitted when the user picks a type for the column at `index`. */
export interface ColumnTypeChange {
  index: number;
  type: DataType;
}

/** Emitted when the user picks a day and month order for the column at `index`. */
export interface DateOrderChange {
  index: number;
  order: DateOrder;
}
