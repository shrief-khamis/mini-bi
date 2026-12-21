import { Injectable } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

import {
  CommandErrorSchema,
  ImportOptions,
  PreviewResult,
  PreviewSchema,
} from "../models/preview.model";

/** Shown when the shell answers with something that does not match the contract. */
const UNEXPECTED_RESPONSE = "Unexpected response from the engine.";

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
    let response: unknown;
    try {
      response = await invoke("preview_file", { path, options });
    } catch (error) {
      const parsed = CommandErrorSchema.safeParse(error);
      return {
        ok: false,
        message: parsed.success ? parsed.data.message : UNEXPECTED_RESPONSE,
      };
    }
    const parsed = PreviewSchema.safeParse(response);
    return parsed.success
      ? { ok: true, preview: parsed.data }
      : { ok: false, message: UNEXPECTED_RESPONSE };
  }
}
