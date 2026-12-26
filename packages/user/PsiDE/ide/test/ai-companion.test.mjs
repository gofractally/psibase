import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer, request } from "node:http";
import test from "node:test";
import { createCompanion } from "../ai-companion.mjs";
import { makePrompt } from "../ai-core.mjs";

const origin = "https://pside.tix31.localhost:9657";
const host = "bridge.tix31.localhost:9667";
const key = "sk-test-companion-local-fixture-only";
const reply = JSON.stringify({ message: "okay", edits: [] });
const prompt = 'Replace "One Seat" with "Workshop Pass"';

// A self-contained 1×1 grayscale JPEG. No screen or file access is needed.
const previewImage =
  "data:image/jpeg;base64,/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAFAABAAAAAAAAAAAAAAAAAAAAAP/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AP//Z";
const visionBody = { prompt: "Review this preview.", image: previewImage };
const visionTarget = {
  origin: "http://127.0.0.1:55444",
  format: "openai",
  model: "local/vision-test",
};

function completed(text = reply) {
  return Response.json({
    status: "completed",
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

// Use HTTP for the actual listener. All outbound fetches, model runners and
// native key prompts are test doubles, including for negative cases.
async function bridge(
  t,
  fetchReply = () => completed(),
  available = true,
  local,
) {
  const cloud = t.mock.method(globalThis, "fetch", async (...args) =>
    fetchReply(...args),
  );
  const studio = t.mock.fn(async () => reply);
  const scanStudio = t.mock.fn(async () => (available ? studio : null));
  const keyPrompt = t.mock.fn(async () => key);
  const server = createServer(
    createCompanion({
      origin,
      host,
      studio: available ? studio : null,
      scanStudio,
      local,
      apple: null,
      keyPrompt,
    }),
  );
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });

  async function send(path, { method = "GET", token, body, headers } = {}) {
    const wire = typeof body === "string" ? body : JSON.stringify(body);
    const fields = {
      host,
      origin,
      ...(token && { "x-pside-ai": token }),
      ...(wire !== undefined && {
        "content-type": "application/json",
        "content-length": Buffer.byteLength(wire),
      }),
      ...headers,
    };
    for (const name of Object.keys(fields))
      if (fields[name] === undefined) delete fields[name];
    const req = request({
      hostname: "127.0.0.1",
      port: server.address().port,
      method,
      path,
      headers: fields,
      agent: false,
    });
    req.setTimeout(4_000, () =>
      req.destroy(Error("Local companion timed out.")),
    );
    const pending = once(req, "response");
    req.end(wire);
    const [res] = await pending;
    res.setEncoding("utf8");
    let text = "";
    for await (const chunk of res) text += chunk;
    assert.ok(!text.includes(key), "The browser received the companion key.");
    assert.ok(
      !JSON.stringify(res.headers).includes(key),
      "Key in response headers.",
    );
    return { status: res.statusCode, headers: res.headers, text };
  }
  const session = async () => {
    const response = await send("/ai/session");
    assert.equal(response.headers["access-control-allow-origin"], origin);
    assert.match(response.headers["cache-control"] || "", /no-store/i);
    const info = okay(response);
    assert.equal(typeof info.token, "string");
    assert.ok(info.token.length >= 32);
    return info;
  };
  const post = (action, token, body = {}, headers) =>
    send("/ai/" + action, { method: "POST", token, body, headers });
  return {
    cloud,
    studio,
    scanStudio,
    keyPrompt,
    send,
    post,
    session,
    setAvailable(value) {
      available = value;
    },
  };
}

function okay(response) {
  assert.equal(response.status, 200);
  return JSON.parse(response.text);
}
function refused(response) {
  assert.ok(
    response.status >= 400 && response.status < 500,
    "Expected a client error, got " + response.status,
  );
}

test("only the configured PsiDE origin and bridge host can obtain a session", async (t) => {
  const { send, session, cloud, keyPrompt } = await bridge(t);
  for (const headers of [
    { origin: undefined },
    { origin: "null" },
    { origin: "https://home.tix31.localhost:9657" },
    { origin: origin.replace("https:", "http:") },
    { origin: origin.replace("9657", "9658") },
    { host: "example.invalid:9667" },
  ]) {
    const response = await send("/ai/session", { headers });
    refused(response);
    if (headers.origin !== undefined && headers.origin !== origin) {
      const allowed = response.headers["access-control-allow-origin"];
      assert.notEqual(allowed, "*");
      assert.notEqual(allowed, headers.origin);
    }
  }
  const info = await session();
  assert.ok(info.models.includes("studio"));
  assert.ok(info.models.includes("practice"));
  assert.equal(info.canConnect, true);
  assert.equal(cloud.mock.callCount(), 0);
  assert.equal(keyPrompt.mock.callCount(), 0);
});

test("browser preflight grants only the expected origin, method and headers", async (t) => {
  const { send, cloud, keyPrompt } = await bridge(t);
  const preflight = (site, method) =>
    send("/ai/connect", {
      method: "OPTIONS",
      headers: {
        origin: site,
        "access-control-request-method": method,
        "access-control-request-headers": "content-type,x-pside-ai",
      },
    });
  const result = await preflight(origin, "POST");
  assert.equal(result.status, 204);
  assert.equal(result.headers["access-control-allow-origin"], origin);
  assert.equal(result.headers["access-control-allow-methods"], "POST");
  assert.deepEqual(
    result.headers["access-control-allow-headers"]
      .toLowerCase()
      .split(/,\s*/)
      .sort(),
    ["content-type", "x-pside-ai"],
  );
  refused(await preflight("https://other.invalid", "POST"));
  refused(await preflight(origin, "GET"));
  refused(await send("/ai/connect"));
  assert.equal(keyPrompt.mock.callCount(), 0);
  assert.equal(cloud.mock.callCount(), 0);
});

test("capabilities are required even for local inference and native prompts", async (t) => {
  const { post, session, studio, scanStudio, keyPrompt, cloud } =
    await bridge(t);
  const { token } = await session();
  for (const action of [
    "practice",
    "studio",
    "refresh",
    "connect",
    "openai",
    "disconnect",
  ]) {
    const body = ["connect", "disconnect", "refresh"].includes(action)
      ? {}
      : { prompt };
    for (const headers of [
      { "x-pside-ai": undefined },
      { "x-pside-ai": "other-session" },
      { origin: "https://other.invalid" },
      { host: "another.invalid" },
      { "content-type": "text/plain" },
    ])
      refused(await post(action, token, body, headers));
  }
  refused(await post("openai", token, { prompt }));
  refused(await post("publish", token, { prompt }));
  refused(await post("apple", token, { prompt }));
  refused(await post("connect", token, { key: "browser-supplied-key" }));
  refused(await post("disconnect", token, { prompt }));
  for (const body of [
    { prompt },
    { model: "other" },
    { url: "http://example.invalid" },
    "[]",
  ])
    refused(await post("refresh", token, body));
  assert.equal(scanStudio.mock.callCount(), 0);
  assert.equal(studio.mock.callCount(), 0);
  assert.equal(keyPrompt.mock.callCount(), 0);
  assert.equal(cloud.mock.callCount(), 0);
});

test("refresh finds and loses only the configured local model without replacing the tab grant", async (t) => {
  const { post, session, studio, scanStudio, keyPrompt, cloud, setAvailable } =
    await bridge(t, undefined, false);
  const { token, models } = await session();
  assert.deepEqual(models, ["practice"]);
  refused(await post("studio", token, { prompt }));
  const { deadline } = okay(await post("connect", token));
  setAvailable(true);
  assert.deepEqual(okay(await post("refresh", token)), {
    models: ["studio", "practice"],
  });
  assert.equal(scanStudio.mock.callCount(), 1);
  assert.equal(studio.mock.callCount(), 0);
  assert.equal(keyPrompt.mock.callCount(), 1);
  assert.equal(cloud.mock.callCount(), 0);
  assert.equal(okay(await post("studio", token, { prompt })).reply, reply);
  const other = await session();
  assert.ok(other.models.includes("studio"));
  refused(await post("openai", other.token, { prompt }));
  assert.equal(okay(await post("openai", token, { prompt })).remaining, 11);
  t.mock.method(Date, "now", () => deadline - 5000);
  setAvailable(false);
  assert.deepEqual(okay(await post("refresh", token)), {
    models: ["practice"],
  });
  refused(await post("studio", token, { prompt }));
  assert.equal(okay(await post("openai", token, { prompt })).remaining, 10);
  t.mock.method(Date, "now", () => deadline + 1);
  refused(await post("refresh", token));
  refused(await post("openai", token, { prompt }));
  assert.equal(scanStudio.mock.callCount(), 2);
  assert.equal(studio.mock.callCount(), 1);
  assert.equal(cloud.mock.callCount(), 2);
});

test("practice and studio stay local and reject malformed requests before inference", async (t) => {
  const { post, session, studio, cloud, keyPrompt } = await bridge(t);
  const { token } = await session();
  for (const body of [
    "{",
    "null",
    [],
    {},
    { prompt: 7 },
    { prompt: " " },
    { prompt, tools: [] },
    { prompt: "x".repeat(48_001) },
  ])
    refused(await post("studio", token, body));
  assert.equal(studio.mock.callCount(), 0);
  const path = "src/main.tsx";
  const files = new Map([[path, Buffer.from("<h1>One Seat</h1>")]]);
  const input = makePrompt(files, new Set([path]), prompt);
  const practice = okay(await post("practice", token, { prompt: input }));
  const edits = JSON.parse(practice.reply).edits;
  assert.equal(edits.length, 1);
  assert.equal(edits[0].path, path);
  assert.equal(edits[0].replace, "Workshop Pass");
  assert.equal(
    okay(await post("studio", token, { prompt: input })).reply,
    reply,
  );
  assert.equal(studio.mock.callCount(), 1);
  const [selected, signal] = studio.mock.calls[0].arguments;
  assert.equal(selected, input);
  assert.ok(signal instanceof AbortSignal);
  assert.equal(keyPrompt.mock.callCount(), 0);
  assert.equal(cloud.mock.callCount(), 0);
});

test("connecting authorizes only this tab and never sends a prompt on its own", async (t) => {
  const { post, session, cloud, keyPrompt } = await bridge(t);
  const { token } = await session();
  const connection = okay(await post("connect", token));
  assert.equal(connection.remaining, 12);
  assert.ok(keyPrompt.mock.calls[0].arguments[0] instanceof AbortSignal);
  refused(await post("connect", token));
  assert.ok(connection.model);
  assert.equal(keyPrompt.mock.callCount(), 1);
  assert.equal(cloud.mock.callCount(), 0);
  const other = await session();
  assert.notEqual(other.token, token);
  refused(await post("openai", other.token, { prompt }));
  for (const extra of [
    { url: "https://example.invalid" },
    { model: "other-model" },
    { tools: [{ type: "web_search" }] },
    { headers: { authorization: "other" } },
    { store: true },
  ])
    refused(await post("openai", token, { prompt, ...extra }));
  assert.equal(cloud.mock.callCount(), 0);
  const result = okay(await post("openai", token, { prompt }));
  assert.equal(result.remaining, 11);
  assert.equal(result.reply, reply);
  assert.equal(cloud.mock.callCount(), 1);
  const [url, options] = cloud.mock.calls[0].arguments;
  assert.equal(String(url), "https://api.openai.com/v1/responses");
  assert.equal(options.method, "POST");
  assert.equal(options.redirect, "error");
  assert.equal(
    new Headers(options.headers).get("authorization"),
    "Bearer " + key,
  );
  assert.ok(!options.body.includes(key));
  assert.ok(!options.body.includes(token));
  const payload = JSON.parse(options.body);
  assert.equal(payload.model, connection.model);
  assert.equal(payload.input, prompt);
  assert.equal(payload.store, false);
  assert.equal(payload.tools, undefined);
  const revoked = await post("disconnect", token);
  assert.ok(revoked.status >= 200 && revoked.status < 300);
  refused(await post("openai", token, { prompt }));
  assert.equal(cloud.mock.callCount(), 1);
});

test("the browser never receives upstream errors, reflected keys or failed drafts", async (t) => {
  const fixtures = [
    () => {
      throw Error(key + prompt);
    },
    () => new Response(key + prompt, { status: 401 }),
    () => completed(JSON.stringify({ message: key, edits: [] })),
    () => Response.json({ status: "incomplete", output: [] }),
  ];
  const { post, session, cloud } = await bridge(t, () => fixtures.shift()());
  const { token } = await session();
  okay(await post("connect", token));
  for (let i = 0; i < 4; i++) {
    const failure = await post("openai", token, { prompt });
    assert.ok(failure.status >= 400);
    assert.ok(!failure.text.includes(prompt));
  }
  assert.equal(cloud.mock.callCount(), 4);
});

test("expiry invalidates the grant and token without contacting any model", async (t) => {
  const { post, session, cloud, studio, keyPrompt } = await bridge(t);
  const { token } = await session();
  const { deadline } = okay(await post("connect", token));
  assert.ok(deadline > Date.now());
  t.mock.method(Date, "now", () => deadline + 1);
  refused(await post("openai", token, { prompt }));
  refused(await post("studio", token, { prompt }));
  refused(await post("connect", token));
  assert.equal(keyPrompt.mock.callCount(), 1);
  assert.equal(cloud.mock.callCount(), 0);
  assert.equal(studio.mock.callCount(), 0);
});

test("the cloud budget stops before the thirteenth upstream request", async (t) => {
  const { post, session, cloud, keyPrompt } = await bridge(t);
  const { token } = await session();
  okay(await post("connect", token));
  for (let i = 0; i < 12; i++)
    assert.equal(okay(await post("openai", token, { prompt })).reply, reply);
  refused(await post("openai", token, { prompt }));
  assert.equal(cloud.mock.callCount(), 12);
  assert.equal(keyPrompt.mock.callCount(), 1);
});

test("a chosen local server and listed model stay pinned to a tab", async (t) => {
  const address = "http://127.0.0.1:55444";
  const confirm = t.mock.fn(async () => true),
    discover = t.mock.fn(async (origin) => ({
      origin,
      models: ["one", "two"],
      format: "lmstudio",
    })),
    save = t.mock.fn(() => {}),
    ask = t.mock.fn(async () => reply);
  const { session, post } = await bridge(t, undefined, false, {
    confirm,
    discover,
    save,
    ask,
  });
  const { token, models } = await session();
  assert.deepEqual(models, ["practice"]);
  const other = (await session()).token;
  const target = { origin: address, model: "one" };
  refused(await post("select", token, target));
  refused(await post("discover", token, { origin: address, prompt }));
  refused(await post("discover", token, { origin: "https://other.example" }));
  refused(
    await post(
      "discover",
      token,
      { origin: address },
      { origin: "https://other.invalid" },
    ),
  );
  refused(
    await post(
      "discover",
      token,
      { origin: address },
      { "x-pside-ai": undefined },
    ),
  );
  assert.equal(confirm.mock.callCount(), 0);
  assert.deepEqual(
    okay(await post("discover", token, { origin: "localhost:55444/v1" })),
    { origin: address, models: ["one", "two"] },
  );
  assert.equal(confirm.mock.callCount(), 1);
  assert.equal(ask.mock.callCount(), 0);
  refused(await post("select", other, target));
  refused(await post("select", token, { ...target, model: "unknown" }));
  refused(await post("select", token, { ...target, origin: "localhost:1234" }));
  assert.equal(save.mock.callCount(), 0);
  const result = okay(await post("select", token, target));
  assert.deepEqual(result, {
    models: ["studio", "practice"],
    studioOrigin: address,
    studioModel: "one",
  });
  assert.deepEqual(save.mock.calls[0].arguments[0], {
    ...target,
    format: "lmstudio",
  });
  const next = await session();
  assert.equal(next.studioModel, "one");
  refused(await post("studio", other, { prompt }));
  okay(await post("discover", token, { origin: address }));
  okay(await post("select", token, { ...target, model: "two" }));
  assert.equal(confirm.mock.callCount(), 1);
  okay(await post("studio", next.token, { prompt }));
  okay(await post("studio", token, { prompt }));
  assert.deepEqual(
    ask.mock.calls.map((c) => c.arguments[2].model),
    ["one", "two"],
  );
  refused(await post("vision", other, visionBody));
  okay(await post("vision", next.token, visionBody));
  okay(await post("vision", token, visionBody));
  assert.deepEqual(
    ask.mock.calls.slice(2).map((c) => [c.arguments[2].model, c.arguments[3]]),
    [
      ["one", previewImage],
      ["two", previewImage],
    ],
  );
  assert.equal((await post("refresh", token)).status, 200);
  refused(await post("studio", token, { prompt, origin: address }));
});
test("declining the Mac consent dialog prevents discovery", async (t) => {
  const discover = t.mock.fn(async () => {}),
    confirm = t.mock.fn(async () => false);
  const { session, post } = await bridge(t, undefined, false, {
    discover,
    confirm,
  });
  const { token } = await session();
  refused(await post("discover", token, { origin: "http://localhost:54987" }));
  assert.equal(confirm.mock.callCount(), 1);
  assert.equal(discover.mock.callCount(), 0);
});

test("vision requires a ready local selection even when a legacy text runner exists", async (t) => {
  const { session, post, studio, cloud, keyPrompt } = await bridge(t);
  const { token } = await session();
  refused(await post("vision", token, visionBody));
  refused(await post("studio", token, visionBody));
  assert.equal(studio.mock.callCount(), 0);
  assert.equal(cloud.mock.callCount(), 0);
  assert.equal(keyPrompt.mock.callCount(), 0);
});

test("vision accepts only an authenticated prompt and bounded inline JPEG for the current tab", async (t) => {
  const ask = t.mock.fn(async () => reply);
  const { session, post, cloud, studio, keyPrompt } = await bridge(
    t,
    undefined,
    true,
    {
      settings: visionTarget,
      ready: true,
      ask,
    },
  );
  const { token } = await session();
  for (const headers of [
    { "x-pside-ai": undefined },
    { "x-pside-ai": "not-this-tab" },
    { "content-type": "text/plain" },
    { host: "other.invalid" },
    { origin: "https://other.invalid" },
  ])
    refused(await post("vision", token, visionBody, headers));

  for (const bad of [
    "not valid json",
    [],
    { prompt },
    { image: previewImage },
    { ...visionBody, prompt: "   " },
    { ...visionBody, prompt: 1 },
    { ...visionBody, prompt: "a".repeat(48001) },
    { ...visionBody, origin: visionTarget.origin },
    { ...visionBody, model: "other" },
    { ...visionBody, endpoint: "https://example.invalid" },
    { ...visionBody, headers: {} },
    { ...visionBody, image: null },
    { ...visionBody, image: { url: previewImage } },
    { ...visionBody, image: "https://example.invalid/preview.jpg" },
    { ...visionBody, image: "data:image/jpeg;base64,/9j/x" },
    { ...visionBody, image: previewImage.slice(0, -4) },
    { ...visionBody, image: previewImage.replace("jpeg", "png") },
    { ...visionBody, image: previewImage + "!" },
    { ...visionBody, image: previewImage + "=" },
    {
      ...visionBody,
      image: "data:image/jpeg;base64,/9j/" + "A".repeat(2_100_000) + "/9k=",
    },
  ])
    refused(await post("vision", token, bad));
  // The declared length alone must reject the request before reading a body.
  const oversize = await post("vision", token, "", {
    "content-length": "2400001",
  });
  assert.equal(oversize.status, 413);
  assert.equal(keyPrompt.mock.callCount(), 0);

  // Even when a cloud session is connected, the other routes are text only.
  okay(await post("connect", token));
  for (const route of ["studio", "practice", "apple", "openai"])
    refused(await post(route, token, visionBody));
  assert.equal(ask.mock.callCount(), 0);
  assert.equal(studio.mock.callCount(), 0);
  assert.deepEqual(okay(await post("vision", token, visionBody)), { reply });
  assert.equal(ask.mock.callCount(), 1);
  const [text, signal, target, image] = ask.mock.calls[0].arguments;
  assert.equal(text, visionBody.prompt);
  assert(signal instanceof AbortSignal);
  assert.deepEqual(target, visionTarget);
  assert.equal(image, previewImage);
  assert.equal(cloud.mock.callCount(), 0);
  assert.equal(keyPrompt.mock.callCount(), 1);
});

test("a failed vision request never retries another provider or returns server details", async (t) => {
  const ask = t.mock.fn(async () => {
    throw Error("private model detail");
  });
  const { session, post, cloud, studio } = await bridge(t, undefined, true, {
    settings: visionTarget,
    ready: true,
    ask,
  });
  const { token } = await session();
  okay(await post("connect", token));
  const result = await post("vision", token, visionBody);
  assert.equal(result.status, 502);
  assert.doesNotMatch(result.text, /private model detail|data:image/);
  assert.equal(ask.mock.callCount(), 1);
  assert.equal(studio.mock.callCount(), 0);
  assert.equal(cloud.mock.callCount(), 0);
});
