import { ChartDefinition, ChartDraft, ChartTitles, ChartType } from "../models/chart.model";
import { ColumnItem } from "../models/dataset.model";

/**
 * Every supported chart type and the fields it needs. The configuration panel
 * and the queries are built from this table, so a new chart type starts here.
 */
export const CHART_DEFINITIONS: Record<ChartType, ChartDefinition> = {
  scatter: {
    type: "scatter",
    label: "Scatter plot",
    fields: [
      { key: "x", label: "X axis", accepts: ["integer", "float"] },
      { key: "y", label: "Y axis", accepts: ["integer", "float"] },
    ],
  },
};

/**
 * The titles `draft` would have if the user had not set them: a field's is the
 * label of its column, and the chart's is `<y title> vs <x title>`, using the
 * titles in effect for the fields.
 *
 * A title that depends on a column not chosen yet is an empty string.
 *
 * @param columns every column of the dataset, in file order.
 */
export function defaultTitles(draft: ChartDraft, columns: readonly ColumnItem[]): ChartTitles {
  const { x, y } = draft.fields;
  const label = (column: number | null) =>
    column === null ? "" : (columns[column]?.label ?? "");
  const fields = { x: label(x.column), y: label(y.column) };
  const xTitle = x.title ?? fields.x;
  const yTitle = y.title ?? fields.y;
  return {
    chart: xTitle === "" || yTitle === "" ? "" : `${yTitle} vs ${xTitle}`,
    fields,
  };
}

/**
 * The titles in effect for `draft`: the user's, or else the default ones (see
 * {@link defaultTitles}).
 *
 * @param columns every column of the dataset, in file order.
 */
export function effectiveTitles(draft: ChartDraft, columns: readonly ColumnItem[]): ChartTitles {
  const defaults = defaultTitles(draft, columns);
  return {
    chart: draft.title ?? defaults.chart,
    fields: {
      x: draft.fields.x.title ?? defaults.fields.x,
      y: draft.fields.y.title ?? defaults.fields.y,
    },
  };
}
