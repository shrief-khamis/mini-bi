// Namespace import, as the zod docs recommend: `import { z }` defeats tree-shaking and
// pulls all of zod (about 440 kB) into the bundle.
import * as z from "zod";

/** Type of a column, as inferred by the engine. Mirrors the engine's `DataType`. */
export const DataTypeSchema = z.enum([
  "boolean",
  "integer",
  "float",
  "date",
  "timestamp",
  "text",
]);

/**
 * One column of a preview. Mirrors the engine's `PreviewColumn`.
 *
 * `values` are in row order and already formatted as text by the engine;
 * `null` is a null value (an empty cell).
 */
export const PreviewColumnSchema = z.object({
  name: z.string(),
  dataType: DataTypeSchema,
  values: z.array(z.string().nullable()),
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

/** Header cell of a preview table: the column name and its type. */
export interface PreviewHeader {
  name: string;
  dataType: DataType;
}

/** A preview laid out row by row, ready to render as an HTML table. `null` is a null cell. */
export interface PreviewRows {
  headers: PreviewHeader[];
  rows: (string | null)[][];
}
