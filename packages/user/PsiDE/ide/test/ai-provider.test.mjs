import assert from "node:assert/strict";
import test from "node:test";
import { once } from "node:events";
import { createServer, request } from "node:http";
import { createCompanion } from "../ai-companion.mjs";
import { inferenceProvider } from "../ai-provider.mjs";

const fixture = "sk-test-provider-fixture-only";
const origin = "https://ai.tix31.localhost:9657";
const host = "bridge.tix31.localhost:9667";
const query = {
  provider: "openai",
  format: "responses",
  purpose: "Play a turn",
  input: {
    input: "Select an action",
    tools: [
      {
        type: "function",
        name: "move",
        parameters: {
          type: "object",
          properties: { turn: { type: "number" } },
        },
      },
    ],
    reasoning: { effort: "low" },
    max_output_tokens: 321,
  },
};
const output = {
  output: [{ type: "function_call", name: "move", arguments: '{"turn":1}' }],
};

test("only AI's own origin holds a companion session, the key remains native", async (t) => {
  const cloud = t.mock.method(globalThis, "fetch", async () =>
    Response.json(output),
  );
  const keyPrompt = t.mock.fn(async () => ({ key: fixture, calls: 12 }));
  const server = createServer(
    createCompanion({ origin, host, keyPrompt, shared: true }),
  );
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });
  const send = async (route, token, body, site = origin) => {
    const wire = JSON.stringify(body);
    const req = request({
      hostname: "127.0.0.1",
      port: server.address().port,
      agent: false,
      path: "/ai/" + route,
      method: wire ? "POST" : "GET",
      headers: {
        host,
        origin: site,
        ...(token && { "x-pside-ai": token }),
        ...(wire && {
          "content-type": "application/json",
          "content-length": Buffer.byteLength(wire),
        }),
      },
    });
    const done = once(req, "response");
    req.end(wire);
    const [response] = await done;
    let text = "";
    for await (const chunk of response) text += chunk;
    assert.ok(!text.includes(fixture));
    return [response.statusCode, JSON.parse(text)];
  };
  const other = "https://pside.tix31.localhost:9657";
  assert.equal((await send("session", null, null, other))[0], 403);
  const [ok, session] = await send("session");
  assert.equal(ok, 200);
  const { token } = session;
  assert.equal((await send("connect", token, {}, other))[0], 403);
  assert.equal((await send("connect", null, {}))[0], 403);
  assert.equal((await send("connect", token, { key: "supplied" }))[0], 400);
  assert.equal(keyPrompt.mock.callCount(), 0);
  assert.equal((await send("connect", token, {}))[1].remaining, 12);
  assert.equal(keyPrompt.mock.calls[0].arguments[1], session.pairCode);
  assert.equal((await send("openai", token, query))[0], 403);
  assert.equal((await send("infer", token, query, other))[0], 403);
  const [code, response] = await send("infer", token, query);
  assert.equal(code, 200);
  assert.deepEqual(JSON.parse(response.reply), output);
  assert.equal(response.remaining, 11);
  const [url, options] = cloud.mock.calls[0].arguments;
  assert.equal(url, "https://api.openai.com/v1/responses");
  assert.equal(options.headers.Authorization, "Bearer " + fixture);
  assert.equal(options.redirect, "error");
  assert.deepEqual(JSON.parse(options.body), {
    ...query.input,
    model: session.cloudModel,
    store: false,
  });
  assert.equal((await send("disconnect", token, {}))[0], 200);
  assert.equal((await send("infer", token, query))[0], 403);
  assert.equal(cloud.mock.callCount(), 1);
});

test("provider rejects unapproved capabilities, endpoints, retrieval and credential echoes", async (t) => {
  const cloud = t.mock.method(globalThis, "fetch", async () =>
    Response.json({ value: fixture }),
  );
  const provider = inferenceProvider({
    model: "fixture",
    key: fixture,
    calls: 12,
  });
  const run = async (input) =>
    provider.run({ ...query, input: { ...query.input, ...input } });
  for (const item of [
    { tools: [{ type: "web_search" }] },
    { previous_response_id: "not-mine" },
    { input: [{ type: "item_reference", id: "id" }] },
    { input: [{ type: "input_image", image_url: "http://example.invalid" }] },
    { headers: {} },
    { model: "different" },
    { store: true },
    { stream: true },
    { max_output_tokens: 16385 },
  ]) {
    await assert.rejects(() => run(item));
  }
  assert.equal(cloud.mock.callCount(), 0);
  assert.equal(provider.session().remaining, 12);
  await assert.rejects(() => run({}));
  assert.equal(provider.session().remaining, 11);
});

test("local provider retains function schemas, inline images and structured output without credentials", async (t) => {
  const cloud = t.mock.method(globalThis, "fetch", async () =>
    Response.json({ choices: [{ message: { content: "ok" } }] }),
  );
  const model = "my/local-model";
  const provider = inferenceProvider({
    model,
    origin: "http://127.0.0.1:6123",
    calls: 12,
  });
  assert.throws(() =>
    inferenceProvider({ model, origin: "https://example.invalid" }),
  );
  const input = {
    messages: [
      {
        role: "user",
        content: [
          {
            type: "image_url",
            image_url: { url: "data:image/jpeg;base64,YWJj" },
          },
        ],
      },
    ],
    response_format: { type: "json_object" },
    tools: [{ type: "function", function: { name: "move" } }],
  };
  const send = () => provider.run({ provider: "local", format: "chat", input });
  for (let i = 0; i < 12; i++) await send();
  const [url, options] = cloud.mock.calls[0].arguments;
  assert.equal(url, "http://127.0.0.1:6123/v1/chat/completions");
  assert.deepEqual(JSON.parse(options.body), {
    model,
    ...input,
    max_tokens: 4096,
  });
  assert.ok(!options.headers.Authorization);
  await assert.rejects(send);
  assert.equal(cloud.mock.callCount(), 12);
});
