import { Injectable } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import * as z from "zod";

import { Dataset } from "../models/dataset.model";
import {
  CommandErrorSchema,
  ImportOptions,
  PreviewResult,
  PreviewSchema,
} from "../models/preview.model";
import { Query, QueryOutcome, QueryResultSchema } from "../models/query.model";

/** Shown when the shell answers with something that does not match the contract. */
const UNEXPECTED_RESPONSE = "Unexpected response from the engine.";

/** Shown when the columns of a file are no longer the ones that were imported. */
const FILE_CHANGED =
  "The columns of the file have changed since it was imported. Import it again.";

/**
 * Calls the miniBI engine through Tauri commands. Every response is validated
 * against its zod schema; callers never see an unvalidated payload.
 */
@Injectable({ providedIn: "root" })
export class EngineService {
  /**
   * Reads the header and first rows of the CSV file at `path`, reading each
   * column as the type and in the date order chosen in `options`, if any.
   *
   * Never throws: failures come back as `{ ok: false, message }`.
   */
  async previewFile(path: string, options: ImportOptions): Promise<PreviewResult> {
    const response = await this.call("preview_file", { path, options }, PreviewSchema);
    return response.ok ? { ok: true, preview: response.data } : response;
  }

  /**
   * Reads the columns `query` asks for from every row of `dataset`'s file, with
   * the types and date orders fixed when it was imported.
   *
   * Fails if a returned column does not have the name it had at import: the
   * file has changed, and its columns may have moved.
   *
   * Never throws: failures come back as `{ ok: false, message }`.
   */
  async runQuery(dataset: Dataset, query: Query): Promise<QueryOutcome> {
    // Not `dataset.options`: it lacks the detected settings, and the engine
    // would detect them again from the whole file, maybe differently.
    const options: ImportOptions = {
      columnTypes: dataset.columns.map((column) => column.dataType),
      dateOrders: dataset.columns.map((column) => column.dateOrder),
    };
    const response = await this.call(
      "run_query",
      { path: dataset.path, options, query },
      QueryResultSchema,
    );
    if (!response.ok) {
      return response;
    }
    const result = response.data;
    if (result.columns.length !== query.columns.length) {
      return { ok: false, message: UNEXPECTED_RESPONSE };
    }
    const sameNames = result.columns.every(
      (column, i) => column.name === dataset.columns[query.columns[i]]?.name,
    );
    return sameNames ? { ok: true, result } : { ok: false, message: FILE_CHANGED };
  }

  /**
   * Invokes a Tauri command and validates its response against `schema`.
   *
   * Never throws: a command error comes back with its message, and anything
   * that does not match the contract with a generic one.
   */
  private async call<T>(
    command: string,
    args: Record<string, unknown>,
    schema: z.ZodType<T>,
  ): Promise<{ ok: true; data: T } | { ok: false; message: string }> {
    let response: unknown;
    try {
      response = await invoke(command, args);
    } catch (error) {
      const parsed = CommandErrorSchema.safeParse(error);
      return {
        ok: false,
        message: parsed.success ? parsed.data.message : UNEXPECTED_RESPONSE,
      };
    }
    const parsed = schema.safeParse(response);
    return parsed.success
      ? { ok: true, data: parsed.data }
      : { ok: false, message: UNEXPECTED_RESPONSE };
  }
}
