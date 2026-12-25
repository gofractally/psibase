// Run from the PsiDE SDK. Tests use the real Wasm build worker and React
// bundle. All requests outside the test server are intercepted offline.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { serve } from "../host.mjs";
import { testNative } from "./ai-preview-native.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const endpoint = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + endpoint.address().port;
const fixture = `
import {useState} from "react";
import {createRoot} from "react-dom/client";
function App(){
  const [name,setName]=useState("Rae");
  const [kind,setKind]=useState("apple");
  const [called,setCalled]=useState("waiting");
  const [qty,setQty]=useState(1);
  async function guard(){
    let access;
    try{access=parent.parent.document.body.id}catch{access="denied"}
    try{localStorage.getItem("fixture");access+=" storage-visible"}catch{access+=" storage-denied"}
    parent.parent.postMessage({pretend:"model-action"},"*");
    try{await fetch("https://offline.invalid/mock")}catch{}
    setCalled(access);
  }
  return <main>
    <h1>Basket</h1>
    <label>Name<input id="name" value={name} onChange={e=>setName(e.target.value)} onKeyDown={e=>{if(e.key==="Escape")setName("cleared")}}/></label>
    <select aria-label="Fruit" id="kind" value={kind} onChange={e=>setKind(e.target.value)}><option value="apple">Apple</option><option value="pear">Pear</option><option disabled value="gone">Sold out</option></select>
    <input id="secret" type="password" defaultValue="redacted-example" />
    <input id="hidden" type="hidden" defaultValue="hidden-example" />
    <input id="file" type="file" />
    <input id="code" type="text" autoComplete="one-time-code" defaultValue="otp-example" />
    <button id="more" onClick={()=>setQty(n=>n+1)}>More</button>
    <button id="guard" onClick={guard}>Boundary</button>
    <button id="oops" onClick={()=>{throw Error("Preview fixture fault")}}>Oops</button>
    <button id="disabled" disabled>Disabled</button>
    <button id="invisible" style={{display:"none"}}>invisible-example</button>
    <button id="navigate" onClick={()=>location.assign("https://offline.invalid/destination")}>Navigate</button>
    <a id="external" href="https://offline.invalid/link">External</a>
    <output>{name} {kind} {qty} {called}</output>
  </main>
}
createRoot(document.getElementById("root")).render(<App/>);
`;
try {
  for (const engine of ["chromium", "webkit"]) {
    const browser = await pw[engine].launch({
      executablePath:
        engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    try {
      const ctx = await browser.newContext({
        serviceWorkers: "block",
        acceptDownloads: false,
      });
      const outside = [];
      await ctx.route("**/*", (route) => {
        const url = new URL(route.request().url());
        if (url.origin === origin && route.request().method() === "GET")
          return route.continue();
        outside.push(url.hostname + url.pathname);
        return route.abort();
      });
      if (ctx.routeWebSocket)
        await ctx.routeWebSocket("**/*", (ws) => ws.close());
      const p = await ctx.newPage();
      p.on("console", (m) => {
        if (m.type() === "error") console.log(engine, m.text().slice(0, 180));
      });
      p.on("pageerror", (e) =>
        console.log(engine, "pageerror", e.message.slice(0, 160)),
      );
      await p.route(origin + "/test-page", (r) =>
        r.fulfill({
          contentType: "text/html",
          body: '<!doctype html><body id="host-private"><button id="host-control">Host action</button></body>',
        }),
      );
      await p.goto(origin + "/test-page");
      await p.evaluate(async (src) => {
        const { createPreview } = await import("./ai-preview.mjs");
        const { createProject } = await import("./project.mjs");
        const tree = await createProject("basket");
        const enc = (s) => new TextEncoder().encode(s);
        tree.set("src/main.tsx", enc(src));
        tree.set(
          "index.html",
          enc(
            '<div id="root"></div><script>document.title="unexpected"</script><script type="module" src="/src/main.tsx"></script>',
          ),
        );
        window.tree = tree;
        window.driver = createPreview();
        window.hostClicks = 0;
        document.querySelector("#host-control").onclick = () =>
          window.hostClicks++;
        window.injected = 0;
        window.addEventListener("message", (e) => {
          if (e.data?.pretend) window.injected++;
        });
      }, fixture);
      const run = (request) =>
        p.evaluate((request) => driver.run(tree, request), request);
      const first = await run({ action: "open" });
      console.log(
        engine,
        "opened",
        first.title,
        first.controls.length,
        "controls",
      );
      assert.equal(first.title, "Basket");
      assert.equal(first.mode, "isolated web UI");
      assert.equal(first.viewport.width, 1080);
      assert.equal(first.viewport.height, 820);
      assert.ok(first.viewport.scrollWidth >= 1080);
      assert.equal(first.controls[0].rect.length, 4);
      assert.deepEqual(first.errors, []);
      assert.equal(first.controls[0].label, "Name");
      assert.equal(first.controls[0].value, "Rae");
      assert.equal(first.controls[1].options[1].label, "Pear");
      assert.doesNotMatch(
        JSON.stringify(first),
        /redacted-example|hidden-example|invisible-example|otp-example|host-private/,
      );
      const active = await run({
        steps: [
          { action: "fill", target: 1, value: "June" },
          { action: "select", target: "#kind", value: "pear" },
          { action: "click", target: "#more" },
        ],
      });
      assert.equal(active.steps, 3);
      assert.match(active.text, /June pear 2 waiting/);
      const phone = await run({ action: "viewport", value: "phone" });
      assert.equal(phone.viewport.width, 390);
      assert.equal(phone.viewport.height, 844);
      assert.match(phone.text, /June pear 2 waiting/);
      await assert.rejects(
        run({ action: "viewport", value: "custom" }),
        /phone or desktop/,
      );
      const back = await run({ action: "viewport", value: "desktop" });
      assert.equal(back.viewport.width, 1080);
      assert.match(back.text, /June pear 2 waiting/);
      assert.match(
        (await run({ action: "inspect" })).text,
        /June pear 2 waiting/,
      );
      for (const id of [
        "#secret",
        "#hidden",
        "#code",
        "#file",
        "#invisible",
        "#disabled",
        "#host-control",
        "#external",
      ])
        await assert.rejects(
          run({ action: "click", target: id }),
          /excluded|disabled|blocked/,
        );
      await assert.rejects(
        run({ action: "fill", target: "#secret", value: "refused" }),
        /excluded/,
      );
      await assert.rejects(
        run({ action: "select", target: "#kind", value: "gone" }),
        /enabled option/,
      );
      await assert.rejects(
        run({ action: "evaluate", value: "1+1" }),
        /Use preview/,
      );
      await assert.rejects(
        run({ action: "click", target: "body > button" }),
        /numbered control/,
      );
      await assert.rejects(
        run({ steps: Array(11).fill({ action: "inspect" }) }),
        /10 preview steps/,
      );
      assert.match(
        (await run({ action: "press", target: "#name", value: "Escape" })).text,
        /cleared pear 2/,
      );
      const guard = await run({ action: "click", target: "#guard" });
      assert.match(guard.text, /denied storage-denied/);
      assert.equal(await p.evaluate(() => hostClicks + injected), 0);
      assert.deepEqual(outside, []);
      const oops = await run({ action: "click", target: "#oops" });
      assert.ok(
        oops.errors.some((message) =>
          /Preview fixture fault|Script error/.test(message),
        ),
        JSON.stringify(oops.errors),
      );
      const again = await run({ action: "reload" });
      assert.match(again.text, /Rae apple 1 waiting/);
      assert.deepEqual(again.errors, []);
      const changed = await p.evaluate(async (src) => {
        tree = new Map(tree);
        tree.set(
          "src/main.tsx",
          new TextEncoder().encode(src.replace("Basket", "Orchard")),
        );
        return await driver.run(tree, { action: "inspect" });
      }, fixture);
      assert.equal(changed.title, "Orchard");
      await run({ action: "click", target: "#navigate" }).catch((e) =>
        assert.match(e.message, /navigation was blocked|stopped responding/),
      );
      await p.waitForTimeout(200);
      assert.deepEqual(outside, []);
      assert.equal(new URL(p.url()).pathname, "/test-page");
      const auto = await p.evaluate(async (src) => {
        const attempt = new Map(tree);
        attempt.set(
          "src/main.tsx",
          new TextEncoder().encode(
            src + ";location.assign('https://offline.invalid/automatic');",
          ),
        );
        try {
          return await driver.run(attempt, { action: "open" });
        } catch (e) {
          return String(e.message);
        }
      }, fixture);
      assert.deepEqual(outside, []);
      assert.equal(new URL(p.url()).pathname, "/test-page");
      if (typeof auto === "string")
        assert.match(auto, /navigation was blocked|stopped responding/);
      const aborted = await p.evaluate(async () => {
        const ctrl = new AbortController();
        const pending = driver.run(tree, { action: "reload" }, ctrl.signal);
        ctrl.abort();
        try {
          await pending;
        } catch (e) {
          return [e.name, document.querySelectorAll("iframe").length];
        }
      });
      assert.deepEqual(aborted, ["AbortError", 0]);
      await assert.rejects(
        p.evaluate(async () => {
          const invalid = new Map(tree);
          invalid.set(
            "src/main.tsx",
            new TextEncoder().encode("export const broken = ;"),
          );
          return await driver.run(invalid, { action: "open" });
        }),
        /Build failed/,
      );
      assert.equal(await p.locator("iframe").count(), 0);
      await p.evaluate(() => driver.dispose());
      await testNative(p, run);
      assert.deepEqual(outside, []);
      console.log(
        engine,
        "passed SDK build, state, GUI actions, safety, navigation, abort, invalid build, native bridge and console",
      );
    } finally {
      await browser.close();
    }
  }
} finally {
  endpoint.close();
}
