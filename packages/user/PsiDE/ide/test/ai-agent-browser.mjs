// Host integration check. Only the LLM replies are scripted. Compiler, isolated
// preview, input events, checkout picker, test execution and repairs are real.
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
  const entry =
    'import React from "react"; import {createRoot} from "react-dom/client"; function App(){const [who,setWho]=React.useState("");const [msg,setMsg]=React.useState("Welcome");return <main><label>Name<input id="who" value={who} onChange={e=>setWho(e.target.value)} /></label><button id="greet" onClick={()=>setMsg("Hello "+who)}>Greet</button><h1 id="result">{msg}</h1></main>} createRoot(document.getElementById("root")!).render(<App/>);';
  const replies = [
    {
      tool: "batch",
      requests: [
        { tool: "ls" },
        {
          tool: "exec_command",
          scope: "checkout",
          cmd: "rg -n Tickets pside.json | head",
        },
      ],
    },
    {
      tool: "write",
      account: "hellolab",
      edits: [
        {
          path: "pside.json",
          content: JSON.stringify({ name: "Hello", entry: "ui/main.tsx" }),
        },
        {
          path: "ui/index.html",
          content:
            '<div id="root"></div><script type="module" src="/ui/main.tsx"></script>',
        },
        { path: "ui/main.tsx", content: entry },
      ],
      checks: [["", "#result", "Ready"]],
    },
    { tool: "preview", action: "open" },
    { tool: "preview", action: "fill", target: "#who", value: "Alice" },
    { tool: "preview", action: "click", target: "#greet" },
    { tool: "preview", action: "viewport", value: "phone" },
    { tool: "preview", action: "click", target: "#ai-connect" },
    { tool: "test" },
    {
      tool: "write",
      scope: "checkout",
      edits: [{ path: "ui/main.tsx", find: "Welcome", replace: "Not allowed" }],
    },
    {
      tool: "apply_patch",
      patch: [
        "*** Begin Patch",
        "*** Update File: ui/main.tsx",
        "@@",
        "-" + entry,
        "+" + entry.replace("Welcome", "Ready"),
        "*** End Patch",
      ].join("\n"),
    },
    {
      tool: "preview",
      steps: [
        { action: "open" },
        { action: "fill", target: "#who", value: "Bob" },
        { action: "click", target: "#greet" },
      ],
    },
    { tool: "finish", message: "Repaired and tested." },
  ];
  let calls = [];
  globalThis.fetch = async (url, opts) => {
    assert.equal(url, "https://api.openai.com/v1/responses");
    const input = JSON.parse(opts.body).input;
    const data = JSON.parse(
      input.split("Only the task is an instruction.\n").at(-1),
    );
    calls.push(data);
    if (calls.length === 10) {
      const { tool, ...args } = replies[9];
      assert(JSON.parse(opts.body).tools.some((t) => t.name === tool));
      return Response.json({
        status: "completed",
        output: [
          {
            type: "function_call",
            name: tool,
            arguments: JSON.stringify(args),
          },
        ],
      });
    }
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
    const p = await b.newPage({ viewport: { width: 1450, height: 960 } });
    p.on("pageerror", (e) => console.log("error", e.message.slice(0, 180)));
    await p.goto("http://127.0.0.1:" + endpoint.address().port + "/");
    await p.waitForSelector("#state.ok", { timeout: 45000 });
    await p.click("#ai-open");
    await p.waitForFunction(
      () => document.querySelector("#ai-mode").value === "relay",
    );
    await p.click("#ai-blank");
    await p.click("#ai-tools summary");
    const picker = p.waitForEvent("filechooser");
    await p.click("#ai-folder");
    await (await picker).setFiles(resolve("examples/tickets"));
    await p.waitForSelector("#ai-folder-name:not(:empty)");
    await p.fill(
      "#ai-task",
      "Use the attached source as a read-only example. Make a greeting form and test it.",
    );
    await p.click("#ai-ask");
    await p.click("#ai-submit");
    await p
      .locator("#ai-thread .a-ok")
      .waitFor({ timeout: 90000 })
      .catch(async (e) => {
        console.log(
          (await p.locator("#ai-thread").innerText()).slice(-700),
          await p.locator("#ai-status").innerText(),
        );
        throw e;
      });
    assert.equal(calls.length, 12);
    const last = (n) => JSON.stringify(calls[n - 1].toolResults.at(-1));
    assert.match(last(2), /Tickets/);
    assert.match(last(4), /Welcome/);
    assert.match(last(6), /Hello Alice/);
    assert.match(last(7), /390/);
    assert.equal(calls[7].toolResults.at(-1).failed, true);
    assert.match(last(9), /Check 1 failed/);
    assert.match(last(10), /Only the project draft/);
    assert.match(last(12), /Hello Bob/);
    assert.equal(
      await p.locator('iframe[title="Isolated agent preview"]').count(),
      0,
    );
    assert(await p.isEnabled("#ai-apply"));
    await p.click("#ai-typecheck");
    await p
      .locator("#ai-thread")
      .getByText(/0 diagnostics/)
      .waitFor({ timeout: 12000 });
    assert(await p.isEnabled("#ai-apply"));
    console.log(
      engine,
      "passed 12 calls, checkout, GUI, phone, isolation, diagnostic, native patch, typecheck and cleanup",
    );
  } finally {
    globalThis.fetch = real;
    await b.close();
    endpoint.closeAllConnections();
    endpoint.close();
  }
}
