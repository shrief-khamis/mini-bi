// Namespace import, as the zod docs recommend: `import { z }` defeats tree-shaking and
// pulls all of zod (about 440 kB) into the bundle.
import * as z from "zod";

/** One named column of a preview, values in row order. Mirrors the engine's `Column`. */
export const ColumnSchema = z.object({
  name: z.string(),
  values: z.array(z.string()),
});

/** A table stored column by column. Mirrors the engine's `Table`. */
export const TableSchema = z.object({
  columns: z.array(ColumnSchema),
});

/** Success payload of the `preview_file` command. */
export const PreviewSchema = z.object({
  table: TableSchema,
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

/** A column of a preview. */
export type Column = z.infer<typeof ColumnSchema>;
/** Header and first rows of a file, as returned by `preview_file`. */
export type Preview = z.infer<typeof PreviewSchema>;
/** Error returned by a command. */
export type CommandError = z.infer<typeof CommandErrorSchema>;

/** Outcome of asking the engine for a preview: the preview, or a message to show. */
export type PreviewResult =
  | { ok: true; preview: Preview }
  | { ok: false; message: string };

/** A preview laid out row by row, ready to render as an HTML table. */
export interface PreviewRows {
  headers: string[];
  rows: string[][];
}
