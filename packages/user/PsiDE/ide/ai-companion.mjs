// Host the model API on loopback. No project storage, tool calls or signing.
import { randomBytes, randomInt } from "node:crypto";
import { createServer } from "node:https";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { readFileSync, writeFileSync, renameSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { inferenceProvider, readInference } from "./ai-provider.mjs";
import { createAiRelay, readPrompt } from "./ai-relay.mjs";
import {
  appleRunner,
  askForKey,
  askStudio,
  isPreviewJpeg,
  studioOrigin,
  discoverStudio,
  localModel,
} from "./ai-local.mjs";
import { practiceReply } from "./ai-practice.mjs";

const sessionMs = 30 * 60 * 1000;
const routes = [
  "/ai/session",
  "/ai/refresh",
  "/ai/discover",
  "/ai/select",
  "/ai/connect",
  "/ai/disconnect",
  "/ai/openai",
  "/ai/studio",
  "/ai/vision",
  "/ai/apple",
  "/ai/practice",
];
const cloudModel = "gpt-5.4-mini";

async function approveServer(address, signal) {
  // Never interpolate text from the app into AppleScript.
  if (process.platform !== "darwin") return false;
  const script = [
    "on run argv",
    "set address to item 1 of argv",
    'set msg to "Let the development companion check " & address & " for local models? Only allow the address shown by your own model server. Connected apps may send approved requests to this model."',
    'set answer to display dialog msg with title "PsiDE · Local models" buttons {"Cancel","Allow"} default button "Cancel" cancel button "Cancel" giving up after 90',
    'if gave up of answer then return "cancelled"',
    "return button returned of answer",
    "end run",
  ];
  try {
    const result = await promisify(execFile)(
      "/usr/bin/osascript",
      [...script.flatMap((line) => ["-e", line]), address],
      { signal, timeout: 96000 },
    );
    return result.stdout.trim() === "Allow";
  } catch {
    return false;
  }
}

async function readVision(req) {
  const bytes = Number(req.headers["content-length"]);
  if (!Number.isSafeInteger(bytes) || bytes < 12 || bytes > 2400000)
    return null;
  const parts = [];
  let n = 0;
  for await (const part of req) {
    if ((n += part.length) > bytes) return null;
    parts.push(part);
  }
  const obj = JSON.parse(Buffer.concat(parts).toString("utf8"));
  if (
    !obj ||
    Object.keys(obj).length !== 2 ||
    typeof obj.prompt !== "string" ||
    !obj.prompt.trim() ||
    obj.prompt.length > 48000 ||
    !isPreviewJpeg(obj.image)
  )
    return null;
  return obj;
}

async function settingsBody(req, select) {
  const limit = Number(req.headers["content-length"]);
  if (!Number.isSafeInteger(limit) || limit < 2 || limit > 1600) throw Error();
  const data = [];
  let n = 0;
  for await (const chunk of req) {
    n += chunk.length;
    if (n > limit) throw Error();
    data.push(chunk);
  }
  const obj = JSON.parse(Buffer.concat(data).toString("utf8"));
  if (
    !obj ||
    typeof obj.origin !== "string" ||
    Object.keys(obj).length !== (select ? 2 : 1) ||
    (select && typeof obj.model !== "string")
  )
    throw Error();
  return { origin: studioOrigin(obj.origin), model: obj.model };
}

export function createCompanion({
  origin,
  host,
  studio,
  scanStudio,
  local,
  apple,
  keyPrompt,
  shared = false,
}) {
  const sessions = new Map();
  let selected = local?.settings || null,
    ready = !!local?.ready;
  const models = (s) => [
    ...((local ? s.ready : studio) ? ["studio"] : []),
    ...(apple ? ["apple"] : []),
    "practice",
  ];
  const info = (s) => ({
    models: models(s),
    ...(local
      ? {
          studioOrigin: s.selection?.origin || "",
          studioModel: s.selection?.model || "",
        }
      : {}),
  });
  let scanning;
  let localBusy = false,
    prompting = false,
    nextPrompt = 0;
  const expire = () => {
    for (const [id, s] of sessions) {
      if (s.deadline <= Date.now()) {
        s.cloud = null;
        s.controller.abort();
        sessions.delete(id);
      }
    }
  };
  const check = setInterval(expire, 30000);
  check.unref();
  return async (req, res) => {
    const send = (code, value) => {
      if (res.destroyed || res.writableEnded) return;
      res.writeHead(code, {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "no-store",
        "X-Content-Type-Options": "nosniff",
        "Content-Security-Policy": "default-src 'none'; frame-ancestors 'none'",
        Vary: "Origin",
      });
      res.end(value ? JSON.stringify(value) : undefined);
    };
    const fail = (status, error) => send(status, { error });
    if (
      req.headers.host !== host ||
      req.headers.origin !== origin ||
      (shared
        ? ![
            "/ai/session",
            "/ai/discover",
            "/ai/select",
            "/ai/connect",
            "/ai/disconnect",
            "/ai/refresh",
            "/ai/infer",
          ].includes(req.url)
        : !routes.includes(req.url))
    )
      return fail(403, "Access denied.");
    res.setHeader("Access-Control-Allow-Origin", origin);
    const session = req.url === "/ai/session";
    const method = session ? "GET" : "POST";
    if (req.method === "OPTIONS") {
      if (req.headers["access-control-request-method"] !== method)
        return fail(403, "Unsupported method.");
      res.setHeader("Access-Control-Allow-Methods", method);
      res.setHeader("Access-Control-Allow-Headers", "Content-Type, X-PsiDE-AI");
      res.setHeader("Access-Control-Max-Age", "120");
      return send(204);
    }
    if (req.method !== method) return fail(405, "Unsupported method.");
    expire();
    try {
      if (session) {
        if (sessions.size >= 80)
          return fail(429, "Too many active sessions. Restart the companion.");
        const token = randomBytes(32).toString("hex");
        const cloud = null;
        const deadline = Date.now() + sessionMs;
        const pairCode = String(randomInt(100000, 1000000));
        const s = {
          cloud,
          selection: selected,
          ready,
          deadline,
          pairCode,
          controller: new AbortController(),
        };
        sessions.set(token, s);
        return send(200, {
          token,
          pairCode,
          studioModel: localModel,
          ...info(s),
          cloudModel,
          deadline,
          canConnect: !!keyPrompt,
        });
      }
      const s = sessions.get(req.headers["x-pside-ai"]);
      if (!s) return fail(403, "Local session expired. Reopen the AI panel.");
      if (req.headers["content-type"] !== "application/json")
        return fail(415, "Expected JSON.");
      if (req.url === "/ai/openai") {
        if (!s.cloud) return fail(403, "Connect OpenAI on this Mac first.");
        const grant = s.cloud;
        return await grant.propose(
          req,
          res,
          (code, value) =>
            send(code, { ...value, remaining: grant.session().remaining }),
          s.controller.signal,
        );
      }
      const peer = new AbortController();
      res.once("close", () => peer.abort());
      const signal = AbortSignal.any([
        s.controller.signal,
        peer.signal,
        AbortSignal.timeout(
          ["/ai/studio", "/ai/vision", "/ai/infer"].includes(req.url)
            ? 600000
            : 180000,
        ),
      ]);
      if (shared && req.url === "/ai/infer") {
        const input = await readInference(req).catch(() => null);
        if (!input) return fail(400, "Invalid model request.");
        let connector = s.cloud;
        if (input.provider === "local") {
          if (!s.ready || !s.selection)
            return fail(403, "Connect a local model in AI.");
          s.inference ??= inferenceProvider(s.selection);
          connector = s.inference;
        }
        if (!connector) return fail(403, "Connect the provider in AI.");
        try {
          const reply = await connector.run(input, signal);
          if (s.deadline <= Date.now() || signal.aborted)
            return fail(403, "AI connection ended.");
          return send(200, { reply, remaining: connector.session().remaining });
        } catch {
          return fail(
            502,
            "AI request failed. Check the provider, request settings and session budget.",
          );
        }
      }
      if (req.url === "/ai/discover" || req.url === "/ai/select") {
        if (!local) return fail(403, "Local model setup is unavailable here.");
        const select = req.url === "/ai/select";
        const input = await settingsBody(req, select).catch(() => null);
        if (!input)
          return fail(
            400,
            "Enter the local server address shown on this Mac, including its port. Use localhost or 127.0.0.1 over HTTP.",
          );
        const { origin: address, model } = input;
        if (localBusy || s.configuring || prompting)
          return fail(409, "Finish the current request first.");
        if (select) {
          const list = s.pendingModels;
          if (
            !list ||
            list.origin !== address ||
            !list.models.includes(model) ||
            list.until < Date.now()
          )
            return fail(400, "Find models again and choose one from the list.");
          const target = { origin: address, model, format: list.format };
          local.save(target);
          s.inference = null;
          s.selection = selected = target;
          s.ready = ready = true;
          s.pendingModels = null;
          return send(200, info(s));
        }
        s.configuring = true;
        s.pendingModels = null;
        try {
          if (address !== s.selection?.origin && address !== selected?.origin) {
            if (Date.now() < nextPrompt)
              return fail(
                429,
                "Please wait before checking a different server.",
              );
            nextPrompt = Date.now() + 5000;
            prompting = true;
            let approved;
            try {
              approved = await local.confirm(address, signal);
            } finally {
              prompting = false;
            }
            if (!approved || signal.aborted)
              return fail(
                403,
                "Connection cancelled. No server change was saved.",
              );
          }
          const list = await local.discover(address, signal);
          if (signal.aborted || s.deadline <= Date.now())
            return fail(403, "Local session expired. Reopen the AI panel.");
          s.pendingModels = {
            ...list,
            origin: address,
            until: Date.now() + 300000,
          };
          return send(200, { origin: address, models: list.models });
        } catch (e) {
          const hint =
            e?.status === 401 || e?.status === 403
              ? "That server requires authorization. This companion supports local servers without an API key."
              : "Could not read the model list. Check that the server is running and its local URL matches.";
          return fail(400, hint);
        } finally {
          s.configuring = false;
        }
      }
      if (["/ai/connect", "/ai/disconnect", "/ai/refresh"].includes(req.url)) {
        if (req.headers["content-length"] !== "2")
          return fail(400, "No request data expected.");
        let data = "";
        for await (const c of req) data += c;
        if (data !== "{}") return fail(400, "No request data expected.");
        if (req.url === "/ai/refresh") {
          // Only recheck the configured loopback provider. The page cannot
          // select a host, provide a prompt or renew its session here.
          if (local) {
            if (!s.selection) return send(200, info(s));
            if (s.configuring)
              return fail(409, "Finish local model setup first.");
            const target = s.selection;
            const list = await local
              .discover(target.origin, signal)
              .catch(() => null);
            if (signal.aborted || s.deadline <= Date.now())
              return fail(403, "Local session expired. Reopen the AI panel.");
            if (s.selection === target) {
              s.ready = !!(
                list &&
                list.format === target.format &&
                list.models.includes(target.model)
              );
              if (selected === target) ready = s.ready;
            }
            return send(200, info(s));
          }
          if (scanStudio) {
            scanning ??= scanStudio().finally(() => {
              scanning = null;
            });
            const found = await scanning;
            if (signal.aborted || s.deadline <= Date.now())
              return fail(403, "Local session expired. Reopen the AI panel.");
            studio = found;
          }
          return send(200, info(s));
        }
        if (req.url === "/ai/disconnect") {
          s.cloud = null;
          s.controller.abort();
          sessions.delete(req.headers["x-pside-ai"]);
          return send(200, { disconnected: true });
        }
        if (!keyPrompt)
          return fail(403, "The native key prompt is unavailable.");
        if (s.cloud) return fail(409, "Already connected.");
        if (prompting || Date.now() < nextPrompt)
          return fail(
            429,
            "Wait a few seconds before opening another key prompt.",
          );
        prompting = true;
        nextPrompt = Date.now() + 10000;
        try {
          const grant = await keyPrompt(signal, s.pairCode);
          const key = typeof grant === "string" ? grant : grant?.key;
          if (signal.aborted || !key) throw Error();
          s.cloud = shared
            ? inferenceProvider({ model: cloudModel, key, calls: grant.calls })
            : createAiRelay(cloudModel, key, grant.calls);
          s.deadline = Date.now() + sessionMs;
          return send(200, {
            model: cloudModel,
            remaining: s.cloud.session().remaining,
            deadline: s.deadline,
          });
        } catch {
          return fail(
            400,
            "Connection cancelled or invalid key. No key saved.",
          );
        } finally {
          prompting = false;
        }
      }
      const route = req.url.slice(4);
      const target = s.selection;
      const visual = route === "vision";
      const localModelForTab = local
        ? target && s.ready
          ? (prompt, signal, image) => local.ask(prompt, signal, target, image)
          : null
        : studio;
      const model = visual
        ? local
          ? localModelForTab
          : null
        : route === "studio"
          ? localModelForTab
          : route === "apple"
            ? apple
            : practiceReply;
      if (!model) return fail(400, "This local model is unavailable.");
      if (localBusy)
        return fail(
          409,
          "A local model is already working. Try again shortly.",
        );
      if (Number(req.headers["content-length"]) > (visual ? 2400000 : 300000))
        return fail(413, "Prompt too large.");
      const payload = visual ? await readVision(req).catch(() => null) : null;
      const prompt = visual
        ? payload?.prompt
        : await readPrompt(req).catch(() => null);
      if (!prompt)
        return fail(
          400,
          visual
            ? "Expected a prompt and one inline JPEG preview."
            : "Expected a single prompt up to 48,000 characters.",
        );
      if (localBusy) return fail(409, "A local model is busy.");
      localBusy = true;
      try {
        if (route === "apple" && prompt.length > 11200)
          return fail(
            400,
            "This file exceeds the Apple Intelligence limit. Try LM Studio.",
          );
        const reply = visual
          ? await model(prompt, signal, payload.image)
          : await model(prompt, signal);
        if (typeof reply !== "string" || reply.length > 120000) throw Error();
        return send(200, { reply });
      } catch {
        return fail(
          502,
          signal.aborted
            ? "Local request timed out."
            : visual
              ? "This local model could not read the image. Check vision support or try a text request."
              : route === "studio"
                ? "The local server could not finish the request. Check the model, output length and context limit."
                : route === "apple"
                  ? "The Mac model could not answer. Try a shorter request."
                  : "Practice needs a valid PsiDE project request.",
        );
      } finally {
        localBusy = false;
      }
    } catch {
      return fail(500, "The local companion could not complete that request.");
    }
  };
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  const [dir, helper] = process.argv.slice(2);
  if (!dir) throw Error("Pass the private local site's certificate directory.");
  const read = (name) => readFileSync(resolve(dir, "tix31.localhost." + name));
  const config = resolve(dir, "pside-model.json");
  let settings = null,
    ready = false;
  try {
    const stored = JSON.parse(readFileSync(config, "utf8"));
    if (
      typeof stored.origin === "string" &&
      typeof stored.model === "string" &&
      ["lmstudio", "openai"].includes(stored.format)
    ) {
      settings = {
        origin: studioOrigin(stored.origin),
        model: stored.model,
        format: stored.format,
      };
      const result = await discoverStudio(
        settings.origin,
        AbortSignal.timeout(3500),
      );
      ready =
        result.format === settings.format &&
        result.models.includes(settings.model);
    }
  } catch {}
  const local = {
    settings,
    ready,
    ask: askStudio,
    confirm: approveServer,
    discover: discoverStudio,
    save(target) {
      const tmp = config + "." + randomBytes(12).toString("hex");
      writeFileSync(tmp, JSON.stringify(target) + "\n", {
        mode: 0o600,
        flag: "wx",
      });
      renameSync(tmp, config);
    },
  };
  const runApple = helper && appleRunner(resolve(helper));
  const apple =
    runApple &&
    (await runApple("", AbortSignal.timeout(4500)).catch(() => "")) === "yes"
      ? runApple
      : null;
  const listen = createCompanion({
    origin: "https://pside.tix31.localhost:9657",
    host: "bridge.tix31.localhost:9667",
    local,
    apple,
    keyPrompt: null,
  });
  const aiOrigin = "https://ai.tix31.localhost:9657";
  const ai = createCompanion({
    origin: aiOrigin,
    host: "bridge.tix31.localhost:9667",
    shared: true,
    local,
    keyPrompt: process.platform === "darwin" ? askForKey : null,
  });
  const server = createServer(
    {
      cert: read("pem"),
      key: read("key"),
      requestTimeout: 20000,
      headersTimeout: 12000,
    },
    (req, res) => (req.headers.origin === aiOrigin ? ai : listen)(req, res),
  );
  server.listen(9667, "127.0.0.1", () =>
    console.log(
      "PsiDE companion online. Local models:",
      ready ? settings.model : "",
      apple ? "Apple Intelligence" : "",
    ),
  );
}
