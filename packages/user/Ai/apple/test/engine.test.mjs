// Run with node --test test/engine.test.mjs on macOS 26+. Set
// REQUIRE_APPLE_MODEL=1 to fail when the real model is unavailable.
import { test, after } from "node:test";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const root = fileURLToPath(new URL("../", import.meta.url));
const tmp = mkdtempSync(join(tmpdir(), "psibase-apple-"));
after(() => rmSync(tmp, { recursive: true, force: true }));
const binary = join(tmp, "engine");
execFileSync("xcrun", [
  "swiftc", "-parse-as-library", "-swift-version", "6", "-strict-concurrency=complete",
  "Engine.swift", "Runner.swift", "-o", binary,
], { cwd: root });
const run = (input) =>
  JSON.parse(execFileSync(binary, [], {
    timeout: 45000, input: JSON.stringify(input), encoding: "utf8",
  }));
const model = "apple-on-device";
const user = (content) => ({ role: "user", content });
const system = (content) => ({ role: "system", content });
const infer = (input) => run({ action: "infer", input: { model, ...input } });
const status = run({ action: "status" });
const live = { skip: status.available ? false : status.reason || "Model unavailable" };

test("availability is a boolean and includes an actionable failure reason", () => {
  assert.equal(typeof status.available, "boolean");
  if (!status.available) assert.ok(status.reason);
  if (process.env.REQUIRE_APPLE_MODEL === "1") assert.ok(status.available, status.reason);
});

test("reject malformed or oversized input without disclosing request text", () => {
  const messages = [user("private-test-marker")];
  for (const value of [
    { action: "status", unrelated: true }, { action: "forget" }, [],
    { action: "infer", input: { model, messages }, url: "https://example.com" },
    { action: "infer", input: { model, messages: [user("x".repeat(40000))] } },
  ]) assert.deepEqual(Object.keys(run(value)), ["error"]);
  for (const invalid of [
    { model: "other" }, { messages: [] }, { messages: [user(" ")] },
    { messages: [system("Missing question")] },
    { messages: [messages[0], system("late override"), messages[0]] },
    { messages: [{ ...messages[0], name: "file" }] },
    { messages: [user([{ type: "image_url" }])] },
    { messages: new Array(17).fill(messages[0]) },
    { messages: [user("😀".repeat(2801))] },
    { max_tokens: true }, { max_tokens: 0 }, { max_tokens: 16385 },
    { max_tokens: 512, max_completion_tokens: 512 },
    { tools: [] }, { response_format: { type: "json_schema" } },
  ]) {
    const result = infer({ messages, ...invalid });
    assert.deepEqual(Object.keys(result), ["error"]);
    assert.doesNotMatch(result.error, /private-test-marker/);
  }
});

function answer(input) {
  const { reply, error } = infer(input);
  assert.equal(error, undefined);
  assert.equal(reply.model, model);
  assert.equal(reply.object, "chat.completion");
  assert.equal(reply.choices.length, 1);
  const choice = reply.choices[0];
  assert.equal(choice.finish_reason, "stop");
  assert.equal(choice.message.role, "assistant");
  assert.ok(choice.message.content);
  assert.equal(choice.message.tool_calls, undefined);
  return choice.message.content;
}
test("on-device chat", live, () => {
  assert.match(answer({ messages: [user("Reply with exactly the word READY.")] }), /ready/i);
});
test("PsiDE receives a guided edit proposal", live, () => {
  const output = JSON.parse(answer({
    messages: [
      system("You are a PsiDE programming assistant. Propose only explicitly requested find-and-replace edits."),
      user('Change the text "Hello" to "Goodbye" in the file main.ts.\nmain.ts\nconst title = "Hello";'),
    ],
    response_format: { type: "json_object" }, max_tokens: 512,
  }));
  assert.equal(typeof output.message, "string");
  assert.ok(output.edits.some(({ path, find, replace }) =>
    path === "main.ts" && find && 'const title = "Hello";'.replace(find, replace) === 'const title = "Goodbye";'
  ));
});
test("a game receives an in-range move index from the model", live, () => {
  const board = {
    actor: 0, phase: "buy", moves: [{ type: "buy" }, { type: "auction" }],
    seats: [{ balance: 800, position: 5 }, { balance: 650, position: 3 }],
    tiles: Array.from({ length: 40 }, () => [-1, 0, false, 0]),
  };
  const result = JSON.parse(answer({
    messages: [
      system("Maximize the acting seat's final cash. Choose a legal move. Reply only with JSON containing index, a zero-based integer into moves."),
      user(JSON.stringify(board)),
    ], max_completion_tokens: 256,
  }));
  assert.ok(Number.isInteger(result.index) && board.moves[result.index]);
});
