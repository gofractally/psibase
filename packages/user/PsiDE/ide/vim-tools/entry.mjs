// CodeMirror and its parsers run entirely in the editor. Do not expose the
// document, commands or clipboard to the preview iframe or build worker.
import { Compartment, EditorState, RangeSet } from "@codemirror/state";
import {
  EditorView,
  Decoration,
  GutterMarker,
  gutterLineClass,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import {
  history,
  defaultKeymap,
  historyKeymap,
  indentWithTab,
} from "@codemirror/commands";
import { bracketMatching, indentOnInput } from "@codemirror/language";
import { oneDark } from "@codemirror/theme-one-dark";
import { javascript } from "@codemirror/lang-javascript";
import { css } from "@codemirror/lang-css";
import { html } from "@codemirror/lang-html";
import { json } from "@codemirror/lang-json";
import { markdown } from "@codemirror/lang-markdown";
import { rust } from "@codemirror/lang-rust";
import { cpp } from "@codemirror/lang-cpp";
import { vim, Vim } from "@replit/codemirror-vim";

function language(path) {
  const ext = path.split(".").at(-1);
  switch (ext) {
    case "js":
    case "mjs":
    case "jsx":
    case "mts":
    case "ts":
    case "tsx":
      return javascript({
        jsx: ext.endsWith("x"),
        typescript: ext.startsWith("ts") || ext === "mts",
      });
    case "rs":
      return rust();
    case "cpp":
    case "hpp":
      return cpp();
    case "json":
    case "lock":
      return json();
    case "css":
      return css();
    case "html":
    case "svg":
      return html();
    case "md":
      return markdown();
    default:
      return [];
  }
}

// One editor can be open at a time. Ex commands route through the same local
// actions as the normal editor. Neither can publish a project.
let actions;
Vim.defineEx("write", "w", () => actions?.save());
Vim.defineEx("build", "bui", () => actions?.run());

class LineMark extends GutterMarker {
  constructor(cls) {
    super();
    this.elementClass = cls;
  }
}

export function mount({
  parent,
  path,
  source,
  onChange,
  onCursor,
  onLine,
  save,
  run,
}) {
  const marks = new Compartment();
  const issues = new Compartment();
  const view = new EditorView({
    parent,
    doc: source.value,
    selection: { anchor: source.selectionStart },
    extensions: [
      vim({ status: true }),
      marks.of([]),
      issues.of([]),
      lineNumbers({
        domEventHandlers: {
          mousedown(view, range, event) {
            if (event.button !== 0) return false;
            onLine?.(view.state.doc.lineAt(range.from).number);
            return true;
          },
        },
      }),
      highlightActiveLine(),
      highlightActiveLineGutter(),
      history(),
      drawSelection(),
      bracketMatching(),
      indentOnInput(),
      EditorState.tabSize.of(2),
      EditorState.allowMultipleSelections.of(true),
      EditorView.contentAttributes.of({
        "aria-label": "Source code (Vim)",
        autocorrect: "off",
        autocapitalize: "off",
        spellcheck: "false",
      }),
      keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
      language(path),
      oneDark,
      EditorView.updateListener.of((update) => {
        if (update.docChanged) onChange(update.state.doc.toString());
        if (update.docChanged || update.selectionSet)
          onCursor(update.state.selection.main.head);
      }),
    ],
  });
  actions = { save, run };
  view.dom.addEventListener(
    "keydown",
    (e) => {
      if (!(e.metaKey || e.ctrlKey) || (e.key !== "Enter" && e.key !== "s"))
        return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Enter") run();
      else save();
    },
    true,
  );
  view.dispatch({ effects: EditorView.scrollIntoView(source.selectionStart) });
  return {
    focus: () => view.focus(),
    cursor: () => view.state.selection.main.head,
    point: (offset) => view.coordsAtPos(offset),
    offset: (x, y) => view.posAtCoords({x, y}),
    insert(from, to, insert) {
      view.dispatch({
        changes: {from, to, insert},
        selection: {anchor: from + insert.length},
        scrollIntoView: true,
      });
    },
    problems(spans) {
      const underline = Decoration.mark({class: "ts-issue"});
      const ranges = spans.map(({from, to}) => underline.range(from, to));
      view.dispatch({effects: issues.reconfigure(EditorView.decorations.of(
        Decoration.set(ranges, true),
      ))});
    },
    reveal(offset) {
      view.dispatch({
        selection: { anchor: offset },
        effects: EditorView.scrollIntoView(offset, { y: "center" }),
      });
    },
    marks(lines, selected) {
      const doc = view.state.doc;
      const inside = (n) => Number.isSafeInteger(n) && n >= 1 && n <= doc.lines;
      const locations = new Set(lines.filter(inside));
      if (inside(selected)) locations.add(selected);
      const points = [...locations].map((n) =>
        new LineMark(
          (lines.includes(n) ? "debug-mark " : "") +
            (selected === n ? "debug-current" : ""),
        ).range(doc.line(n).from),
      );
      const extras = [gutterLineClass.of(RangeSet.of(points, true))];
      if (inside(selected))
        extras.push(
          EditorView.decorations.of(
            Decoration.set([
              Decoration.line({ class: "debug-location" }).range(
                doc.line(selected).from,
              ),
            ]),
          ),
        );
      view.dispatch({ effects: marks.reconfigure(extras) });
    },
    close() {
      const offset = view.state.selection.main.head;
      const scrollTop = view.scrollDOM.scrollTop;
      const scrollLeft = view.scrollDOM.scrollLeft;
      actions = null;
      view.destroy();
      return { offset, scrollTop, scrollLeft };
    },
  };
}
