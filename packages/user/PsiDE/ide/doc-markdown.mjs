import { parse } from "./sdk/deps/markdown.js";
function el(tag, label = "", cls = "") {
  const element = document.createElement(tag);
  element.textContent = label;
  element.className = cls;
  return element;
}

// Use the same restricted Markdown grammar as the App Store. Never inject
// listing HTML, attach event handlers from files or load remote images.
export function markdown(parent, content) {
  function inline(element, nodes) {
    for (const node of nodes) {
      if (node.kind === "text") element.append(node.text);
      else if (node.kind === "code") element.append(el("code", node.text));
      else if (["strong", "em", "link"].includes(node.kind)) {
        const child = el(node.kind === "link" ? "a" : node.kind);
        if (node.kind === "link") {
          child.href = node.href;
          child.rel = "noopener noreferrer nofollow";
          child.target = "_blank";
        }
        inline(child, node.children);
        element.append(child);
        if (node.kind === "link") element.append(" (" + node.host + ")");
      }
    }
  }
  for (const block of parse(content)) {
    if (block.kind === "code") parent.append(el("pre", block.text));
    else if (block.kind === "list") {
      const list = el(block.ordered ? "ol" : "ul");
      for (const row of block.items) {
        const li = el("li");
        inline(li, row);
        list.append(li);
      }
      parent.append(list);
    } else {
      const node = el(block.kind === "heading" ? "h" + (block.level + 2) : "p");
      inline(node, block.children);
      parent.append(node);
    }
  }
}
