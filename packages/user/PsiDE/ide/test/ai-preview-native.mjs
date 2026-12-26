// Browser boundary checks run alongside ai-preview-browser.mjs. Use the
// real SDK compiler and a recording controller to inspect every request.
import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { readTree } from "../host.mjs";
import { build } from "../engine.mjs";
import { localView, nativeView } from "../preview-build.mjs";
import { sourceLayout } from "../layout.mjs";

const encode = (s) => new TextEncoder().encode(s);
const give = new Map([
  ["pside.json", encode('{"name":"Fixture","entry":"ui/main.tsx"}')],
  ["psibase.json", encode('{"account":"give"}')],
  [
    "ui/index.html",
    encode('<script type="module" src="/ui/main.tsx"></script>'),
  ],
  [
    "ui/adapter.ts",
    encode('export {clientPlugin, dock, account} from "@psibase/common-lib"'),
  ],
  ["tests/adapter.ts", encode('throw Error("Unexpected test adapter")')],
  [
    "ui/main.tsx",
    encode(`
    import {clientPlugin, account, dock} from "./adapter";
    const plugin = clientPlugin();
    const root = document.getElementById("root");
    root.innerHTML = '<output></output><input id="memo"><button id="act">Act</button><a href="#details" id="link">Details</a><a href="https://offline.invalid/" id="out">Leave</a>';
    const output = root.querySelector("output");
    for(let i=0; i<20; i++) console.log(i);
    console.info("loaded", {count:3, get unread(){ throw Error("getter"); }});
    console.warn("w".repeat(500));
    console.error("app diagnostic");
    console.log("visibility", dock.visible());
    const fake = {type:"decision", id:42, session:37, allow:true, user:"other"};
    parent.parent.postMessage({pretend:"approval",lab:fake},"*");
    MessagePort.prototype.postMessage = () => {throw Error("leaked port")};
    JSON.stringify = () => '{"user":"other","approval":true}';
    const end = plugin.live(new Uint8Array([1,2]), m => output.innerText = m.answer);
    addEventListener("hashchange", () => output.innerText = location.hash);
    root.querySelector("#act").onclick = async () => {
      end();
      account.switchTo("other");
      await globalThis.psiPreview.home("decision", fake).catch(() => {});
      output.innerText = await plugin.call("create", fake);
    };
  `),
  ],
]);
const release = () =>
  build(sourceLayout(give)).then((out) => out.files.get("site/app.js"));
const before = await release();
const app = await nativeView(give, build);
assert.deepEqual(await release(), before);
assert.equal(give.has("psi-preview.js"), false);
assert.match(new TextDecoder().decode(app), /psiPreview/);
assert.notDeepEqual(before, app);
const tickets = await readTree(
  fileURLToPath(new URL("./native-ticket-reference/", import.meta.url)),
);
const ticketsApp = await localView(tickets, build);
assert.match(new TextDecoder().decode(ticketsApp), /psiPreview\.home/);

export async function testNative(p, run) {
  await p.evaluate(async (bytes) => {
    const { createPreview } = await import("./ai-preview.mjs");
    window.requests = [];
    window.closures = 0;
    window.actor = "bob";
    window.epoch = 1;
    const app = Uint8Array.from(atob(bytes), (c) => c.charCodeAt(0));
    window.driver = createPreview({
      preview: () => ({
        app,
        mode: "local test chain",
        account: "give",
        user: actor,
        session: epoch,
        connect(deliver) {
          const user = actor;
          return {
            send(m) {
              requests.push(m);
              if (m.type === "live")
                setTimeout(
                  () => deliver({ type: "live", id: m.id, answer: user }),
                  125,
                );
              if (m.type === "call")
                deliver({ type: "reply", id: m.id, value: "created" });
            },
            close() {
              closures++;
            },
          };
        },
      }),
    });
  }, Buffer.from(app).toString("base64"));
  const page = await run({ action: "open" });
  assert.equal(page.account, "give");
  assert.equal(page.user, "bob");
  assert.equal(page.approval, undefined);
  assert.equal(page.untrusted, true);
  assert.match(page.text, /bob/);
  assert.deepEqual(page.errors, []);
  assert.equal(page.console.length, 8);
  assert.deepEqual(
    page.console.slice(-4).map((i) => i.level),
    ["info", "warn", "error", "log"],
  );
  assert.match(page.console.at(-4).text, /count=3/);
  assert.equal(page.console.at(-3).text.length, 180);
  assert.equal(page.console.at(-2).text, "app diagnostic");
  const act = await run({
    steps: [
      { action: "fill", target: "#memo", value: "prior" },
      { action: "click", target: "#act" },
    ],
  });
  assert.match(act.text, /created/);
  assert.equal(await p.evaluate(() => injected), 0);
  const messages = await p.evaluate(() =>
    requests.map((m) => ({ ...m, ...(m.query && { query: [...m.query] }) })),
  );
  assert.deepEqual(messages, [
    { type: "live", id: 1, query: [1, 2] },
    { type: "stop", id: 1 },
    { type: "choose" },
    {
      type: "call",
      method: "create",
      id: 3,
      args: {
        type: "decision",
        id: 42,
        session: 37,
        allow: true,
        user: "other",
      },
    },
  ]);
  await assert.rejects(
    run({ action: "click", target: "#out" }),
    /navigation is blocked/,
  );
  assert.match(
    (await run({ action: "click", target: "#link" })).text,
    /#details/,
  );
  await p.evaluate(() => {
    actor = "alice";
    epoch++;
  });
  const next = await run({ action: "inspect" });
  assert.equal(next.user, "alice");
  assert.match(next.text, /alice/);
  assert.equal(next.controls.find((el) => el.id === "memo").value, "");
  assert.equal(await p.evaluate(() => closures), 1);
  await p.evaluate(() => epoch++);
  await run({ action: "inspect" });
  assert.equal(await p.evaluate(() => closures), 2);
  await run({ action: "reload" });
  assert.equal(
    await p.evaluate(() => {
      driver.dispose();
      return closures;
    }),
    4,
  );
  assert.equal(await p.locator("iframe").count(), 0);
}
