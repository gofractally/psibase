// The API key is closed over here, inside the loopback companion. No method
// accepts an endpoint, HTTP header or credential from a calling application.
import { studioOrigin } from "./ai-local.mjs";
const max = 1024 * 1024;
const bad = () => {
  throw Error("Invalid model request.");
};
export async function readInference(req) {
  const size = Number(req.headers["content-length"]);
  if (!Number.isSafeInteger(size) || size <= 0 || size > max) bad();
  let n = 0;
  const parts = [];
  for await (const chunk of req) {
    if ((n += chunk.length) > size) bad();
    parts.push(chunk);
  }
  return JSON.parse(Buffer.concat(parts).toString("utf8"));
}
const keys = {
  responses:
    "instructions input tools tool_choice parallel_tool_calls text reasoning max_output_tokens max_tool_calls temperature top_p truncation",
  chat: "messages tools tool_choice parallel_tool_calls response_format reasoning_effort max_tokens max_completion_tokens temperature top_p stop seed logit_bias logprobs top_logprobs frequency_penalty presence_penalty",
};
// Only self-contained messages and function schemas. The model may REQUEST
// a function. Only the originating application can execute one. No hosted
// file stores, remote tool servers, linked conversations or background jobs.
function payload(request, model, local) {
  const { input, format } = request;
  if (
    !input ||
    typeof input !== "object" ||
    Array.isArray(input) ||
    typeof format !== "string" ||
    !Object.hasOwn(keys, format)
  )
    bad();
  if (
    [request.model, input.model].some(
      (m) => m != null && m !== "default" && m !== model,
    )
  )
    bad();
  if (
    input.stream ||
    input.store ||
    (input.tools &&
      (!Array.isArray(input.tools) ||
        input.tools.some((t) => t?.type !== "function")))
  )
    bad();
  const out = { model };
  const allowed = new Set(keys[format].split(" "));
  for (const [k, v] of Object.entries(input)) {
    if (["model", "stream", "store"].includes(k)) continue;
    if (!allowed.has(k)) bad();
    out[k] = v;
  }
  if (format === "responses") {
    if (typeof input.input !== "string" && !Array.isArray(input.input)) bad();
    out.store = false;
  } else if (!Array.isArray(input.messages)) bad();
  const check = (v, depth = 0) => {
    if (!v || typeof v !== "object") return;
    if (
      depth > 60 ||
      Object.hasOwn(v, "file_id") ||
      Object.hasOwn(v, "file_url") ||
      [
        "item_reference",
        "input_file",
        "file",
        "computer_call",
        "mcp_call",
        "web_search_call",
      ].includes(v.type)
    )
      bad();
    if (
      v.image_url &&
      !/^data:image\/(png|jpeg|webp);base64,[a-zA-Z0-9+/]+=*$/.test(
        v.image_url.url ?? v.image_url,
      )
    )
      bad();
    for (const field of Object.values(v)) check(field, depth + 1);
  };
  check(input.input ?? input.messages);
  const limit =
    format === "responses"
      ? "max_output_tokens"
      : Object.hasOwn(out, "max_completion_tokens") ||
          (!local && !Object.hasOwn(out, "max_tokens"))
        ? "max_completion_tokens"
        : "max_tokens";
  if (out.max_completion_tokens != null && out.max_tokens != null) bad();
  out[limit] ??= 4096;
  if (!Number.isSafeInteger(out[limit]) || out[limit] < 1 || out[limit] > 16384)
    bad();
  return out;
}
export function inferenceProvider({ origin, model, key, calls = 72 }) {
  if (!model || ![12, 72].includes(calls) || !!origin === !!key) bad();
  const local = !!origin;
  const base = local ? studioOrigin(origin) : "https://api.openai.com";
  let remaining = calls,
    busy = false;
  return {
    session: () => ({ remaining }),
    async run(request, signal) {
      if (
        busy ||
        !remaining ||
        request.provider !== (local ? "local" : "openai") ||
        (local && request.format !== "chat")
      )
        bad();
      const body = payload(request, model, local);
      if (!local) body.store = false;
      const path =
        request.format === "responses"
          ? "/v1/responses"
          : "/v1/chat/completions";
      busy = true;
      try {
        remaining--;
        const response = await fetch(base + path, {
          method: "POST",
          redirect: "error",
          credentials: "omit",
          signal,
          headers: {
            "Content-Type": "application/json",
            ...(!local && { Authorization: "Bearer " + key }),
          },
          body: JSON.stringify(body),
        });
        if (!response.ok) {
          await response.body?.cancel();
          throw Error("Request failed.");
        }
        const parts = [];
        let total = 0;
        for await (const chunk of response.body) {
          if ((total += chunk.length) > max) bad();
          parts.push(chunk);
        }
        const result = JSON.parse(Buffer.concat(parts).toString("utf8"));
        if (!result || typeof result !== "object" || result.error) bad();
        const reply = JSON.stringify(result);
        if (key && reply.includes(key)) bad();
        return reply;
      } finally {
        busy = false;
      }
    },
  };
}
