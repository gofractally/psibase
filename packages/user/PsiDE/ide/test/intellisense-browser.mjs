// Run against a prepared IDE. The real TypeScript compiler stays in the worker.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { serve } from "../host.mjs";

const pw = createRequire(process.env.PLAYWRIGHT_CORE ?
  resolve(process.env.PLAYWRIGHT_CORE,"package.json") : import.meta.url)("playwright-core");
const server = await serve({port: 0});
try {
  for (const engine of ["chromium","webkit"]) {
    const browser = await pw[engine].launch({
      executablePath:engine === "chromium" ? process.env.CHROME : process.env.WEBKIT,
    });
    const page = await browser.newPage({viewport:{width:1410,height:880}});
    const errors = [], workers = [];
    const source = page.locator("#source");
    const pop = page.locator(".ts-popover");
    const healthy = () => page.locator('#ts-diagnostics[data-state="ok"]').waitFor();
    const cursor = async pos => source.evaluate((editor, offset) => {
      editor.focus();
      editor.setSelectionRange(offset,offset);
    },pos);
    const add = async (path, content) => {
      page.once("dialog", dialog => dialog.accept(path));
      await page.click("#add");
      await page.locator("#filename").filter({hasText:path}).waitFor();
      await source.fill(content);
    };
    const key = code => page.keyboard.press(code);
    const shot = async name => {
      if (process.env.TS_SHOTS) await page.screenshot({path:resolve(process.env.TS_SHOTS,engine+"-"+name+".png")});
    };
    try {
      page.setDefaultTimeout(13000);
      page.on("pageerror", e=>errors.push(e.message));
      page.on("worker", worker=>{if(worker.url().endsWith("/intellisense-worker.mjs")) workers.push(worker);});
      page.on("response", r=>{if(r.status()>=400) console.warn(r.status(),r.url());});
      await page.goto("http://127.0.0.1:"+server.address().port);
      await page.locator("#state.ok").waitFor();
      await healthy();
      const code = "const user = { tickets: 2, account: 'alice' };\nconst seats: number = user.tickets;\n";
      await source.fill(code+"const incorrect: string = seats;\n");
      await page.locator('#ts-diagnostics[data-state="error"]').waitFor();
      await page.locator("#ts-marks .ts-issue").waitFor();
      await page.click("#ts-diagnostics");
      await pop.getByText(/TS2322/).waitFor();
      await shot("diagnostics");
      await pop.locator("button").first().click();
      assert.equal(await source.evaluate(e=>e.value.slice(e.selectionStart,e.selectionEnd)),"incorrect");

      await source.fill(code);
      await healthy();
      const at = code.lastIndexOf("tickets")+2;
      await cursor(at);
      await key("Control+i");
      await pop.getByText(/tickets: number/).waitFor();
      await shot("hover");
      await key("Escape");
      await key("Shift+F12");
      await pop.getByText("References").waitFor();
      assert.equal(await pop.locator(".ts-location").count(),2);
      await key("Escape");
      await key("F12");
      await page.waitForFunction(pos=>document.getElementById("source").selectionStart===pos, code.indexOf("tickets"));
      await key("F2");
      await page.getByPlaceholder("New symbol name").fill("passes");
      await key("Enter");
      await pop.getByRole("button",{name:"Apply"}).click();
      assert.equal(await source.inputValue(), code.replaceAll("tickets","passes"));
      await healthy();

      const prefix = code+"user.ti";
      await source.fill(prefix);
      await cursor(prefix.length);
      await key("Control+Space");
      await pop.getByRole("option").filter({hasText:"tickets"}).waitFor();
      await shot("completion");
      await key("Tab");
      assert.equal(await source.inputValue(),code+"user.tickets");
      await healthy();
      assert.equal(workers.length,1,"editing must reuse a single language worker");

      await source.fill(prefix);
      await cursor(prefix.length-1);
      await page.click("#vim");
      await page.locator(".cm-content").waitFor();
      await key("A");
      await key("Control+Space");
      await pop.getByRole("option").filter({hasText:"tickets"}).waitFor();
      await key("Enter");
      await healthy();
      assert.equal(await source.inputValue(),code+"user.tickets");
      await key("Escape");
      await key("u");
      assert.equal(await source.inputValue(),prefix);
      await page.locator(".cm-content .ts-issue").waitFor();
      await shot("vim");
      await page.click("#vim");
      await add("src/shared.ts","export const reserved = 22;");
      await healthy();
      await page.click('[data-path="src/main.tsx"]');
      const cross = "import * as seats from './shared';\nconst total = seats.reserved;";
      await source.fill(cross);
      await healthy();
      await cursor(cross.indexOf("reserved")+3);
      await page.click("#ts-rename");
      await page.getByPlaceholder("New symbol name").fill("capacity");
      await key("Enter");
      await pop.getByText("src/shared.ts").waitFor();
      await pop.getByRole("button",{name:"Apply"}).click();
      await healthy();
      assert.equal(await source.inputValue(),cross.replace("reserved","capacity"));
      await cursor(cross.indexOf("reserved")+3);
      await page.click("#ts-definition");
      await page.locator("#filename").filter({hasText:"src/shared.ts"}).waitFor();
      assert.equal(await source.inputValue(),"export const capacity = 22;");

      if(process.env.PSIDE_GITHUB_RELEASE) {
        const schema=await readFile(resolve(process.env.PSIDE_GITHUB_RELEASE,"schema/client-api.json"),"utf8");
        await add("deps/github/client-api.json",schema);
        await page.click('[data-path="src/main.tsx"]');
        const client = "import type { Client, Methods } from '@psibase/github';\ndeclare const github: Client;\nconst input: Methods['authorize']['args'] = {repo:'owner/repo',write:false};\ngithub.auth";
        await source.fill(client);
        await cursor(client.length);
        await key("Control+Space");
        await pop.getByRole("option").filter({hasText:"authorize"}).first().waitFor();
        await key("Tab");
        assert.equal(await source.inputValue(),client+"orize");
        await page.keyboard.type("(input.repo, input.write);");
        await healthy();
        await cursor(client.length-1);
        await key("Control+i");
        await pop.getByText(/authorize.*repo: string.*write: boolean/).waitFor();
        await shot("github");
        await key("Escape");
      }
      await page.setViewportSize({width:375,height:730});
      assert(await page.evaluate(()=>document.body.scrollWidth<=innerWidth));
      await page.selectOption("#project","tickets");
      await page.waitForFunction(()=>document.querySelector("#filename").textContent.endsWith(".rs"));
      assert.equal(await page.locator("#ts-tools").isVisible(),false);
      await page.setViewportSize({width:1410,height:880});
      await page.click("#file-view");
      await page.click('[data-path="ui/Tickets.tsx"]');
      const tokens = "import type { Service } from '@psibase/tokens';\ndeclare const tokens: Service;\ntokens.tra";
      await source.fill(tokens);
      await cursor(tokens.length);
      await key("Control+Space");
      await pop.getByRole("option").filter({hasText:"transfer"}).waitFor();
      await key("Tab");
      assert.equal(await source.inputValue(),tokens+"nsfer");
      await healthy();
      await cursor(tokens.length-1);
      await key("Control+i");
      await pop.getByText(/transfer.*token_id/s).waitFor();
      await shot("tokens");
      assert.deepEqual(errors,[]);
      console.log(engine,"passed diagnostics, quick info, definition, references, rename, completion, Vim undo and project switch");
    } catch (error) {
      await shot("failed");
      console.log(engine,errors,(await page.locator("#log").innerText()).slice(-400),
        await page.locator("#ts-diagnostics").getAttribute("title",{timeout:1000}).catch(()=>null),
        (await pop.innerText({timeout:500}).catch(()=>"")).slice(0,140));
      throw error;
    } finally {
      await browser.close();
    }
  }
} finally {
  server.close();
}
