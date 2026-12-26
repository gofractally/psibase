// Documentation travels with the exact source snapshot. External account
// notes never replace an SDK definition, its provenance, or its signature.
import { markdown } from "./doc-markdown.mjs";
import { safePath } from "./files.mjs";

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });
const part = (v) => encodeURIComponent(v).replaceAll(".", "%2E");
export function documentPath(account, section, row) {
  const area = section.toLowerCase().replaceAll(" ", "-");
  const group = row.kind ? part(row.kind) + "/" : "";
  return safePath(
    "docs/api/" +
      part(account) +
      "/" +
      area +
      "/" +
      group +
      part(row.name) +
      ".md",
  );
}
export function noteAt(files, path) {
  if (!files?.has(path)) return "";
  try {
    return decoder.decode(files.get(path));
  } catch {
    return null;
  }
}
export function storeDocument(files, path, value, previous) {
  if (!path.startsWith("docs/api/") || !path.endsWith(".md"))
    throw Error("Invalid document name.");
  safePath(path);
  if (previous === null || previous !== noteAt(files, path))
    throw Error("The document changed. Reopen it to review the current text.");
  if (!value.trim()) throw Error("Write a description first.");
  if (value.length > 32768) throw Error("Use up to 32,768 characters.");
  const parts = path.split("/");
  while (parts.length > 1) {
    parts.pop();
    if (files.has(parts.join("/")))
      throw Error("There is already a file at " + parts.join("/"));
  }
  for (const p of files.keys())
    if (
      p.startsWith(path + "/") ||
      (p !== path && p.toLowerCase() === path.toLowerCase())
    )
      throw Error("A conflicting path exists at " + p);
  files.set(path, encoder.encode(value.endsWith("\n") ? value : value + "\n"));
}
function el(tag, label, cls = "") {
  const e = document.createElement(tag);
  e.textContent = label;
  e.className = cls;
  return e;
}
function button(name, act, cls = "plain") {
  const b = el("button", name, cls);
  b.type = "button";
  b.onclick = act;
  return b;
}
export function renderDoc(parent, source) {
  const box = el("div", "", "api-prose");
  try {
    markdown(box, source);
  } catch {
    box.textContent = source;
  }
  parent.append(box);
}
function editDoc({ path, row, files, changed, own, name }, onSave) {
  const previous = noteAt(files, path);
  const dialog = el("dialog", "", "api-writer");
  dialog.setAttribute("aria-labelledby", "api-writer-title");
  const title = el(
    "h2",
    (own ? "Document " : "Project notes for ") + "@" + name + " · " + row.name,
  );
  title.id = "api-writer-title";
  const area = el("textarea", "");
  area.setAttribute("aria-label", "Markdown documentation");
  area.maxLength = 32768;
  area.spellcheck = true;
  area.placeholder =
    "What does it do? Who can call it? Include units, constraints and an example.";
  area.value = previous ?? "";
  const preview = el("div", "", "api-preview");
  preview.hidden = true;
  const status = el("div", "", "api-doc-error");
  status.setAttribute("role", "alert");
  const tools = el("div", "", "api-doc-tools");
  const toggle = button("Preview", () => {
    preview.hidden = !preview.hidden;
    area.hidden = !preview.hidden;
    toggle.textContent = area.hidden ? "Write" : "Preview";
    if (area.hidden) {
      preview.replaceChildren();
      renderDoc(preview, area.value || "Nothing to preview yet.");
    } else area.focus();
  });
  const template = button("Insert outline", () => {
    const outline =
      (area.value ? "\n\n" : "") +
      "## Purpose\n\n\n## Who can use it\n\n\n## Fields and units\n\n\n## Example\n\n\n## Errors\n\n";
    if (area.hidden) toggle.click();
    const at = area.selectionEnd;
    area.setRangeText(outline, at, at, "end");
    const pos = at + outline.indexOf("Purpose") + 9;
    area.setSelectionRange(pos, pos);
    area.focus();
  });
  tools.append(
    el("strong", "Markdown"),
    el("span", "", "spacer"),
    template,
    toggle,
  );
  const controls = el("div", "", "api-doc-tools");
  controls.append(
    el("span", "", "spacer"),
    button("Cancel", () => dialog.close()),
    button(
      "Save documentation",
      () => {
        try {
          storeDocument(files, path, area.value, previous);
          dialog.close();
          changed(path);
          onSave();
        } catch (e) {
          status.textContent = e.message;
        }
      },
      "primary",
    ),
  );
  dialog.append(
    title,
    el("pre", row.signature || row.name, "api-signature"),
    tools,
    area,
    preview,
    el(
      "p",
      "Included in the project’s public source snapshot. " +
        (own ? "" : "The SDK reference stays unchanged."),
    ),
    el("code", path),
    status,
    controls,
  );
  dialog.onclose = () => dialog.remove();
  document.body.append(dialog);
  dialog.showModal();
  area.focus();
}
export function addDocumentation(parent, row, section, context) {
  const { files, changed, own, name, open } = context;
  if (!files || !changed) return;
  const path = documentPath(name, section, row);
  const panel = el("div", "", "api-notes");
  const draw = () => {
    const content = noteAt(files, path);
    const bar = el("div", "", "api-doc-tools");
    const title = own ? "Project documentation" : "Project notes";
    if (content || content === null)
      bar.append(
        el("small", title),
        button("Open file", () => open(path)),
      );
    else if (!row.description && !row.documentation)
      bar.append(
        el("small", own ? "No documentation yet" : "No description in the SDK"),
      );
    bar.append(el("span", "", "spacer"));
    if (content !== null && content.length <= 32768)
      bar.append(
        button(
          content ? "Edit Markdown" : own ? "+ Write docs" : "+ Add note",
          () => editDoc({ ...context, path, row }, draw),
        ),
      );
    panel.replaceChildren(bar);
    if (content) renderDoc(panel, content);
    panel.dataset.written = String(!!content);
  };
  draw();
  parent.append(panel);
}
