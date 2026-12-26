// Real browser worker and virtual project. No credentials, model or chain.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";
const pw = createRequire(process.env.PLAYWRIGHT_CORE
  ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
  : import.meta.url)("playwright-core");

const server = await serve({port:0});
try {
  for (const engine of ["chromium","webkit"]) {
    const browser = await pw[engine].launch({
      executablePath: engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    try {
      const page = await browser.newPage();
      const failed = [];
      page.on("response", response => {
        if (!response.ok()) failed.push([response.url(),response.status()]);
      });
      const url = "http://127.0.0.1:" + server.address().port;
      // Use a same-origin document without starting the editor's own build.
      await page.goto(url + "/desk.css");
      const [hover, refs, rename, diagnostics] = await page.evaluate(async () => {
        const { checkDraft } = await import("/ai-check.mjs");
        const enc = s => new TextEncoder().encode(s);
        const path = "ui/index.ts";
        const project = new Map([
          ["pside.json", enc(JSON.stringify({ name:"example", entry:path }))],
          [path, enc("const score: number = 20;\nconst display: string = score;\n")],
        ]);
        const query = (kind, params={}) => checkDraft(project, {
          intellisense:{ kind, path, offset:7, ...params },
        });
        return [
          await query("hover"), await query("references"),
          await query("rename", { newName:"amount" }), await query("diagnostics"),
        ];
      });
      assert.deepEqual(failed,[]);
      for (const reply of [hover,refs,rename,diagnostics]) assert(reply.ok,reply.message);
      assert.match(hover.items[0].text,/score: number/);
      assert.equal(refs.items.length,2);
      assert.deepEqual(rename.items.map(item=>item.text),["amount","amount"]);
      assert.match(diagnostics.items[0].text,/TS2322/);
      console.log(engine,"passed hover, references, rename preview and diagnostics");
    } finally {
      await browser.close();
    }
  }
} finally {
  server.close();
}
