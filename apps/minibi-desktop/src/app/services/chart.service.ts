import { computed, inject, Injectable, linkedSignal, WritableSignal } from "@angular/core";

import {
  Chart,
  ChartDefinition,
  ChartPanel,
  ChartSpec,
  ChartType,
  ChartView,
} from "../models/chart.model";
import { ColumnItem } from "../models/dataset.model";
import { QueryResult, ResultColumn } from "../models/query.model";
import { CHART_DEFINITIONS, effectiveTitles } from "./chart-definitions";
import { DatasetService } from "./dataset.service";
import { EngineService } from "./engine.service";

/** Longest conflict example shown in full, in characters. */
const EXAMPLE_LENGTH = 40;

/** Joins examples as in `"1.5", "x" and "N/A"`. */
const LIST_FORMAT = new Intl.ListFormat("en-GB", { type: "conjunction" });

/**
 * The current chart, and the configuration panel used to create or change it.
 *
 * There is one chart at a time. All state belongs to the current dataset:
 * importing a file closes the panel and clears the chart.
 */
@Injectable({ providedIn: "root" })
export class ChartService {
  private readonly datasets = inject(DatasetService);
  private readonly engine = inject(EngineService);

  private readonly panelState = this.perDataset<ChartPanel | null>(null);
  private readonly chartState = this.perDataset<Chart | null>(null);
  private readonly loadingState = this.perDataset(false);
  private readonly errorState = this.perDataset<string | null>(null);

  /** The open configuration panel, or `null` while it is closed. */
  readonly panel = this.panelState.asReadonly();
  /** The current chart with its data, or `null`. */
  readonly chart = this.chartState.asReadonly();
  /** `true` while the data of a chart is being read. */
  readonly loading = this.loadingState.asReadonly();
  /** Message for the last failed attempt to create a chart, or `null`. */
  readonly error = this.errorState.asReadonly();

  /** The current chart's titles, row count and warnings for display, or `null`. */
  readonly view = computed<ChartView | null>(() => {
    const chart = this.chartState();
    return chart === null ? null : chartView(chart, this.datasets.columnItems());
  });

  /**
   * Opens the configuration panel for a chart of `type`, with the settings of
   * the current chart if it has that type.
   *
   * Does nothing without a dataset, or if the panel is already open for `type`,
   * so that edits are not lost.
   */
  openPanel(type: ChartType): void {
    if (this.datasets.dataset() === null || this.panelState()?.definition.type === type) {
      return;
    }
    const spec = this.chartState()?.spec;
    this.panelState.set({
      definition: CHART_DEFINITIONS[type],
      columns: this.datasets.columnItems(),
      initial: spec?.type === type ? spec : null,
    });
  }

  /** Closes the configuration panel, dropping unconfirmed edits. The chart stays. */
  closePanel(): void {
    this.panelState.set(null);
  }

  /**
   * Makes `spec` the current chart, reading its columns from the file. If only
   * titles differ from the current chart, the file is not read again.
   *
   * If reading fails, the current chart stays and the error is shown. If
   * another dataset is imported meanwhile, the outcome is ignored.
   *
   * Does nothing without a dataset or while another read is in flight.
   */
  async confirm(spec: ChartSpec): Promise<void> {
    const dataset = this.datasets.dataset();
    if (dataset === null || this.loadingState()) {
      return;
    }
    this.errorState.set(null);

    const columns = fieldColumns(spec);
    const current = this.chartState();
    if (current !== null && current.spec.type === spec.type) {
      const currentColumns = fieldColumns(current.spec);
      if (columns.every((column, i) => column === currentColumns[i])) {
        this.chartState.set({ spec, result: current.result });
        return;
      }
    }

    this.loadingState.set(true);
    const outcome = await this.engine.runQuery(dataset, { columns });
    // The state now belongs to another dataset, which may be loading itself.
    if (this.datasets.dataset() !== dataset) {
      return;
    }
    this.loadingState.set(false);
    if (outcome.ok) {
      this.chartState.set({ spec, result: outcome.result });
    } else {
      this.errorState.set(outcome.message);
    }
  }

  /** A signal that goes back to `initial` whenever a dataset is imported. */
  private perDataset<T>(initial: T): WritableSignal<T> {
    return linkedSignal({ source: this.datasets.dataset, computation: () => initial });
  }
}

/** Positions of the columns `spec` uses, one per field in the order of its definition. */
function fieldColumns(spec: ChartSpec): number[] {
  return CHART_DEFINITIONS[spec.type].fields.map(({ key }) => spec.fields[key].column);
}

/** Display of `chart`. `columns` are the dataset's, in file order. */
function chartView({ spec, result }: Chart, columns: ColumnItem[]): ChartView {
  const definition = CHART_DEFINITIONS[spec.type];
  const titles = effectiveTitles(spec, columns);
  const drawable = drawableRowCount(result);
  return {
    title: titles.chart,
    fields: definition.fields.map(({ key, label }) => ({ key, label, title: titles.fields[key] })),
    summary: `${drawable} of ${result.rowCount} ${result.rowCount === 1 ? "row" : "rows"} can be drawn`,
    warnings: warnings(definition, spec, result, columns, result.rowCount - drawable),
  };
}

/** Number of rows with a value in every column of `result`. */
function drawableRowCount({ columns, rowCount }: QueryResult): number {
  let count = 0;
  for (let row = 0; row < rowCount; row++) {
    if (columns.every(({ values }) => values[row] !== null)) {
      count++;
    }
  }
  return count;
}

/** What `result` lost: the `missing` rows, then the conflicts of each column. */
function warnings(
  { fields }: ChartDefinition,
  spec: ChartSpec,
  result: QueryResult,
  columns: ColumnItem[],
  missing: number,
): string[] {
  const messages: string[] = [];
  if (missing > 0) {
    const rows = missing === 1 ? "1 row is" : `${missing} rows are`;
    messages.push(`${rows} left out because a value is missing.`);
  }

  // Keyed by position, so a column used for several fields is listed once.
  const conflicting = new Map<number, ResultColumn>();
  fields.forEach(({ key }, i) => {
    if (result.columns[i].conflictCount > 0) {
      conflicting.set(spec.fields[key].column, result.columns[i]);
    }
  });
  for (const [index, column] of conflicting) {
    messages.push(conflictMessage(column, columns[index]?.label ?? column.name));
  }
  if (conflicting.size > 0) {
    messages.push("To change a column's type, import the file again.");
  }
  return messages;
}

/** Says how many values of `column`, shown as `label`, became null, with examples. */
function conflictMessage(column: ResultColumn, label: string): string {
  const { conflictCount, conflictExamples, dataType } = column;
  const problem =
    conflictCount === 1
      ? `1 value in ${label} is not a valid ${dataType} and was read as null`
      : `${conflictCount} values in ${label} are not a valid ${dataType} and were read as null`;
  // The same text often repeats, e.g. "N/A".
  const examples = new Set(conflictExamples.map(({ value }) => `"${shorten(value)}"`));
  return examples.size === 0
    ? `${problem}.`
    : `${problem}, for example ${LIST_FORMAT.format(examples)}.`;
}

/** `text`, cut to about {@link EXAMPLE_LENGTH} characters. */
function shorten(text: string): string {
  // Split by code point, so an emoji is never cut in half.
  const characters = Array.from(text);
  return characters.length <= EXAMPLE_LENGTH
    ? text
    : `${characters.slice(0, EXAMPLE_LENGTH).join("")}…`;
}
