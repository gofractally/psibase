import { DROP_MS } from "./layout.js";

// The worker owns the clock. Release one coin per window and keep at most one
// fresh ticket ready so the next search can start before the UI sees the result.
export function createRounds({ worker, ticket, release, progress, result, error }) {
  let serial = 0,
    active = 0,
    auto = false,
    hidden = false,
    waitingForChute = false,
    completed = null;

  function reserve() {
    worker.postMessage({
      after: active,
      next: auto ? { id: ++serial, ticket: ticket(), durationMs: DROP_MS } : null,
    });
  }

  function cancel() {
    if (active) worker.postMessage("stop");
    active = 0;
    waitingForChute = false;
    completed = null;
  }

  function start() {
    if (hidden || active || !release()) return;
    active = ++serial;
    worker.postMessage({
      id: active,
      ticket: ticket(),
      practice: true,
      deadline: performance.timeOrigin + performance.now() + DROP_MS,
    });
    if (auto) reserve();
  }

  function pump() {
    if (hidden || !auto) return;
    if (!active) return start();
    if (!waitingForChute || !release()) return;
    waitingForChute = false;
    // A stalled renderer may have received an entire window before the
    // previous coin cleared. Only score a result once its coin is released.
    if (completed) {
      const reply = completed;
      completed = null;
      finish(reply);
    } else reserve();
  }

  function finish(reply) {
    active = reply.nextId ?? 0;
    waitingForChute = !!active;
    if (!auto && active) cancel(); // Stop crossed a completion in transit.
    result(reply);
    if (auto) pump();
  }

  worker.onmessage = ({ data }) => {
    if (!active || data.id !== active || hidden) return;
    if (data.kind === "error") {
      cancel();
      error(data.message);
    } else if (data.kind === "progress") {
      progress(data);
    } else if (data.kind === "complete") {
      if (waitingForChute) completed = data;
      else finish(data);
    }
  };

  return {
    get mining() {
      return !!active;
    },
    start,
    pump,
    setAuto(enabled) {
      auto = enabled;
      if (!auto && waitingForChute) cancel();
      else if (active && !waitingForChute) reserve();
      else if (auto) pump();
    },
    setHidden(value) {
      hidden = value;
      if (hidden) cancel();
      else pump();
    },
    cancel,
  };
}
