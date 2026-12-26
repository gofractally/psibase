import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { serve, home } from "../host.mjs";

const key = "sk-test-local-only-dummy";
const model = "fixture-model";
const prompt = "Return a JSON edit for the test project.";
const reply = '{"summary":"Example","edits":[]}';
const local = globalThis.fetch;
function answer(text = reply, status = "completed") {
  return Response.json({
    status,
    output: [
      { type: "reasoning", summary: [] },
      {
        type: "message",
        role: "assistant",
        content: [{ type: "output_text", text }],
      },
    ],
  });
}
async function start(t, mock = () => answer(), aiModel = model) {
  const before = process.env.OPENAI_API_KEY;
  process.env.OPENAI_API_KEY = key;
  t.after(() => {
    if (before === undefined) delete process.env.OPENAI_API_KEY;
    else process.env.OPENAI_API_KEY = before;
  });
  const upstream = t.mock.method(globalThis, "fetch", mock);
  const server = await serve({ port: 0, aiModel: aiModel || undefined });
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });
  const origin = "http://127.0.0.1:" + server.address().port;
  const get = (path, headers = {}) => local(origin + path, { headers });
  const session = async () => (await get("/ai/session")).json();
  const initial = await session();
  const post = (body = { prompt }, headers = {}, signal) =>
    local(origin + "/ai/propose", {
      method: "POST",
      signal,
      headers: {
        origin,
        "x-pside-ai": initial?.token || "off",
        "content-type": "application/json",
        ...headers,
      },
      body: typeof body === "string" ? body : JSON.stringify(body),
    });
  return { get, post, session, upstream, initial, origin };
}

test("CLI requires an explicit model and keeps publication separate", () => {
  for (const [args, error] of [
    [["web", "--ai-model", model], /OPENAI_API_KEY/],
    [["web", "--ai-model", model, "--allow-deploy"], /separate sessions/],
    [["web", "--ai-model", "https://example.invalid"], /model ID/],
    [["web", "--ai-model", key], /model ID/],
    [["new", "--ai-model", model], /only with pside web/],
  ]) {
    const run = spawnSync(process.execPath, ["pside.mjs", ...args], {
      cwd: home,
      timeout: 4000,
      encoding: "utf8",
      env: { ...process.env, OPENAI_API_KEY: "" },
    });
    assert.equal(run.status, 1);
    assert.match(run.stderr, error);
    assert.ok(!run.stderr.includes(key));
  }
});

test("no opt-in means no session even with a key", async (t) => {
  const { initial, post, get, upstream } = await start(t, undefined, null);
  assert.equal(initial, null);
  assert.equal((await post()).status, 403);
  assert.equal((await get("/ai-relay.mjs")).status, 404);
  for (const module of ["ai-panel", "ai-core", "ai-check"])
    assert.equal((await get("/" + module + ".mjs")).status, 200);
  assert.equal(upstream.mock.callCount(), 0);
});

test("only a local browser with its capability can send a bounded prompt", async (t) => {
  const { initial, post, get, upstream, session, origin } = await start(t);
  assert.deepEqual(initial, { model, remaining: 12, token: initial.token });
  assert.match(initial.token, /^[a-f0-9]{64}$/);
  assert.equal(
    (await get("/ai/session")).headers.get("cache-control"),
    "no-store",
  );
  assert.equal(await (await get("/target.json")).json(), null);
  assert.equal((await get("/ai/session", { origin: "null" })).status, 403);
  assert.equal((await get("/ai/session?x=1")).status, 403);
  for (const headers of [
    { origin: "null" },
    { origin: "https://elsewhere.invalid" },
    { "x-pside-ai": "" },
    { "x-pside-ai": "wrong" },
    { "content-type": "text/plain" },
  ])
    assert.equal((await post({ prompt }, headers)).status, 403);
  const publish = await local(origin + "/publish", {
    method: "POST",
    headers: {
      origin,
      "x-pside-session": initial.token,
      "content-type": "application/json",
    },
    body: "{}",
  });
  assert.equal(publish.status, 403);
  for (const body of [
    "{",
    "null",
    [],
    { prompt: 1 },
    { prompt: " " },
    { prompt, model },
    { prompt, tools: [] },
    { prompt: "a".repeat(48001) },
  ])
    assert.equal((await post(body)).status, 400);
  assert.equal((await post("x".repeat(300001))).status, 413);
  assert.deepEqual(await session(), initial);
  assert.equal(upstream.mock.callCount(), 0);
  const valid = "a".repeat(48000);
  assert.deepEqual(await (await post({ prompt: valid })).json(), {
    reply,
    remaining: 11,
  });
  const [url, opts] = upstream.mock.calls[0].arguments;
  assert.equal(url, "https://api.openai.com/v1/responses");
  assert.equal(opts.method, "POST");
  assert.equal(opts.headers.Authorization, "Bearer " + key);
  assert.equal(opts.redirect, "error");
  assert.ok(!opts.body.includes(key));
  const body = JSON.parse(opts.body);
  assert.equal(body.model, model);
  assert.equal(body.store, false);
  assert.equal(body.input, valid);
  assert.equal(body.max_output_tokens, 8192);
  assert.deepEqual(body.text, { format: { type: "json_object" } });
  assert.equal(body.tools, undefined);
});

test("invalid upstream replies and provider errors never echo private details", async (t) => {
  const replies = [
    () => {
      throw Error(key);
    },
    () => new Response(key, { status: 401 }),
    () => new Response(key, { status: 429 }),
    () => new Response(key, { status: 500 }),
    () => answer(reply, "incomplete"),
    () => answer("[]"),
    () => answer(JSON.stringify({ text: key })),
    () => new Response("{"),
    () =>
      Response.json({
        status: "completed",
        output: [
          {
            type: "message",
            role: "assistant",
            content: [{ type: "refusal", refusal: key }],
          },
        ],
      }),
    () => answer(JSON.stringify({ text: "x".repeat(600000) })),
  ];
  const { post, session } = await start(t, () => replies.shift()());
  while (replies.length) {
    const response = await post();
    assert.ok([429, 502].includes(response.status));
    const error = await response.json();
    assert.deepEqual(Object.keys(error), ["error"]);
    assert.ok(!error.error.includes(key));
    assert.ok(!error.error.includes(prompt));
  }
  assert.equal((await session()).remaining, 2);
});

test("one local session has a fixed upstream budget", async (t) => {
  const { post, session, upstream } = await start(t);
  for (let remaining = 11; remaining >= 0; remaining--)
    assert.deepEqual(await (await post()).json(), { reply, remaining });
  assert.equal((await session()).remaining, 0);
  assert.equal((await post()).status, 429);
  assert.equal(upstream.mock.callCount(), 12);
});

test(
  "an overlapping request is refused and disconnect cancels the provider",
  { timeout: 5000 },
  async (t) => {
    const started = Promise.withResolvers();
    const cancelled = Promise.withResolvers();
    const { post, session, upstream } = await start(t, (_, { signal }) => {
      started.resolve();
      return new Promise((resolve, reject) => {
        signal.addEventListener("abort", () => {
          cancelled.resolve();
          reject(signal.reason);
        });
      });
    });
    const peer = new AbortController();
    const request = post({ prompt }, {}, peer.signal);
    await started.promise;
    assert.equal((await post()).status, 409);
    peer.abort();
    await assert.rejects(request, { name: "AbortError" });
    await cancelled.promise;
    assert.equal(upstream.mock.callCount(), 1);
    assert.equal((await session()).remaining, 11);
  },
);

test(
  "provider timeout releases the busy slot",
  { timeout: 5000 },
  async (t) => {
    const original = AbortSignal.timeout;
    t.mock.method(AbortSignal, "timeout", (ms) =>
      original(ms === 90000 ? 25 : ms),
    );
    let first = true;
    const { post } = await start(t, (_, { signal }) => {
      if (!first) return answer();
      first = false;
      return new Promise((resolve, reject) =>
        signal.addEventListener("abort", () => reject(signal.reason)),
      );
    });
    assert.equal((await post()).status, 504);
    assert.equal((await post()).status, 200);
  },
);

test("agent relay accepts one supported function call and blocks mixed replies", async (t) => {
  const call = {
    type: "function_call",
    name: "dependencies",
    arguments: '{"action":"list"}',
  };
  const replies = [[call], [call, call], [{ ...call, name: "publish" }]];
  const { post, upstream } = await start(t, () =>
    Response.json({ status: "completed", output: replies.shift() }),
  );
  const body = {
    prompt: "You are a developer in PsiDE. Respond with one JSON tool call.",
  };
  const result = await post(body);
  assert.equal(result.status, 200);
  assert.deepEqual(JSON.parse((await result.json()).reply), {
    tool: "dependencies",
    action: "list",
  });
  const data = JSON.parse(upstream.mock.calls[0].arguments[1].body);
  assert(data.tools.some((t) => t.name === "dependencies"));
  assert.equal(data.parallel_tool_calls, false);
  assert.equal((await post(body)).status, 502);
  assert.equal((await post(body)).status, 502);
});
