// Runs inside a dedicated build worker. No release, App Store upload or real
// Home channel ever receives an instrumented module or any of its state.
import { compileDebug, debugTargets } from "./debug-compile.mjs";
import { instrument, observe } from "./debug-probes.mjs";
import { checkPinned, toolchain } from "./pinned.mjs";

const limit = 12000;
const asText = (value) =>
  JSON.stringify(value, (_, v) => (typeof v === "bigint" ? v.toString() : v));
const replayStop = Symbol("replay-stop");

function resolveBreakpoints(index, points) {
  if (!Array.isArray(points) || points.length > 256)
    throw Error("Supply at most 256 source breakpoints.");
  return points.map(({ path, line }) => {
    if (typeof path !== "string" || !Number.isSafeInteger(line) || line < 1)
      throw Error("A breakpoint needs a file and 1-based line.");
    let next = Infinity;
    for (const site of index.sites)
      if (site.path === path && site.line >= line)
        next = Math.min(next, site.line);
    return { path, line, resolvedLine: next === Infinity ? null : next };
  });
}
function pauseAt(points, action, from, event) {
  if (from && event.count <= from.count) return;
  const { path, line } = event.point;
  if (
    event.entersLine &&
    points.some((p) => p.path === path && p.resolvedLine === line)
  )
    return "breakpoint";
  if (action === "launch") return points.length ? undefined : "entry";
  if (
    action === "stepInto" ||
    (action === "stepOver" && event.depth <= from.depth) ||
    (action === "stepOut" && event.depth < from.depth)
  )
    return "step";
}

// Keep the worker protocol identical to an interactive sandbox run. This adapter
// owns its lab, has no iframe and cannot select a production endpoint.
async function scenario(tree, request, built, observer, log) {
  const { createAgentChain } = await import("./ai-chain.mjs");
  const { createLab } = await import("./live.mjs");
  // Keep the usual balances, sample event and Home login. Ignore their
  // execution so an event breakpoint stops on the developer's own call.
  let active,
    tracing = false;
  const hooks = Object.fromEntries(
    Object.entries(observer).map(([key, hook]) => [
      key,
      (...args) => {
        if (tracing) return hook(...args);
      },
    ]),
  );
  const port = {
    terminate() {
      active?.close();
    },
    async postMessage({ lab: m }) {
      const send = (msg) => port.onmessage({ data: { lab: msg } });
      if (!m) {
        port.onmessage({ data: { result: built } });
        return;
      }
      try {
        if (m.type === "boot") {
          active = await createLab(
            send,
            m.plugin,
            m.seed,
            m.services,
            m.account,
            hooks,
          );
        } else {
          let ok = true;
          if (m.type === "start") active.start(m.user, m.session);
          else if (m.type !== "snapshot") ok = await active.handle(m);
          if (m.seq)
            send({ type: "ack", seq: m.seq, ok, ...active.snapshot() });
        }
      } catch (e) {
        send({ type: "fault", message: e.message });
      }
    },
  };
  const lab = createAgentChain(log, () => port);
  let snapshot;
  const steps = request.steps ?? [
    { action: "call", method: request.method, args: request.args },
  ];
  if (!Array.isArray(steps) || steps.length < 1 || steps.length > 128)
    throw Error("Use 1–128 test chain steps.");
  try {
    snapshot = await lab.run(tree, {
      action: "start",
      user: request.user ?? "alice",
    });
    tracing = true;
    for (const input of steps) {
      const step = { ...input };
      if (step.id === "$pending") {
        const { app, row, id } = snapshot.pending ?? {};
        const matches = (val, expected) =>
          val === expected ||
          !!(
            val &&
            expected &&
            typeof val === "object" &&
            typeof expected === "object" &&
            Object.entries(expected).every(
              ([k, v]) => Object.hasOwn(val, k) && matches(val[k], v),
            )
          );
        if (
          !app ||
          !["approve", "decline"].includes(step.action) ||
          step.app !== app ||
          !(app === "nft"
            ? step.expect?.operation && step.expect?.account
            : step.expect?.what && step.expect?.user) ||
          !matches(row, step.expect)
        )
          throw Error("The test permission differs from the expected request.");
        step.id = id;
      }
      snapshot = await lab.run(tree, step);
    }
    const { block, user, balances, reply, receipt, pending, data } = snapshot;
    return { block, user, balances, reply, receipt, pending, data };
  } finally {
    lab.dispose();
  }
}
export async function debugSession(tree, request, log) {
  const targets = debugTargets(tree);
  const target =
    targets.find((x) => [x.target, x.role, x.source].includes(request.path)) ??
    (request.path?.startsWith("shared/")
      ? targets.find((x) => x.role === "service")
      : !request.path
        ? targets[0]
        : undefined);
  if (!target)
    throw Error(
      "Select the active Rust or C++ module, service, query or plugin source first.",
    );
  const native = target.role !== "module";
  const sdk = tree.has("pside.lock") ? await checkPinned(tree) : undefined;
  const built = native
    ? await (
        await toolchain(tree)
      ).buildWithArtifacts(tree, log, undefined, { sdk })
    : null;
  const { wasm } = await compileDebug(tree, {
    target: target.target,
    files: built?.files,
    log,
  });
  log("Reading DWARF · " + target.source);
  const paths = [...tree.keys()].filter(
    (p) => /\.(?:rs|cpp|cc|cxx|hpp|h)$/.test(p) && !p.startsWith("deps/"),
  );
  const { code, index } = await instrument(wasm, paths);
  const live = !native && !!WebAssembly.Suspending && !!WebAssembly.promising;
  const mode = native
    ? "Test chain · execution trace"
    : live
      ? "Wasm · live debugging"
      : "Wasm · deterministic replay";
  const trace = [];
  let note = native
    ? "Isolated run recorded. Each stop shows state before that source line."
    : live
      ? "Paused in the debug worker."
      : "This browser replays the standalone function to each source stop.";
  let result,
    previous,
    values = [],
    points = [],
    cursor = -1,
    reason,
    complete = false,
    action,
    resume,
    answer;
  let startup = true;
  const state = () => ({
    state: complete ? "finished" : "paused",
    mode,
    reason,
    frames: complete ? [] : values,
    breakpoints: points,
    note: complete && !native ? "Debug run complete." : note,
    ...(complete ? { result } : {}),
    position: previous?.count,
    total: native ? trace.length : undefined,
  });
  function record(event) {
    if (trace.length >= limit)
      throw Error(
        "Debug trace exceeded 12,000 source stops. Use a shorter scenario.",
      );
    const { frames, ...point } = event;
    trace.push({ ...point, frames: frames() });
  }
  if (native) {
    built.files.set(target.target, code);
    const probe = observe(index, record);
    const observer =
      target.role === "plugin" ? { plugin: probe } : { service: probe };
    log("Executing local test scenario · " + target.target);
    try {
      result = await scenario(tree, request, built, observer, log);
    } catch (e) {
      if (!trace.length) throw e;
      result = { error: e.message };
      note = "Sandbox stopped: " + e.message;
    }
    if (!trace.length)
      note =
        "No mapped line ran. Check the method, arguments, test user and pending permissions.";
  }
  async function execute() {
    let instance;
    const hit = observe(index, (event) => {
      const why = pauseAt(points, action, previous, event);
      if (!why) return;
      reason = why;
      previous = event;
      values = event.frames();
      if (!live) throw replayStop;
      const suspended = new Promise((resolve) => {
        resume = resolve;
      });
      answer.resolve(state());
      return suspended;
    });
    function visit(id, reg, bits) {
      const memory = instance?.exports.memory;
      return hit(id, reg, bits, memory ? new DataView(memory.buffer) : null);
    }
    try {
      ({ instance } = await WebAssembly.instantiate(code, {
        env: {
          __pside_debug: live ? new WebAssembly.Suspending(visit) : visit,
        },
      }));
      const fn = instance.exports[request.method];
      if (typeof fn !== "function")
        throw Error(
          "Unknown Wasm export. Choose " +
            Object.keys(instance.exports)
              .filter((n) => typeof instance.exports[n] === "function")
              .join(", "),
        );
      const args =
        typeof request.args === "string"
          ? JSON.parse(request.args)
          : (request.args ?? []);
      if (!Array.isArray(args) || args.length !== fn.length)
        throw Error(
          "Expected " +
            fn.length +
            " numeric arguments for " +
            request.method +
            ".",
        );
      const params = args.map((v) => {
        if (typeof v === "string" && /^-?[0-9]+n$/.test(v))
          return BigInt(v.slice(0, -1));
        if (typeof v !== "number" || !Number.isFinite(v))
          throw Error("Use JSON numbers or strings like 42n for i64.");
        return v;
      });
      result = await (live ? WebAssembly.promising(fn) : fn)(...params);
      if (typeof result === "bigint") result = result.toString() + "n";
      if (Array.isArray(result)) result = JSON.parse(asText(result));
      complete = true;
      reason = "returned";
    } catch (e) {
      if (e !== replayStop) {
        answer.reject(e);
        return;
      }
    }
    answer.resolve(state());
  }
  return {
    run(command) {
      action = command.action;
      if (command.breakpoints !== undefined)
        points = resolveBreakpoints(index, command.breakpoints);
      if (["inspect", "breakpoints"].includes(action)) return state();
      if (
        ![
          "launch",
          "continue",
          "stepInto",
          "stepOver",
          "stepOut",
          "stepBack",
        ].includes(action)
      )
        throw Error("Unknown debug command.");
      if (action === "stepBack" && !native)
        throw Error("Step back requires a recorded service trace.");
      if (action === "stepBack" && !trace.length)
        throw Error("This run has no source stops.");
      if (complete && action !== "stepBack")
        throw Error("Execution ended. Launch a new run.");
      if (native) {
        if (action === "stepBack") {
          cursor = Math.max(0, cursor - 1);
          reason = "step";
        } else
          while (++cursor < trace.length) {
            reason = pauseAt(points, action, previous, trace[cursor]);
            if (reason) break;
          }
        complete = cursor >= trace.length;
        if (complete)
          reason =
            result?.error || result?.reply?.error
              ? "refused"
              : result?.pending
                ? "approval pending"
                : "returned";
        else {
          previous = trace[cursor];
          values = previous.frames;
        }
        return state();
      }
      return new Promise((resolve, reject) => {
        answer = { resolve, reject };
        if (live && !startup) {
          const next = resume;
          resume = null;
          next();
        } else {
          startup = false;
          execute().catch(reject);
        }
      });
    },
  };
}
