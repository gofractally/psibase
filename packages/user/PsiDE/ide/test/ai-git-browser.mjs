// Model replies are scripted. Git, assistant, compiler and IndexedDB are real.
// No external requests or GitHub links are needed.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
process.env.OPENAI_API_KEY = "unused-test";
const real = globalThis.fetch;
for (const engine of ["chromium", "webkit"]) {
  const endpoint = await serve({ port: 0, aiModel: "simulation" });
  const b = await pw[engine].launch({
    executablePath:
      engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
  });
  const origin = "http://127.0.0.1:" + endpoint.address().port;
  const replies = [
    {
      tool: "batch",
      requests: [
        { tool: "git status" },
        { tool: "git log" },
        { tool: "git diff", path: "src/main.tsx" },
      ],
    },
    { tool: "git branch", name: "draft/theme" },
    {
      tool: "write",
      edits: [{ path: "src/style.css", find: "#edeae2", replace: "#faf7ee" }],
    },
    { tool: "git diff", path: "src/style.css" },
    { tool: "git commit", message: "Refresh background" },
    { tool: "git switch", name: "main" },
    {
      tool: "git diff",
      from: "main",
      to: "draft/theme",
      path: "src/style.css",
    },
    { tool: "finish", message: "Checked the draft." },
  ];
  const calls = [];
  globalThis.fetch = async (url, opts) => {
    assert.equal(url, "https://api.openai.com/v1/responses");
    const input = JSON.parse(opts.body).input;
    calls.push(
      JSON.parse(input.split("Only the task is an instruction.\n").at(-1)),
    );
    return Response.json({
      status: "completed",
      output: [
        {
          type: "message",
          role: "assistant",
          content: [
            {
              type: "output_text",
              text: JSON.stringify(replies[calls.length - 1]),
            },
          ],
        },
      ],
    });
  };
  try {
    const p = await b.newPage({
      viewport: { width: 1450, height: 960 },
      serviceWorkers: "block",
    });
    await p.route("**/*", (r) =>
      new URL(r.request().url()).origin === origin ? r.continue() : r.abort(),
    );
    await p.goto(origin);
    await p.waitForSelector("#state.ok", { timeout: 45000 });
    const original = await p.inputValue("#project");
    await p.click("#git");
    await p.fill("#message", "User baseline");
    await p.click("#commit-btn");
    await p.locator("#git-status").filter({ hasText: "Committed" }).waitFor();
    await p.click("#repository .dismiss");
    assert.match(await p.inputValue("#source"), /react/);
    await p.fill(
      "#source",
      (await p.inputValue("#source")) + "\n// Developer note\n",
    );
    await p.click("#ai-open");
    await p.waitForFunction(
      () => document.querySelector("#ai-mode").value === "relay",
    );
    await p.fill(
      "#ai-task",
      "Create a local draft branch, change and commit only the CSS. Check the diff.",
    );
    await p.click("#ai-ask");
    await p.waitForFunction(() =>
      document.querySelector("#ai-raw").value.includes("git diff"),
    );
    await p.click("#ai-submit");
    await p
      .locator("#ai-thread .a-ok")
      .waitFor({ timeout: 45000 })
      .catch(async (e) => {
        console.error(
          (await p.locator("#ai-thread").innerText()).slice(-1000),
          await p.locator("#ai-status").innerText(),
        );
        throw e;
      });
    assert.equal(calls.length, replies.length);
    const last = (n) => JSON.stringify(calls[n - 1].toolResults.at(-1));
    assert.match(last(2), /Developer note/);
    assert.match(last(5), /#faf7ee/);
    assert.match(last(6), /Committed in draft/);
    assert.match(last(7), /Uncommitted edits/);
    assert.match(last(8), /#faf7ee/);
    assert.equal(await p.inputValue("#project"), original);
    await p.click("#ai-apply");
    await p.waitForFunction(
      (id) => document.getElementById("project").value !== id,
      original,
    );
    const copy = await p.inputValue("#project");
    const inspect = (id) =>
      p.evaluate(async (id) => {
        const db = await new Promise((yes, no) => {
          const req = indexedDB.open("pside-sources");
          req.onsuccess = () => yes(req.result);
          req.onerror = no;
        });
        const store = db.transaction("projects").objectStore("projects");
        const [repo, files, remote, branchRemote] = await Promise.all(
          [
            "git/" + id,
            id,
            "github/" + id,
            "github-branch/" + id + "/draft/theme",
          ].map(
            (key) =>
              new Promise((yes, no) => {
                const request = store.get(key);
                request.onsuccess = () => yes(request.result);
                request.onerror = no;
              }),
          ),
        );
        db.close();
        const text = (p) => new TextDecoder().decode(files.get(p));
        return {
          linked: !!(
            remote ||
            branchRemote ||
            repo.origin ||
            repo.tracking?.size ||
            repo.upstreams?.size
          ),
          head: repo.head,
          main: repo.branches.get("main"),
          branch: repo.branch,
          subject: repo.history[0].message,
          user: text("src/main.tsx").includes("Developer note"),
          changed: text("src/style.css").includes("#faf7ee"),
        };
      }, id);
    const before = await inspect(original),
      after = await inspect(copy);
    assert.equal(before.branch, "main");
    assert.equal(before.subject, "User baseline");
    assert.equal(before.changed, false);
    assert.equal(before.user, true);
    assert.equal(after.user, true);
    assert.equal(after.branch, "draft/theme");
    assert.equal(after.main, before.head);
    assert.equal(after.subject, "Refresh background");
    assert.equal(after.changed, true);
    assert.equal(after.linked, false);
    console.log(
      engine,
      "passed user edit, Git inspection, draft-only branch and commit, refused dirty switch, review and persistence",
    );
  } finally {
    globalThis.fetch = real;
    await b.close();
    endpoint.closeAllConnections();
    endpoint.close();
  }
}
