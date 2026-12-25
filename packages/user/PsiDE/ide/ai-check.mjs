import { compileScope } from "./ai-workspace.mjs";
import { decodeChecks, inPreview } from "./prompt.mjs";

// Draft diagnostics are untrusted text. Never turn them into markup or actions.
function diagnostic(value) {
  return String(value ?? "")
    .slice(0, 480)
    .replace(/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g, " ")
    .trim();
}

function base64(bytes) {
  let value = "";
  for (let i = 0; i < bytes.length; i += 8192)
    value += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(value);
}

// Render only the compiled module and styles in the standard React mount.
// Never copy a project's HTML, arbitrary resource tags or Home bridge here.
function preview(files, steps, key) {
  const app = base64(files.get("site/app.js"));
  const style = base64(files.get("site/app.css") ?? new Uint8Array());
  // Start the test before the app. Keep the reply key out of both the script
  // URL and the DOM seen by the app. This is a UI check, not an attestation.
  const harness = `(() => {
    const script = document.currentScript;
    const key = script.dataset.key;
    script.remove();
    (${inPreview.toString()})(${JSON.stringify(steps)}, key);
  })();`;
  const test = base64(new TextEncoder().encode(harness));
  return `<!doctype html><meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src data: 'wasm-unsafe-eval'; style-src data: 'unsafe-inline'; img-src data:; worker-src 'none'; connect-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'">
    <meta name="referrer" content="no-referrer">
    <link rel="stylesheet" href="data:text/css;base64,${style}">
    <div id="root"></div>
    <script data-key="${key}" src="data:text/javascript;base64,${test}"></script>
    <script type="module" src="data:text/javascript;base64,${app}"></script>`;
}

export async function checkDraft(files, { signal, progress = () => {} } = {}) {
  let worker, frame, listener, deadline, uiDeadline, abort;
  try {
    return await new Promise((resolve, reject) => {
      const fail = (message) =>
        resolve({
          ok: false,
          message: diagnostic(message) || "Draft check failed.",
        });
      abort = () =>
        reject(new DOMException("Draft check cancelled.", "AbortError"));
      if (signal?.aborted) return abort();
      signal?.addEventListener("abort", abort, { once: true });
      deadline = setTimeout(
        () => fail("Draft check timed out after 6 minutes."),
        360000,
      );
      const snapshot = new Map();
      for (const [name, bytes] of files)
        snapshot.set(name, new Uint8Array(bytes));
      const seq = crypto.randomUUID();
      worker = globalThis.startPsiWorker
        ? globalThis.startPsiWorker()
        : new Worker(new URL("./worker.mjs", import.meta.url), {
            type: "module",
          });
      worker.onerror = (event) => {
        event.preventDefault();
        fail(event.message || "Could not load the draft compiler.");
      };
      worker.onmessageerror = () =>
        fail("Could not read the draft build result.");
      worker.onmessage = ({ data }) => {
        if (!worker || data?.seq !== seq || signal?.aborted) return;
        try {
          if (typeof data.line === "string")
            return progress(diagnostic(data.line));
          worker.terminate();
          worker = null;
          if (data.error) return fail(data.error);
          const result = data.result;
          if (!(result?.files instanceof Map))
            return fail("Invalid draft build result.");
          const warning = compileScope(snapshot, result.files);
          if (result.account === "tickets")
            return resolve({
              ok: true,
              message:
                "Tickets built. Open a copy, then use Test UI for the Home scenario.",
            });
          const input =
            snapshot.get("tests/ui.json") ?? snapshot.get("test/ui.json");
          if (!input)
            return resolve({
              ok: true,
              message:
                "Draft built. No UI test was provided." +
                (warning ? " " + warning : ""),
              built: result,
            });
          const steps = decodeChecks(input);
          const key = crypto.randomUUID();
          const expected = steps.length + " checks passed";
          progress("Running UI checks in a temporary sandbox…");
          if (signal?.aborted) return;
          frame = document.createElement("iframe");
          frame.hidden = true;
          frame.title = "Temporary draft UI test";
          frame.setAttribute("sandbox", "allow-scripts allow-forms");
          frame.referrerPolicy = "no-referrer";
          const testFiles = new Map(result.files);
          if (result.preview) testFiles.set("site/app.js", result.preview);
          frame.srcdoc = preview(testFiles, steps, key);
          listener = (event) => {
            if (!frame.contentWindow || event.source !== frame.contentWindow)
              return;
            // Do not let draft messages reach other editor tools.
            event.stopImmediatePropagation();
            const reply = event.data;
            if (
              event.origin !== "null" ||
              reply?.key !== key ||
              typeof reply.ok !== "boolean" ||
              typeof reply.text !== "string" ||
              reply.text.length > 480
            )
              return;
            if (reply.ok && reply.text === expected)
              resolve({
                ok: true,
                message:
                  "Draft built. " +
                  expected +
                  "." +
                  (warning ? " " + warning : "") +
                  (result.checkedService
                    ? " " +
                      result.checkedService.checks +
                      " service checks passed · " +
                      result.checkedService.refused +
                      " expected refusals. Test PSI only."
                    : ""),
                checkedService: result.checkedService,
                built: result,
              });
            else if (!reply.ok && /^Check [1-9]\d? failed · /.test(reply.text))
              fail(reply.text);
          };
          window.addEventListener("message", listener, true);
          uiDeadline = setTimeout(
            () => fail("No UI result within 8 seconds."),
            8000,
          );
          document.body.append(frame);
        } catch (error) {
          fail(error.message);
        }
      };
      worker.postMessage({ seq, files: snapshot, runServiceChecks: true });
    });
  } catch (error) {
    if (signal?.aborted) throw error;
    return {
      ok: false,
      message: diagnostic(error.message) || "Could not check the draft.",
    };
  } finally {
    clearTimeout(deadline);
    clearTimeout(uiDeadline);
    signal?.removeEventListener("abort", abort);
    if (listener) window.removeEventListener("message", listener, true);
    frame?.remove();
    worker?.terminate();
  }
}
