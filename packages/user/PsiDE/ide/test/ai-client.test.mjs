import test from "node:test";
import assert from "node:assert/strict";
import { aiReply, aiRequest, discoverAI } from "../ai-client.mjs";

const prompt =
  "You are a developer in PsiDE. Browser preview available. Test chain available. Source debugger available.";
const command = {
  name: "debug",
  arguments: JSON.stringify({ action: "stepInto" }),
};
const output = {
  status: "completed",
  output: [{ type: "function_call", ...command }],
};
const provider = {
  ready: true,
  provider: "openai",
  model: "test-model",
  formats: ["chat", "responses"],
  remaining: 12,
};
const local = { ...provider, provider: "local", formats: ["chat"] };

test("Shared providers preserve the debugger, preview and chain tool schemas", () => {
  for (const status of [provider, local]) {
    const { format, input } = aiRequest(status, prompt);
    const names = input.tools.map((tool) => tool.function?.name ?? tool.name);
    assert.ok(["debug", "preview", "chain"].every((n) => names.includes(n)));
    assert.equal(input.model, status.model);
    const chat = {
      choices: [
        {
          finish_reason: "tool_calls",
          message: { content: null, tool_calls: [{ function: command }] },
        },
      ],
    };
    const reply = aiReply(format === "chat" ? chat : output, format, prompt);
    assert.deepEqual(JSON.parse(reply), { tool: "debug", action: "stepInto" });
  }
  assert.throws(() => aiReply(output, "responses", "No debug capability."));
  assert.throws(() =>
    aiReply(
      { ...output, output: output.output.concat(output.output) },
      "responses",
      prompt,
    ),
  );
  assert.throws(() =>
    aiReply({ ...output, status: "incomplete" }, "responses", prompt),
  );
});

function station(handler) {
  const account = { user: "alice", session: 3 };
  const calls = [];
  const plugin = {
    state: () => account,
    async call(method, args) {
      calls.push(method);
      switch (method) {
        case "ai_status":
          return JSON.stringify(provider);
        case "ai_submit": {
          const req = JSON.parse(args.request);
          assert.equal(req.input.input, prompt);
          assert.equal(req.provider, "openai");
          assert.equal(req.input.model, provider.model);
          assert.ok(req.purpose);
          return "id42";
        }
        case "ai_poll":
          assert.equal(args.id, "id42");
          return handler();
        case "ai_cancel":
          assert.equal(args.id, "id42");
          return;
        default:
          throw Error("Unknown plugin method");
      }
    },
  };
  return { account, calls, plugin };
}
test("The assistant binds jobs to the current Home account and session", async () => {
  const { account, calls, plugin } = station(() =>
    JSON.stringify({ state: "done", reply: JSON.stringify(output) }),
  );
  const client = await discoverAI(plugin);
  assert.deepEqual(calls, ["ai_status"]);
  const signal = new AbortController().signal;
  assert.equal(JSON.parse(await client.ask(prompt, signal)).tool, "debug");
  account.session++;
  await assert.rejects(client.ask(prompt, signal), /Home account changed/);
  assert.deepEqual(calls, ["ai_status", "ai_submit", "ai_poll"]);
});
test("Stop cancels the submitted job and avoids subsequent polls", async () => {
  const controller = new AbortController();
  const { plugin, calls } = station(() => {
    queueMicrotask(() => controller.abort());
    return new Promise(() => {});
  });
  const client = await discoverAI(plugin);
  await assert.rejects(client.ask(prompt, controller.signal), {
    name: "AbortError",
  });
  assert.deepEqual(calls, ["ai_status", "ai_submit", "ai_poll", "ai_cancel"]);
});

test("A Home preview stays pinned to the chosen local connection", () => {
  const selected = { ...local, connection: "selected" };
  const jpeg = "data:image/jpeg;base64,ZmFrZQ==";
  const request = aiRequest(selected, prompt, jpeg);
  assert.equal(request.connection, "selected");
  assert.equal(request.input.messages[1].content[1].image_url.url, jpeg);
  assert.throws(() =>
    aiRequest({ ...provider, connection: "selected" }, prompt, jpeg),
  );
  assert.throws(() => aiRequest(local, prompt, jpeg));
  assert.throws(() =>
    aiRequest(selected, prompt, "https://example.org/preview"),
  );
});
