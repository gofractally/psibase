// CodeMirror and its parsers run entirely in the editor. Do not expose the
// document, commands or clipboard to the preview iframe or build worker.
import { EditorState } from "@codemirror/state";
import {
  EditorView,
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
    case "ts":
    case "tsx":
      return javascript({
        jsx: ext.endsWith("x"),
        typescript: ext.startsWith("ts"),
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

export function mount({ parent, path, source, onChange, onCursor, save, run }) {
  const view = new EditorView({
    parent,
    doc: source.value,
    selection: { anchor: source.selectionStart },
    extensions: [
      vim({ status: true }),
      lineNumbers(),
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
