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
 * they did not fit `dataType`.
 */
export const PreviewColumnSchema = z.object({
  name: z.string(),
  dataType: DataTypeSchema,
  inferredType: DataTypeSchema,
  values: z.array(z.string().nullable()),
  conflicts: z.array(ConflictSchema),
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
]);

/** Error payload of a failed command. `message` is meant for the user. */
export const CommandErrorSchema = z.object({
  kind: CommandErrorKindSchema,
  message: z.string(),
});

/** Type of a column. */
export type DataType = z.infer<typeof DataTypeSchema>;
/** A cell that did not fit its column's chosen type. */
export type Conflict = z.infer<typeof ConflictSchema>;
/** A column of a preview. */
export type PreviewColumn = z.infer<typeof PreviewColumnSchema>;
/** Header and first rows of a file, as returned by `preview_file`. */
export type Preview = z.infer<typeof PreviewSchema>;
/** Error returned by a command. */
export type CommandError = z.infer<typeof CommandErrorSchema>;

/** Outcome of asking the engine for a preview: the preview, or a message to show. */
export type PreviewResult =
  | { ok: true; preview: Preview }
  | { ok: false; message: string };

/**
 * Options sent with `preview_file`. Mirrors the engine's `ImportOptions`.
 *
 * `columnTypes[i]` is the type chosen for column `i`; `null`, or an index past
 * the end, keeps the inferred type.
 */
export interface ImportOptions {
  columnTypes: (DataType | null)[];
}

/** One entry of a column's type select. */
export interface TypeOption {
  value: DataType;
  /** Text shown, e.g. `integer (detected)` for the inferred type. */
  label: string;
  /** `true` for the type the select shows. */
  selected: boolean;
}

/** Header cell of a preview table: the column name, its type select, and its conflict count. */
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
