import assert from "node:assert/strict";
import test from "node:test";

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
          message: {
            content: null,
            tool_calls: [{ function: command }],
          },
        },
      ],
    };
    const reply = aiReply(format === "chat" ? chat : output, format, prompt);
    assert.deepEqual(JSON.parse(reply), {
      tool: "debug",
      action: "stepInto",
    });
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
          return JSON.stringify({
            ...provider,
            connection: "single",
          });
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
  const [client] = await discoverAI(plugin);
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
  const [client] = await discoverAI(plugin);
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

test("Every cloud model uses the selected provider and the app's own tool definitions", async () => {
  for (const name of ["claude", "grok", "gemini"]) {
    const selected = { ...local, provider: name, connection: "active" };
    const handler = station(() => {});
    handler.plugin.call = async (method, args) => {
      if (method === "ai_status") return JSON.stringify(selected);
      if (method === "ai_submit") {
        const req = JSON.parse(args.request);
        assert.equal(req.provider, name);
        assert.equal(req.format, "chat");
        assert.equal(req.connection, "active");
        assert(req.input.tools.some((t) => t.function.name === "debug"));
        return "job";
      }
      if (method === "ai_poll")
        return JSON.stringify({
          state: "done",
          reply: JSON.stringify({
            choices: [
              {
                finish_reason: "tool_calls",
                message: {
                  content: name === "claude" ? "Inspecting." : null,
                  tool_calls: [{ function: command }],
                },
              },
            ],
          }),
        });
      throw Error("Unexpected call");
    };
    const [client] = await discoverAI(handler.plugin);
    assert.equal(
      JSON.parse(await client.ask(prompt, new AbortController().signal)).action,
      "stepInto",
    );
  }
});

test("Opening is silent and only an explicit refresh can ask to share models", async () => {
  const { plugin } = station(() => {});
  const methods = [];
  const models = [
    { ...provider, model: "large", connection: "one" },
    { ...provider, model: "small", connection: "two" },
    { ...local, model: "small", connection: "three" },
  ];
  const submitted = [];
  plugin.call = async (method, args) => {
    methods.push(method);
    switch (method) {
      case "ai_status":
        return JSON.stringify({ ...models[0], models: [] });
      case "ai_models":
        return JSON.stringify({ ...models[0], models });
      case "ai_submit":
        submitted.push(JSON.parse(args.request));
        return "job";
      case "ai_poll":
        return JSON.stringify({
          state: "done",
          reply: JSON.stringify(output),
        });
      default:
        throw Error("Unexpected plugin call");
    }
  };
  assert.deepEqual(await discoverAI(plugin), []);
  assert.deepEqual(methods, ["ai_status"]);
  const choices = await discoverAI(plugin, { interactive: true });
  assert.deepEqual(methods, ["ai_status", "ai_models"]);
  assert.deepEqual(
    choices.map((m) => m.connection),
    ["one", "two", "three"],
  );
  const chosen = choices[1];
  const signal = AbortSignal.timeout(1000);
  await chosen.ask(prompt, signal);
  models.reverse();
  await discoverAI(plugin, { interactive: true });
  await chosen.ask(prompt, signal);
  assert.equal(submitted.length, 2);
  for (const req of submitted) {
    assert.equal(req.provider, "openai");
    assert.equal(req.connection, "two");
    assert.equal(req.input.model, "small");
  }
});

test("Discovery rejects stale account results and ignores unpinned, duplicate or unsupported models", async () => {
  const { plugin, account } = station(() => {});
  const model = { ...provider, connection: "approved" };
  const response = JSON.stringify({
    models: [
      provider,
      null,
      model,
      model,
      { ...model, connection: "other", provider: "unknown" },
      {
        ...model,
        connection: "embedding",
        capabilities: { chat: false },
      },
      {
        ...model,
        connection: "no-tools",
        capabilities: { tools: false },
      },
    ],
  });
  plugin.call = async () => response;
  assert.deepEqual(
    (await discoverAI(plugin)).map((m) => m.connection),
    ["approved"],
  );
  plugin.call = async () => {
    account.user = "bob";
    return response;
  };
  await assert.rejects(
    discoverAI(plugin, { interactive: true }),
    /Home account changed/,
  );
});

test("Apple Intelligence uses bounded draft messages through Home without function tools", async () => {
  const apple = {
    ...local,
    provider: "apple",
    model: "apple-on-device",
    connection: "connected",
    capabilities: { tools: false, chat: true, vision: false },
  };
  const model = await discoverAI({
    state: () => ({ user: "test", session: 1 }),
    call: async () => JSON.stringify({ models: [apple] }),
  });
  assert.equal(model.length, 1);
  const request = aiRequest(apple, "Describe this file.");
  assert.equal(request.connection, apple.connection);
  assert.equal(request.input.tools, undefined);
  assert.equal(request.input.response_format.type, "json_object");
  assert.match(request.input.messages[0].content, /PsiDE/);
  assert.throws(() => aiRequest(apple, "a".repeat(10801)));
  assert.throws(() =>
    aiRequest(apple, "preview", "data:image/jpeg;base64,AAAA"),
  );
});

test("On-device prompts preserve literal source, the latest task and credential checks", async () => {
  const { makePrompt } = await import("../ai-core.mjs");
  const path = "src/main.tsx",
    content = 'const title = "Hello";\nrender(title)';
  const files = new Map([[path, new TextEncoder().encode(content)]]);
  const build = (text) => makePrompt(files, new Set([path]), text, [], true);
  const value = build("Rename the title");
  assert(value.includes(content));
  assert(value.endsWith("Rename the title"));
  assert.throws(() => build('password="ABCDEFGHIJKL"'));
});

test("AI setup returns once to the original Home session and never grants access", async () => {
  const { visitAI } = await import("../ai-client.mjs");
  for (const reason of ["return", "switch", "silentSwitch", "close", "openError"]) {
    const state = { user: "alice", session: 1 };
    const events = [];
    let visibility, sessionChanged, stopped = 0;
    const dock = {
      open(app, route) {
        assert.equal(app, "ai");
        assert.equal(route, "/?share=pside");
        if (reason === "openError") throw Error("closed");
      },
      onVisibility(cb) { visibility = cb; return () => stopped++; },
    };
    const plugin = {
      state: () => ({ ...state }),
      onSession(cb) { sessionChanged = cb; return () => stopped++; },
    };
    const go = () => visitAI(dock, plugin, () => events.push("resume"), () => events.push("logout"));
    if (reason === "openError") {
      assert.throws(go, /closed/);
    } else {
      const stop = go();
      visibility(true);
      assert.deepEqual(events, []);
      visibility(false);
      if (reason === "close") stop();
      if (reason === "switch") sessionChanged();
      if (reason === "silentSwitch") state.session++;
      visibility(true);
      visibility(false);
      visibility(true);
      stop();
    }
    assert.equal(stopped, 2);
    assert.deepEqual(events, reason === "return" ? ["resume"] :
      ["switch", "silentSwitch"].includes(reason) ? ["logout"] : []);
  }
});

test("local models may introduce one validated tool, never a second or an unlisted one", async () => {
  const { LocalToolError } = await import("../ai-client.mjs");
  const chat = (...calls) => ({ choices: [{ finish_reason: "tool_calls",
    message: { content: "One moment.", tool_calls: calls.map(f => ({function:f})) } }] });
  const parse = body => aiReply(body, "chat", prompt, "local");
  assert.equal(JSON.parse(parse(chat(command))).action, "stepInto");
  assert.throws(() => parse(chat(command, command)), LocalToolError);
  assert.throws(() => parse(chat({name:"deploy",arguments:"{}"})), LocalToolError);
  assert.throws(() => parse({choices:[{finish_reason:"stop",message:{refusal:"no"}}]}), /declined/);
});
