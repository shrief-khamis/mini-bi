import { computed, Injectable, signal } from "@angular/core";

import {
  ChartDraft,
  ChartField,
  ChartFieldControl,
  ChartFieldKey,
  ChartPanel,
  ChartSpec,
  ChartTitleControl,
  ColumnOption,
} from "../models/chart.model";
import { ColumnItem } from "../models/dataset.model";
import { defaultTitles } from "./chart-definitions";

/** Joins column types as in `integer or float`. */
const TYPE_LIST_FORMAT = new Intl.ListFormat("en-GB", { type: "disjunction" });

/**
 * State of the chart configuration panel: the settings being edited, and the
 * controls that show them.
 *
 * Works only on what {@link start} is given, so the panel can be shown
 * anywhere. Provide it in the panel component's `providers`, so every panel
 * has its own draft.
 */
@Injectable()
export class ChartConfigService {
  private readonly panelState = signal<ChartPanel | null>(null);
  /** The settings as edited, with titles exactly as typed. */
  private readonly draftState = signal<ChartDraft | null>(null);

  /** The draft with its titles trimmed, and empty ones replaced by `null`. */
  private readonly cleanDraft = computed<ChartDraft | null>(() => {
    const draft = this.draftState();
    if (draft === null) {
      return null;
    }
    const { x, y } = draft.fields;
    return {
      type: draft.type,
      title: cleanTitle(draft.title),
      fields: {
        x: { column: x.column, title: cleanTitle(x.title) },
        y: { column: y.column, title: cleanTitle(y.title) },
      },
    };
  });

  /** Titles used where the user leaves them empty. */
  private readonly defaults = computed(() => {
    const draft = this.cleanDraft();
    return draft === null ? null : defaultTitles(draft, this.panelState()?.columns ?? []);
  });

  /** Name of the chart type, e.g. `Scatter plot`. */
  readonly heading = computed(() => this.panelState()?.definition.label ?? "");

  /** The column select and title input of every field. */
  readonly fields = computed<ChartFieldControl[]>(() => {
    const panel = this.panelState();
    const draft = this.draftState();
    if (panel === null || draft === null) {
      return [];
    }
    return panel.definition.fields.map((field) => {
      const { column, title } = draft.fields[field.key];
      return {
        key: field.key,
        label: field.label,
        options: columnOptions(field, panel.columns, column),
        titleLabel: `${field.label} title`,
        title: title ?? "",
        titlePlaceholder: this.defaults()?.fields[field.key] ?? "",
      };
    });
  });

  /** The chart title input. */
  readonly chartTitle = computed<ChartTitleControl>(() => ({
    value: this.draftState()?.title ?? "",
    placeholder: this.defaults()?.chart ?? "",
  }));

  /** Explains that no column can be used for some field, or `null` if every field has one. */
  readonly noColumnsMessage = computed(() => {
    const panel = this.panelState();
    const unusable = panel?.definition.fields.find(
      ({ accepts }) => !panel.columns.some(({ dataType }) => accepts.includes(dataType)),
    );
    return unusable === undefined
      ? null
      : `This file has no ${TYPE_LIST_FORMAT.format(unusable.accepts)} columns. ` +
          "Import it again to change a column's type.";
  });

  /** The configured chart, or `null` while a column is missing. */
  readonly spec = computed<ChartSpec | null>(() => {
    const draft = this.cleanDraft();
    if (draft === null) {
      return null;
    }
    const { x, y } = draft.fields;
    if (x.column === null || y.column === null) {
      return null;
    }
    return {
      type: draft.type,
      title: draft.title,
      fields: {
        x: { column: x.column, title: x.title },
        y: { column: y.column, title: y.title },
      },
    };
  });

  /** Starts a draft from `panel`'s initial settings, or an empty one. Call once, when the panel is created. */
  start(panel: ChartPanel): void {
    this.panelState.set(panel);
    this.draftState.set(
      panel.initial ?? {
        type: panel.definition.type,
        title: null,
        fields: {
          x: { column: null, title: null },
          y: { column: null, title: null },
        },
      },
    );
  }

  /** Assigns the column at position `column` to field `key`, or none if `null`. */
  setColumn(key: ChartFieldKey, column: number | null): void {
    this.updateField(key, { column });
  }

  /** Sets the title of field `key` to what the user typed. */
  setFieldTitle(key: ChartFieldKey, title: string): void {
    this.updateField(key, { title });
  }

  /** Sets the chart title to what the user typed. */
  setChartTitle(title: string): void {
    this.draftState.update((draft) => draft && { ...draft, title });
  }

  /** Replaces the given settings of field `key` in the draft. */
  private updateField(
    key: ChartFieldKey,
    change: Partial<ChartDraft["fields"][ChartFieldKey]>,
  ): void {
    this.draftState.update(
      (draft) =>
        draft && {
          ...draft,
          fields: { ...draft.fields, [key]: { ...draft.fields[key], ...change } },
        },
    );
  }
}

/** `title` without surrounding spaces, or `null` if nothing is left. */
function cleanTitle(title: string | null): string | null {
  return title?.trim() || null;
}

/**
 * Entries of the column select of `field`: "Choose a column", then every
 * column. Those the field does not accept are disabled rather than left out,
 * so users can see why they cannot pick them.
 */
function columnOptions(
  { accepts }: ChartField,
  columns: ColumnItem[],
  selected: number | null,
): ColumnOption[] {
  return [
    { value: null, label: "Choose a column", disabled: false, selected: selected === null },
    ...columns.map(({ index, label, dataType }) => ({
      value: index,
      label: `${label} (${dataType})`,
      disabled: !accepts.includes(dataType),
      selected: index === selected,
    })),
  ];
}
