import { Injectable } from "@angular/core";
import type { Config, Data, Layout, LayoutAxis } from "plotly.js-dist-min";

import { ChartDrawing, NumericAxis } from "../models/chart.model";
import { ChartRenderer } from "./chart-renderer";
import { shorten } from "./text";

type Plotly = (typeof import("plotly.js-dist-min"))["default"];

/** Longest title drawn in full, in characters. Plotly does not wrap titles. */
const TITLE_LENGTH = 80;

/** Same for every chart. */
const CONFIG: Partial<Config> = {
  responsive: true,
  displaylogo: false,
  // On by default, and uploads the chart's data to Plotly's servers.
  showSendToCloud: false,
  // Titles are data: `$x$` is not a formula.
  typesetMath: false,
  modeBarButtonsToRemove: ["toImage", "select2d", "lasso2d"],
};

/** Values of the app's CSS tokens. */
interface Theme {
  font: string;
  text: string;
  mutedText: string;
  surface: string;
  border: string;
  accent: string;
}

/**
 * Draws charts with Plotly. The only file that knows about it.
 *
 * Plotly is large, so it is loaded when the first chart is drawn.
 */
@Injectable()
export class PlotlyChartRenderer extends ChartRenderer {
  /** Plotly once loaded. */
  private plotly: Plotly | null = null;
  /** The load in flight or finished, or `null` if it must be started. */
  private loading: Promise<Plotly> | null = null;

  /** The latest drawing asked for in each host. Cleared hosts have none. */
  private readonly requests = new WeakMap<HTMLElement, ChartDrawing>();

  /** A number for each array of values, see {@link dataRevision}. */
  private readonly valueIds = new WeakMap<NumericAxis["values"], number>();
  private nextValueId = 1;

  override async draw(host: HTMLElement, drawing: ChartDrawing): Promise<void> {
    this.requests.set(host, drawing);
    const plotly = await this.load();
    if (this.requests.get(host) !== drawing) {
      return;
    }
    const theme = readTheme(host);
    await plotly.react(host, traces(drawing, theme), this.layout(drawing, theme), CONFIG);
  }

  override clear(host: HTMLElement): void {
    this.requests.delete(host);
    this.plotly?.purge(host);
  }

  /**
   * Loads Plotly the first time, and again after a failure. WebKit remembers a
   * failed import until the page is reloaded, so there the retry fails too.
   */
  private load(): Promise<Plotly> {
    this.loading ??= import("plotly.js-dist-min").then(
      (module) => (this.plotly = module.default),
      (error: unknown) => {
        this.loading = null;
        throw error;
      },
    );
    return this.loading;
  }

  private layout(drawing: ChartDrawing, theme: Theme): Partial<Layout> {
    return {
      title: {
        text: titleText(drawing.title),
        font: { size: 16, color: theme.text },
        // Below the toolbar, which would otherwise touch a long title.
        yref: "container",
        y: 1,
        yanchor: "top",
        pad: { t: 28 },
      },
      font: { family: theme.font, size: 12, color: theme.mutedText },
      paper_bgcolor: "transparent",
      plot_bgcolor: "transparent",
      // The axes add the room their labels need.
      margin: { t: 64, r: 24, b: 48, l: 48 },
      showlegend: false,
      hovermode: "closest",
      hoverlabel: {
        bgcolor: theme.surface,
        bordercolor: theme.border,
        // Unlike the other texts, it does not inherit the font of the layout.
        font: { family: theme.font, size: 13, color: theme.text },
        align: "left",
      },
      modebar: {
        bgcolor: "transparent",
        color: theme.mutedText,
        activecolor: theme.accent,
      },
      xaxis: axis(drawing.x, theme),
      yaxis: axis(drawing.y, theme),
      uirevision: this.dataRevision(drawing),
    };
  }

  /**
   * Changes when the values of `drawing` do, and only then. Plotly keeps the
   * user's zoom while it stays the same.
   */
  private dataRevision({ x, y }: ChartDrawing): string {
    return `${this.valueId(x.values)}-${this.valueId(y.values)}`;
  }

  private valueId(values: NumericAxis["values"]): number {
    let id = this.valueIds.get(values);
    if (id === undefined) {
      id = this.nextValueId++;
      this.valueIds.set(values, id);
    }
    return id;
  }
}

function traces({ x, y }: ChartDrawing, theme: Theme): Data[] {
  return [
    {
      type: "scatter",
      mode: "markers",
      // Plotly only reads the arrays, but its types ask for mutable ones.
      x: x.values as (number | null)[],
      y: y.values as (number | null)[],
      marker: { color: theme.accent, size: 7, opacity: 0.75 },
      // The titles are inserted by Plotly, so a `%{x}` in them stays as it is.
      hovertemplate:
        `%{xaxis.title.text}: %{x:${hoverFormat(x)}}<br>` +
        `%{yaxis.title.text}: %{y:${hoverFormat(y)}}<extra></extra>`,
    },
  ];
}

function axis({ title }: NumericAxis, theme: Theme): Partial<LayoutAxis> {
  return {
    title: { text: titleText(title), font: { size: 13, color: theme.text } },
    automargin: true,
    // By default, 12345 is shown as 12.345k.
    exponentformat: "none",
    separatethousands: true,
    gridcolor: theme.border,
    zerolinecolor: theme.border,
  };
}

/**
 * d3 format that shows a value exactly. Integers are written in full. Floats
 * get 15 significant digits, because more would show 0.1 as 0.10000000000000001.
 */
function hoverFormat({ dataType }: NumericAxis): string {
  return dataType === "integer" ? ",d" : ",.15~r";
}

/** `title` cut to a length that fits, and escaped, because Plotly reads titles as HTML. */
function titleText(title: string): string {
  return shorten(title, TITLE_LENGTH)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

/** Reads the CSS tokens in effect on `host`. */
function readTheme(host: HTMLElement): Theme {
  const style = getComputedStyle(host);
  const token = (name: string) => style.getPropertyValue(name).trim();
  return {
    font: token("--font-sans"),
    text: token("--color-text"),
    mutedText: token("--color-text-muted"),
    surface: token("--color-surface"),
    border: token("--color-border"),
    accent: token("--color-accent"),
  };
}
