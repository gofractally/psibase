import test from "node:test";
import assert from "node:assert/strict";
import { makePrompt, propose } from "../ai-core.mjs";
import { localInput } from "../project.mjs";
import { practiceReply } from "../ai-practice.mjs";

const encode = (s) => new TextEncoder().encode(s);
const text = (files, path) => new TextDecoder().decode(files.get(path));
const label = "src/main.tsx",
  style = "src/style.css",
  theme = "ui/style.css";
// Keep these excerpts in memory so the simulator needs no project access.
const files = new Map([
  [label, encode("<h1>One Seat</h1>\n<span>Offline demo</span>")],
  [
    style,
    encode(
      "button {\n  border: 1px solid #17352f;\n  color: white;\n  background: #17352f;\n}\n",
    ),
  ],
  [
    theme,
    encode(
      ":root {\n    --ink: #151d3b;\n    --blue: #2045e8;\n}\nbutton { background: var(--blue); }",
    ),
  ],
  ["test/ui.json", encode("protected")],
]);
function run(task, scope, project = files, history = []) {
  const selection = new Set(scope);
  const prompt = makePrompt(project, selection, task, history);
  const answer = practiceReply(prompt);
  assert.equal(practiceReply(prompt), answer);
  return propose(project, selection, answer);
}

test("practice edits task content in the shipped One Seat example", async () => {
  const sample = await localInput("examples/oneseat/" + label);
  const { draft, edits } = run('Replace "Print studio" with "Open studio"',
    [label], new Map([[label, sample]]));
  assert.equal(edits.length, 1);
  assert.match(text(draft, label), /<small>Open studio<\/small>/);
  assert.doesNotMatch(text(draft, label), /<h1>One Seat<\/h1>/);
});

test("practice stages an exact One Seat label and leaves other files intact", () => {
  const { draft, edits } = run('Replace "One Seat" with "Workshop Pass"', [
    label,
    style,
  ]);
  assert.equal(edits.length, 1);
  assert.match(text(draft, label), /<h1>Workshop Pass<\/h1>/);
  assert.match(text(files, label), /<h1>One Seat<\/h1>/);
  assert.equal(draft.get("test/ui.json"), files.get("test/ui.json"));
  assert.equal(draft.get(style), files.get(style));
  assert.equal(
    run("Rename “Workshop Pass” to “Open Studio”", [label], draft).edits.length,
    1,
  );
});
test("practice can adjust One Seat and Tickets colors without global replacement", () => {
  const task = "Set the primary color to #1467de.";
  const one = text(run(task, [style]).draft, style);
  assert.match(one, /border: 1px solid #17352f/);
  assert.match(one, /background: #1467de/);
  const tickets = run(task, [theme]).draft;
  assert.match(text(tickets, theme), /--blue: #1467de/);
  assert.match(text(tickets, theme), /background: var\(--blue\)/);
  assert.deepEqual(run(task, [theme], tickets).edits, []);
  assert.deepEqual(run(task, [theme, style]).edits, []);
});
test("focus practice uses the sample edit once", () => {
  const task = "Add a keyboard focus ring to buttons and links.";
  const { draft } = run(task, [style]);
  assert.match(text(draft, style), /:is\(button, a\):focus-visible/);
  assert.deepEqual(run(task, [style], draft).edits, []);
  assert.deepEqual(run(task, [label]).edits, []);
});
test("practice requires an explicit current task and refuses ambiguous or unsafe changes", () => {
  const history = [{ role: "user", text: "Add a keyboard focus ring" }];
  const result = run(
    "What commands are there?",
    [label, style],
    files,
    history,
  );
  assert.match(result.message, /Offline practice/);
  assert.deepEqual(result.edits, []);
  for (const task of [
    'Replace "One Seat" with "<script>"',
    'Replace "Seat" with "Chair"',
    'Replace "Unknown" with "Hello"',
    'Replace "One Seat" with "One Seat"',
    "Set the primary color to #fff and deploy",
    "Do not add a keyboard focus ring",
  ])
    assert.deepEqual(run(task, [label, style]).edits, []);
  const twice = new Map(files).set(
    label,
    encode("<h1>One Seat</h1><i>One Seat</i>"),
  );
  assert.deepEqual(
    run('Change "One Seat" to "Open Studio"', [label], twice).edits,
    [],
  );
  assert.deepEqual(JSON.parse(practiceReply("bad prompt")).edits, []);
});
