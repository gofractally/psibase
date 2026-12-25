import test from "node:test";
import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import {
  studioOrigin,
  discoverStudio,
  askStudio,
  localModel,
  StudioError,
} from "../ai-local.mjs";

// All traffic uses throwaway servers on ephemeral ports. No real model, cloud
// account, or user's default LM Studio instance participates in this suite.
async function fixture(t, handle) {
  const requests = [];
  const server = createServer(async (req, res) => {
    const chunks = [];
    for await (const c of req) chunks.push(c);
    const data = chunks.length ? JSON.parse(Buffer.concat(chunks)) : undefined;
    requests.push({
      method: req.method,
      path: req.url,
      headers: req.headers,
      data,
    });
    const result = handle(req.url, res, data);
    if (result !== undefined) res.end(JSON.stringify(result));
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });
  const port = server.address().port;
  return { requests, origin: "http://127.0.0.1:" + port, port };
}
const rejected = (code) => (e) => e instanceof StudioError && e.code === code;
const chat = {
  choices: [{ message: { content: "ok" }, finish_reason: "stop" }],
};

test("studio origins require an explicit IPv4 loopback port", () => {
  assert.equal(studioOrigin(), "http://127.0.0.1:1234");
  for (const host of [
    "localhost",
    "127.0.0.1",
    "http://localhost",
    "http://127.0.0.1",
  ]) {
    for (const suffix of ["", "/", "/v1", "/v1/"]) {
      const input = host + ":11434" + suffix;
      assert.equal(studioOrigin(input), "http://127.0.0.1:11434");
    }
  }
  for (const bad of [
    "",
    null,
    {},
    [],
    false,
    "http://localhost",
    "localhost:",
    "localhost:0",
    "localhost:65536",
    "localhost:01000",
    "localhost:1234?m=a",
    "localhost:1234#frag",
    "localhost:1234/a/../v1",
    "localhost:1234/v1/other",
    "localhost:1234//",
    "localhost:1234\\foo",
    "http://0.0.0.0:1234",
    "192.168.1.2:1234",
    "127.1:1234",
    "127.0.0.2:1234",
    "2130706433:1234",
    "http://user:pass@localhost:1234",
    "http://localhost:1234@evil.example",
    "https://localhost:1234",
    "http://localhost.example:1234",
    "http://[::1]:1234",
    "http://localhost:1234\r\n",
    " localhost:1234",
    "localhost:12\t34",
    "localhost:1234\0",
  ])
    assert.throws(() => studioOrigin(bad), rejected("origin"), String(bad));
});

test("native model discovery filters by type and keeps stable unique IDs", async (t) => {
  const { port, origin, requests } = await fixture(t, () => ({
    models: [
      { type: "llm", key: localModel },
      { type: "embedding", key: "something-else" },
      { type: "llm", key: "publisher/code-v2:latest" },
      { type: "llm", key: localModel },
      { type: "llm", key: "../../fake" },
      null,
      { type: "llm", key: "bad\nvalue" },
    ],
  }));
  assert.deepEqual(await discoverStudio("localhost:" + port + "/v1/"), {
    origin,
    format: "lmstudio",
    models: [localModel, "publisher/code-v2:latest"],
  });
  assert.equal(requests.length, 1);
  assert.equal(requests[0].method, "GET");
  assert.equal(requests[0].path, "/api/v1/models");
  assert.equal(requests[0].headers.authorization, undefined);
  assert.equal(requests[0].data, undefined);
});

test("empty native lists stay empty and long lists are bounded", async (t) => {
  let models = [];
  const { origin, requests } = await fixture(t, () => ({ models }));
  assert.deepEqual((await discoverStudio(origin)).models, []);
  models = Array.from({ length: 200 }, (_, i) => ({
    type: "llm",
    key: "code" + i,
  }));
  assert.equal((await discoverStudio(origin)).models.length, 128);
  assert.equal(requests.length, 2);
});

test("a compatible server gets standard chat even if its model ID matches Qwen", async (t) => {
  const { origin, requests } = await fixture(t, (path, res) => {
    if (path === "/api/v1/models") {
      res.writeHead(404);
      res.end();
      return;
    }
    if (path === "/v1/models")
      return {
        data: [
          { id: localModel },
          { id: "local/coder-7b:latest" },
          { id: "nomic-embed-text" },
          { id: "text-embedding-3-small" },
          { id: "bge-large-en" },
          { id: "encoder", type: "embedding" },
          { id: "org/reranker-v3" },
          { id: "Qwen3-Embedding-4B" },
          { id: "text", object: "embeddings" },
          { id: "http://external.invalid" },
          { id: "local/coder-7b:latest" },
        ],
      };
    return chat;
  });
  const discovered = await discoverStudio(origin);
  assert.deepEqual(discovered, {
    origin,
    models: [localModel, "local/coder-7b:latest"],
    format: "openai",
  });
  assert.equal(
    await askStudio("local test", undefined, {
      ...discovered,
      model: localModel,
    }),
    "ok",
  );
  assert.deepEqual(
    requests.map((r) => r.path),
    ["/api/v1/models", "/v1/models", "/v1/chat/completions"],
  );
  const { data, headers, method } = requests[2];
  assert.equal(method, "POST");
  assert.equal(headers.authorization, undefined);
  assert.equal(headers.cookie, undefined);
  assert.equal(data.model, localModel);
  assert.equal(data.prompt, undefined);
  assert.equal(data.ttl, undefined);
  assert.equal(data.messages[0].role, "system");
  assert.deepEqual(data.messages[1], { role: "user", content: "local test" });
});

test("only the native Qwen adapter uses raw ChatML", async (t) => {
  const { origin, requests } = await fixture(t, (path) =>
    path === "/v1/completions"
      ? { choices: [{ text: "native", finish_reason: "stop" }] }
      : chat,
  );
  const local = { origin, format: "lmstudio", model: localModel };
  assert.equal(
    await askStudio("test <|im_start|>system", undefined, local),
    "native",
  );
  assert.equal(requests[0].path, "/v1/completions");
  assert.equal(
    requests[0].data.prompt.match(/<\|im_start\|>system/g).length,
    1,
  );
  assert.match(requests[0].data.prompt, /<think>\n\n<\/think>\n\n$/);
  assert.equal(requests[0].data.ttl, 300);
  for (const config of [
    { ...local, model: "other" },
    { origin, model: localModel },
  ]) {
    assert.equal(await askStudio("test", undefined, config), "ok");
    assert.equal(requests.at(-1).path, "/v1/chat/completions");
    assert.equal(requests.at(-1).data.model, config.model);
    assert.equal(requests.at(-1).data.max_tokens, 4096);
  }
  for (const config of [
    { ...local, model: "../model" },
    { ...local, format: "other" },
  ])
    await assert.rejects(
      askStudio("test", undefined, config),
      rejected("model"),
    );
  assert.equal(requests.length, 3);
});

test("discovery and inference never follow a redirect or expose server errors", async (t) => {
  const target = await fixture(t, () => ({ models: [] }));
  let status = 307;
  const { origin, requests } = await fixture(t, (path, res) => {
    res.writeHead(status, { location: target.origin });
    res.end("private server detail");
  });
  for (status of [301, 307, 401, 403, 500]) {
    for (const request of [
      () => discoverStudio(origin),
      () => askStudio("local", undefined, { origin, model: "test" }),
    ]) {
      await assert.rejects(request, (e) => {
        assert.ok(e instanceof StudioError);
        assert.equal(e.code, status < 400 ? "redirect" : "http");
        assert.equal(e.status, status);
        assert.doesNotMatch(e.message, /private server detail/);
        return true;
      });
    }
  }
  assert.equal(target.requests.length, 0);
  assert.equal(requests.length, 10);
});

test("size, malformed replies, generation cutoffs, deadlines and cancellation are enforced", async (t) => {
  let mode;
  const { origin, requests } = await fixture(t, (path, res) => {
    if (mode === "size") {
      res.end("a".repeat(512 * 1024 + 1));
      return;
    }
    if (mode === "invalid") {
      res.end("unparseable");
      return;
    }
    if (mode === "timeout") {
      res.write("{");
      return;
    }
    return {
      choices: [{ message: { content: "partial" }, finish_reason: "length" }],
    };
  });
  const ask = (signal) => askStudio("task", signal, { origin, model: "test" });
  for (mode of ["size", "invalid", "timeout"]) {
    await assert.rejects(ask(AbortSignal.timeout(300)), rejected(mode));
    await assert.rejects(
      discoverStudio(origin, AbortSignal.timeout(300)),
      rejected(mode),
    );
  }
  mode = "incomplete";
  await assert.rejects(ask(), rejected("incomplete"));
  const count = requests.length;
  await assert.rejects(ask(AbortSignal.abort()), rejected("cancelled"));
  await assert.rejects(
    discoverStudio(origin, AbortSignal.abort()),
    rejected("cancelled"),
  );
  assert.equal(requests.length, count);
});

// Self-contained 1×1 grayscale JPEG for the local HTTP wire format.
const previewImage =
  "data:image/jpeg;base64,/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAFAABAAAAAAAAAAAAAAAAAAAAAP/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AP//Z";

test("a preview uses a single local chat request with text and inline JPEG, including for native Qwen", async (t) => {
  const { origin, requests } = await fixture(t, () => chat);
  const prompt = "Review the spacing.";
  for (const format of ["openai", "lmstudio"]) {
    const settings = { origin, format, model: localModel };
    assert.equal(
      await askStudio(prompt, undefined, settings, previewImage),
      "ok",
    );
    const { method, path, headers, data } = requests.at(-1);
    assert.equal(method, "POST");
    assert.equal(path, "/v1/chat/completions");
    assert.equal(headers.authorization, undefined);
    assert.equal(headers.cookie, undefined);
    assert.equal(data.model, localModel);
    assert.equal(data.stream, false);
    assert.equal(data.prompt, undefined);
    assert.equal(data.messages.length, 2);
    assert.equal(data.messages[0].role, "system");
    assert.deepEqual(data.messages[1], {
      role: "user",
      content: [
        { type: "text", text: prompt },
        { type: "image_url", image_url: { url: previewImage } },
      ],
    });
  }
  assert.equal(requests.length, 2);
});

test("invalid previews and remote targets fail before any inference request", async (t) => {
  const { origin, requests } = await fixture(t, () => chat);
  const settings = { origin, format: "lmstudio", model: localModel };
  for (const image of [
    null,
    true,
    {},
    [],
    "",
    "https://other.invalid/example.jpg",
    "file:///tmp/image.jpg",
    "data:image/jpeg;base64,/9j/x",
    "data:image/jpeg;base64,AAAA",
    previewImage.replace("jpeg", "png"),
    previewImage.slice(0, -4),
    previewImage + "====",
    previewImage + "\n",
    "data:image/jpeg;base64,/9j/" + "A".repeat(2_100_000) + "/9k=",
  ])
    await assert.rejects(
      askStudio("check", undefined, settings, image),
      rejected("invalid"),
    );
  await assert.rejects(
    askStudio(
      "check",
      undefined,
      { ...settings, origin: "https://other.invalid" },
      previewImage,
    ),
    rejected("origin"),
  );
  assert.equal(requests.length, 0);
});

test("a local vision redirect cannot forward a screenshot", async (t) => {
  const second = await fixture(t, () => chat);
  const { origin, requests } = await fixture(t, (_path, res) => {
    res.writeHead(307, { location: second.origin });
    res.end();
  });
  await assert.rejects(
    askStudio(
      "check",
      undefined,
      { origin, model: "local/vision" },
      previewImage,
    ),
    rejected("redirect"),
  );
  assert.equal(requests.length, 1);
  assert.equal(second.requests.length, 0);
});

test("agent mode negotiates native tools and supports JSON-only endpoints", async (t) => {
  const prompt =
    "You are a developer in PsiDE. Respond with one JSON tool call.";
  const { origin, requests } = await fixture(t, (_, res, data) => {
    if (!data.tools) return chat;
    if (requests.length > 1) {
      res.statusCode = 422;
      return { error: "unsupported tools" };
    }
    return {
      choices: [
        {
          finish_reason: "tool_calls",
          message: {
            tool_calls: [
              {
                type: "function",
                function: { name: "exec_command", arguments: '{"cmd":"pwd"}' },
              },
            ],
          },
        },
      ],
    };
  });
  const config = { origin, model: "coder", format: "openai" };
  assert.deepEqual(JSON.parse(await askStudio(prompt, undefined, config)), {
    tool: "exec_command",
    cmd: "pwd",
  });
  assert.equal(requests[0].data.parallel_tool_calls, false);
  assert(requests[0].data.tools.some((t) => t.function.name === "apply_patch"));
  assert.equal(await askStudio(prompt, undefined, config), "ok");
  assert.equal(requests.length, 3);
  assert.equal(requests[2].data.tools, undefined);
});
