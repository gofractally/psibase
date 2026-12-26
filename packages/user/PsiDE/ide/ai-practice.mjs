// Offline command simulator. Only the current task can trigger a change.
import { demo, limit, propose, source } from "./ai-core.mjs";

const reply = (message, edits = []) => JSON.stringify({ message, edits });
const guide =
  'Offline practice supports three commands. Select a stylesheet and try “Add a keyboard focus ring” or “Set the primary color to #1467de”. For a unique label in One Seat, select src/main.tsx and try Replace "Print studio" with "Open studio".';

function changeText(files, before, after) {
  if (!before.trim() || !after.trim() || before === after)
    return reply("Choose two different, nonempty labels.");
  const matches = files.filter(
    ({ path, content }) =>
      /\.(?:tsx?|jsx?|mjs)$/.test(path) && content.includes(before),
  );
  if (
    matches.length !== 1 ||
    matches[0].content.indexOf(before) !==
      matches[0].content.lastIndexOf(before)
  )
    return reply(
      "Choose text that appears exactly once in the selected source files. Check capitalization.",
    );
  const { path, content } = matches[0];
  const at = content.indexOf(before);
  // Restrict practice replacements to a full JSX label or string literal.
  const edges = content[at - 1] + content[at + before.length];
  if (
    !['""', "''", "><"].includes(edges) ||
    !/^[\p{L}\p{M}\p{N} .!?,:()_—–-]+$/u.test(after)
  )
    return reply(
      "Choose a complete label and use plain text for the replacement.",
    );
  return reply("Review the single label change in " + path + ".", [
    { path, find: before, replace: after },
  ]);
}

function styleEdit(files, focus, color) {
  const styles = files.filter(({ path }) => path.endsWith(".css"));
  if (styles.length !== 1)
    return reply(
      "Select exactly one stylesheet for this practice command. Reset the chat to change the selection.",
    );
  const { path, content } = styles[0];
  if (focus) {
    if (content.includes(":is(button, a):focus-visible"))
      return reply(
        "This stylesheet already has the practice focus ring. Try a primary color change.",
      );
    return demo(new Map([[path, new TextEncoder().encode(content)]]), [path]);
  }
  // Recognize the theme variables in Tickets or a starter's plain button.
  // Do not replace other occurrences of the same color across the project.
  const match =
    /^\s*(--(?:primary|brand|accent|blue)(?:-color)?\s*:\s*)(#[\da-f]{6}|#[\da-f]{3})(?=\s*;)/im.exec(
      content,
    ) ??
    /^\s*(button\s*\{[^{}]*?\bbackground(?:-color)?\s*:\s*)(#[\da-f]{6}|#[\da-f]{3})(?=\s*;)/im.exec(
      content,
    );
  if (!match)
    return reply(
      "No supported primary color found. Try the One Seat or Tickets stylesheet.",
    );
  const [, prefix, old] = match;
  if (old.toLowerCase() === color.toLowerCase())
    return reply("That primary color is already in the stylesheet.");
  return reply(
    "Review the primary color change in " + path + " and check text contrast.",
    [{ path, find: prefix + old, replace: prefix + color }],
  );
}

export function practiceReply(prompt) {
  try {
    if (typeof prompt !== "string" || prompt.length > limit)
      return reply(guide);
    // makePrompt appends one JSON payload after the instruction line.
    const { task, files } = JSON.parse(prompt.slice(prompt.indexOf("\n") + 1));
    if (
      typeof task !== "string" ||
      !Array.isArray(files) ||
      !files.length ||
      files.length > 6
    )
      return reply(guide);
    const project = new Map();
    for (const { path, content } of files) {
      if (typeof content !== "string" || project.has(path)) return reply(guide);
      const bytes = new TextEncoder().encode(content);
      if (source(path, bytes) !== content) return reply(guide);
      project.set(path, bytes);
    }
    const command = task.trim().replace(/^please\s+/i, "");
    const label =
      /^(?:replace|change|rename)(?: the)?(?: text| title| label| heading)?\s+["“']([^"”'\r\n]{1,160})["”']\s+(?:with|to)\s+["“']([^"”'\r\n]{1,160})["”'][.!]?$/i.exec(
        command,
      );
    const focus =
      /^add (?:a )?(?:keyboard )?focus ring(?: (?:to|for) buttons(?: and links)?)?[.!]?$/i.test(
        command,
      );
    const color =
      /^(?:set|change|make) (?:the )?(?:primary|brand|accent|button)(?: (?:colou?r|background))?(?: to)? (#[\da-f]{6}|#[\da-f]{3})[.!]?$/i.exec(
        command,
      );
    if (!label && !focus && !color) return reply(guide);
    const result = label
      ? changeText(files, label[1], label[2])
      : styleEdit(files, focus, color?.[1]);
    // Enforce the same limits on patches and resulting source as the panel.
    propose(project, new Set(project.keys()), result);
    return result;
  } catch {
    return reply("Practice could not prepare a unique, allowed edit. " + guide);
  }
}
