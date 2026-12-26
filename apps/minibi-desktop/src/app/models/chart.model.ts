import { ColumnItem } from "./dataset.model";
import { DataType } from "./preview.model";
import { QueryResult } from "./query.model";

// miniBI's own chart contract. It never crosses IPC, so it has no zod schemas,
// and it knows nothing about the library that draws the charts.

/** A kind of chart the user can create. */
export type ChartType = "scatter";

/** Identifies one of the fields of a chart, which a column is assigned to. */
export type ChartFieldKey = "x" | "y";

/** A field of a chart type that needs a column. */
export interface ChartField {
  key: ChartFieldKey;
  /** Text shown, e.g. `X axis`. */
  label: string;
  /** Types a column can have to be used for this field. */
  accepts: readonly DataType[];
}

/** What a chart type is called and which fields it needs. */
export interface ChartDefinition {
  type: ChartType;
  /** Text shown, e.g. `Scatter plot`. */
  label: string;
  /** Fields in the order they are shown and queried. */
  fields: readonly ChartField[];
}

/** The column assigned to a field, and the title the user gave it. */
export interface ChartFieldSpec {
  /** 0-based position of the column in the file. */
  column: number;
  /** `null` means "use the default". */
  title: string | null;
}

/**
 * What the user configured. A `null` title means "use the default", which is
 * not stored because it changes with the columns.
 */
export interface ChartSpec {
  type: ChartType;
  title: string | null;
  fields: Record<ChartFieldKey, ChartFieldSpec>;
}

/** A field of a {@link ChartDraft}, whose column may not be chosen yet. */
export interface ChartFieldDraft {
  /** 0-based position of the column in the file, or `null` if none is chosen. */
  column: number | null;
  title: string | null;
}

/** A {@link ChartSpec} being edited. Every spec is also a valid draft. */
export interface ChartDraft {
  type: ChartType;
  title: string | null;
  fields: Record<ChartFieldKey, ChartFieldDraft>;
}

/** Titles of a chart and of its fields. */
export interface ChartTitles {
  chart: string;
  fields: Record<ChartFieldKey, string>;
}

/** A confirmed chart: what the user configured, and the data to draw. */
export interface Chart {
  spec: ChartSpec;
  /** One column per field, in the order of {@link ChartDefinition.fields}. */
  result: QueryResult;
}

/** What the configuration panel needs when it opens. */
export interface ChartPanel {
  definition: ChartDefinition;
  /** Every column of the dataset, in file order. */
  columns: ColumnItem[];
  /** Settings to start from, or `null` to start empty. */
  initial: ChartSpec | null;
}

/** One entry of a field's column select. */
export interface ColumnOption {
  /** Position of the column, or `null` for the "Choose a column" entry. */
  value: number | null;
  /** Text shown, e.g. `amount (float)`. */
  label: string;
  /** `true` if the column's type is not accepted by the field. */
  disabled: boolean;
  /** `true` for the entry the select shows. */
  selected: boolean;
}

/** The controls of one field in the configuration panel. */
export interface ChartFieldControl {
  key: ChartFieldKey;
  /** Label of the column select, e.g. `X axis`. */
  label: string;
  options: ColumnOption[];
  /** Label of the title input, e.g. `X axis title`. */
  titleLabel: string;
  /** Title as typed, empty for the default. */
  title: string;
  /** Default title, or an empty string until a column is chosen. */
  titlePlaceholder: string;
}

/** The chart title input of the configuration panel. */
export interface ChartTitleControl {
  /** Title as typed, empty for the default. */
  value: string;
  /** Default title, or an empty string until it can be worked out. */
  placeholder: string;
}

/** One axis of a {@link ScatterDrawing}, with the values of its column. */
export interface NumericAxis {
  /** Plain text, never markup. */
  title: string;
  /** Integers and floats are shown with different precision. */
  dataType: "integer" | "float";
  /** One value per row. A row with a `null` on any axis is not drawn. */
  values: readonly (number | null)[];
}

/** A scatter plot, ready to draw. The values of the axes line up row by row. */
export interface ScatterDrawing {
  type: "scatter";
  /** Plain text, never markup. */
  title: string;
  x: NumericAxis;
  y: NumericAxis;
}

/**
 * Everything needed to draw a chart. Becomes a union, told apart by `type`,
 * when there are more chart types.
 */
export type ChartDrawing = ScatterDrawing;

/** What is shown around the drawing of the current chart. */
export interface ChartView {
  /** Title in effect, used as the accessible name of the plot. */
  title: string;
  /** E.g. `Showing 198 of 200 rows`. */
  summary: string;
  /** What the chart leaves out and why. Empty if nothing was lost. */
  warnings: string[];
}
