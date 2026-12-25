import * as z from "zod";

import { ConflictSchema } from "./preview.model";

/** What to read from a dataset. Mirrors the engine's `Query`. */
export interface Query {
  /**
   * 0-based positions of the columns to return, in the order wanted. Positions
   * rather than names, because names can repeat.
   */
  columns: number[];
}

/** Fields every result column has, whatever its type. */
const resultColumnFields = {
  name: z.string(),
  conflictCount: z.number().int().nonnegative(),
  conflictExamples: z.array(ConflictSchema),
};

/**
 * One column of a query result. Mirrors the engine's `ResultColumn`.
 *
 * `dataType` tells which kind of `values` the column holds. They are in row
 * order; `null` is a null value (an empty cell, or a conflict). Dates look like
 * `2024-01-31` and timestamps like `2024-01-31 10:20:30`, with a fraction if it
 * is not zero. `conflictCount` counts the cells that became null because they
 * did not fit `dataType`; `conflictExamples` holds the first few of them.
 */
export const ResultColumnSchema = z.discriminatedUnion("dataType", [
  z.object({
    ...resultColumnFields,
    dataType: z.enum(["integer", "float"]),
    // Not `.int()` for integers: it rejects those beyond ±2^53, which are
    // accepted here with a loss of precision.
    values: z.array(z.number().nullable()),
  }),
  z.object({
    ...resultColumnFields,
    dataType: z.literal("boolean"),
    values: z.array(z.boolean().nullable()),
  }),
  z.object({
    ...resultColumnFields,
    dataType: z.enum(["date", "timestamp", "text"]),
    values: z.array(z.string().nullable()),
  }),
]);

/**
 * Success payload of the `run_query` command. Mirrors the engine's `QueryResult`.
 *
 * `columns` are in the order the query asked for, and line up row by row.
 */
export const QueryResultSchema = z.object({
  columns: z.array(ResultColumnSchema),
  /** Number of data rows in the file, rows with nulls included. */
  rowCount: z.number().int().nonnegative(),
});

/** A column of a query result. */
export type ResultColumn = z.infer<typeof ResultColumnSchema>;
/** Typed values of the queried columns, as returned by `run_query`. */
export type QueryResult = z.infer<typeof QueryResultSchema>;

/** Outcome of running a query: its result, or a message to show. */
export type QueryOutcome =
  | { ok: true; result: QueryResult }
  | { ok: false; message: string };
