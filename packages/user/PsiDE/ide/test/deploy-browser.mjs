// Exercise the production deployment UI and publisher without signing or
// publishing anything. Only Home and the loopback signer are test doubles.
import { createRequire } from "node:module";
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { serve } from "../host.mjs";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const server = await serve({ port: 0 });
const url = "http://127.0.0.1:" + server.address().port + "/";
const mock = String.raw`
const state={user:"alice"};
const calls=window.homeCalls=[];
let changed;
export function clientPlugin(){
 return {
  state:()=>state,
  onState:fn=>{changed=fn},
  accounts:async()=>["alice","publisher"],
  async callAs(name,method,params){
    if(name!==state.user || params.account!==name) throw Error("Unexpected account");
    calls.push({name,method,path:params.path,title:params.title});
    if(method==="publishListing")return "test-receipt";
  }
 };
}
export const account={switchTo(name){state.user=name ?? "alice";changed();}};
export const dock={open(app,path){calls.push({app,path});}};
`;
async function exercise(browser, engine, mode) {
  const p = await browser.newPage({ viewport: { width: 1370, height: 875 } });
  const errors = [],
    downloads = [],
    uploads = [];
  p.setDefaultTimeout(18000);
  p.on("pageerror", (error) => errors.push(error.message));
  p.on("download", () => downloads.push("download"));
  const shot = (tag) =>
    process.env.DEPLOY_SHOTS
      ? p.screenshot({
          path: resolve(
            process.env.DEPLOY_SHOTS,
            engine + "-" + mode + "-" + tag + ".png",
          ),
        })
      : Promise.resolve();
  try {
    if (mode === "home") {
      await p.route(url, async (route) => {
        const response = await route.fetch();
        await route.fulfill({
          response,
          body: (await response.text()).replace(
            "<head>",
            '<head><meta name="pside-host" content="psibase">',
          ),
        });
      });
      await p.route("**/sdk/deps/common-lib.js", (route) =>
        route.request().resourceType() === "script"
          ? route.fulfill({ body: mock, contentType: "text/javascript" })
          : route.continue(),
      );
    }
    if (mode === "local") {
      await p.route("**/target.json", (route) =>
        route.fulfill({
          json: {
            node: "http://example.localhost",
            account: "publisher",
            token: "test",
          },
        }),
      );
      await p.route("**/publish", async (route) => {
        uploads.push(route.request().postDataJSON());
        await route.fulfill({ json: { cid: "test-receipt" } });
      });
    }
    await p.goto(url);
    await p.waitForSelector("#state.ok");
    await p.selectOption("#project", "oneseat");
    await p.locator("#log").filter({ hasText: "Opened  One Seat" }).waitFor();
    await p.click("#deploy");
    await p.waitForSelector("#review[open]");
    await p.waitForSelector("#listing .store-icon");
    assert.equal(await p.locator("#listing .store-shots img").count(), 1);
    assert.equal(await p.locator("#listing li").count(), 3);
    assert.match(await p.innerText("#listing"), /One Seat/);
    assert.equal(await p.locator("#review #zip").count(), 0);
    if (mode === "offline") {
      assert.match(await p.innerText("#instruction"), /Live deployment/);
      assert.ok(await p.isHidden("#apply"));
      await p.click("#close");
      assert.ok(await p.isEnabled("#export"));
      return;
    }
    await p.waitForSelector("#deploy-account");
    await shot("account");
    if (mode === "home") {
      assert.match(await p.innerText("#new-account"), /primary account/);
      const role = (level) =>
        p.evaluate((level) => {
          const host = new URL(
            document.querySelector("#release-network").textContent,
          ).host;
          window.dispatchEvent(
            new MessageEvent("message", {
              source: window.parent,
              origin: location.protocol + "//home." + host,
              data: { dock: 1, type: "hello", level },
            }),
          );
        }, level);
      await role("approve");
      await p
        .locator("#instruction")
        .filter({ hasText: "Choose Return" })
        .waitFor();
      for (const id of ["deploy-account", "new-account", "rebind", "apply"])
        assert.ok(await p.isHidden("#" + id));
      await role(undefined);
      await p.click("#new-account");
      assert.deepEqual(await p.evaluate(() => window.homeCalls[0]), {
        app: "invite",
        path: "/",
      });
      await p.selectOption("#deploy-account", "publisher");
      await p.click("#switch-account");
    }
    await p.click("#rebind");
    await p.waitForSelector("#apply");
    await p.waitForFunction(() =>
      [...document.querySelectorAll("#listing img")].every(
        (e) => e.naturalWidth > 0,
      ),
    );
    assert.match(await p.innerText("#listing"), /@publisher/);
    await shot("ready");
    await p.setViewportSize({ width: 390, height: 844 });
    await shot("phone");
    assert.equal(
      await p.evaluate(
        () =>
          document.querySelector("#review").scrollWidth <=
          document.querySelector("#review").clientWidth,
      ),
      true,
    );
    await p.setViewportSize({ width: 1370, height: 875 });
    if (mode === "local") {
      await p.fill("#match", "other");
      await p.click("#apply");
      await p.waitForSelector("#outcome.error");
      assert.equal(uploads.length, 0);
      await p.fill("#match", "publisher");
    }
    await p.click("#apply");
    await p.locator("#outcome").filter({ hasText: "test-receipt" }).waitFor();
    await shot("receipt");
    await p.click("#edit-listing");
    assert.equal(await p.innerText("#filename"), "release/appstore/listing.md");
    await p.fill("#source", "# Second edition\n\nUpdated **listing**");
    await p.click("#deploy");
    await p.waitForSelector("#apply");
    assert.match(await p.innerText("#listing"), /Second edition/);
    if (mode === "local") await p.fill("#match", "publisher");
    await p.click("#apply");
    await p.locator("#outcome").filter({ hasText: "test-receipt" }).waitFor();
    if (mode === "home") {
      const calls = await p.evaluate(() => window.homeCalls);
      assert.equal(
        calls.filter(
          (c) => c.method === "publishListing" && c.title === "One Seat",
        ).length,
        2,
      );
      assert.ok(
        calls.some(
          (c) => c.method === "stage" && c.path === "source/pside.json",
        ),
      );
    } else {
      assert.equal(uploads.length, 2);
      assert.notEqual(uploads[0].hash, uploads[1].hash);
      for (const request of uploads) assert.equal(request.account, "publisher");
    }
  } catch (error) {
    await shot("failed");
    console.error(
      engine,
      mode,
      errors,
      (await p.innerText("body")).slice(-590),
    );
    throw error;
  } finally {
    await p.close();
  }
  assert.deepEqual(downloads, []);
  assert.deepEqual(errors, []);
}
try {
  for (const engine of ["chromium", "webkit"]) {
    const browser = await pw[engine].launch({
      executablePath:
        engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    try {
      for (const mode of ["offline", "local", "home"]) {
        await exercise(browser, engine, mode);
        console.log(engine, mode, "release preview passed");
      }
    } finally {
      await browser.close();
    }
  }
} finally {
  server.close();
}
