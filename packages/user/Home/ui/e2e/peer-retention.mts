// node e2e/peer-retention.mts chromium  (or webkit)
// PLAYWRIGHT_CORE may name a folder containing node_modules/playwright-core.
// No live network, app deployment or saved browser profile is used.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import path from "node:path";
import { build } from "esbuild";

const require = createRequire(process.env.PLAYWRIGHT_CORE
    ? path.resolve(process.env.PLAYWRIGHT_CORE, "package.json") : import.meta.url);
const drivers: typeof import("playwright-core") = require("playwright-core");
const engine = process.argv[2];
if (engine !== "chromium" && engine !== "webkit") throw Error("Specify chromium or webkit.");
const bundle = await build({
    entryPoints: [path.join(import.meta.dirname, "peer-retention-page.ts")],
    bundle: true, format: "iife", write: false,
});
const framePage = `<!doctype html><script>
const home = "https://home.example.test";
window.call = (op, extra) => new Promise(resolve => {
    function got(e) {
        if (e.source !== window.parent || e.origin !== home || e.data.id !== 8) return;
        removeEventListener("message", got);
        resolve(e.data);
    }
    addEventListener("message", got);
    const group = new Uint8Array(16).fill(extra.room || 1);
    parent.postMessage({ dock: 1, type: "background-access", op, id: 8, ...extra, group }, home);
});
addEventListener("message", e => {
    if (e.source === window.parent && e.origin === home && e.data.id === 0)
        document.documentElement.dataset.access = e.data.status;
});
</script>`;

const browser = await drivers[engine].launch({ headless: true, ...(engine === "chromium" ? { chromiumSandbox: true } : {}) });
try {
    const page = await browser.newPage();
    // Exercise Home’s real permission and replacement path without opening an OS prompt.
    await page.addInitScript(() => {
        if (window.top !== window) return;
        const posted: { id: string; title: string; body: string; quiet: boolean }[] = [];
        const cleared: string[] = [];
        Object.assign(window, { posted, cleared, psibaseNotifications: {
            async permission() { return "granted"; },
            async requestPermission() { return "granted"; },
            async show(id: string, title: string, body: string, quiet: boolean) { posted.push({ id, title, body, quiet }); },
            async clear(id: string) { cleared.push(id); },
        } });
    });
    const errors: Error[] = [];
    page.on("pageerror", error => errors.push(error));
    page.setDefaultTimeout(6000);
    await page.route("**/*", route => {
        const url = route.request().url();
        if (url === "https://home.example.test/") return route.fulfill({
            contentType: "text/html", body: '<!doctype html><main></main><script src="/app.js"></script>',
        });
        if (url === "https://home.example.test/app.js") return route.fulfill({
            contentType: "application/javascript", body: bundle.outputFiles[0].text,
        });
        if (url === "https://discuss.example.test/") return route.fulfill({ contentType: "text/html", body: framePage });
        return route.abort();
    });
    await page.goto("https://home.example.test/");
    const ready = () => page.locator("body[data-ready=yes]").waitFor({ state: "attached" });
    const frame = page.frameLocator("iframe");
    const post = async (op: string, extra: object) => {
        type Client = Window & { call(op: string, extra: object): Promise<{ status: string; retained: boolean }> };
        return frame.locator("body").evaluate((_, request) =>
            (window as unknown as Client).call(request.op, request.extra), { op, extra });
    };
    await ready();
    await page.evaluate("display(false)");
    const granted = post("request", { reason: "Follow messages", retain: true });
    await page.getByRole("button", { name: /Allow @discuss/ }).click();
    assert.equal((await granted).retained, true);
    await page.reload();
    await page.locator("iframe[hidden]").waitFor({ state: "attached" });
    assert.equal(await page.locator("iframe").count(), 1);
    const denied = await post("mention", { account: "carol" });
    const allowed = await post("mention", { account: "bob", message: "not for display" });
    assert.deepEqual(denied, allowed);
    const words = await page.locator(".peer-notice").textContent();
    assert.ok(words?.includes("@bob") && !words.includes("carol") && !words.includes("not for display"));
    const toggle = page.getByRole("switch", { name: "Desktop mention alerts" });
    await toggle.click();
    await page.locator('[aria-label="Desktop mention alerts"][aria-checked=true]').waitFor();
    await page.reload();
    await page.locator("iframe[hidden]").waitFor({ state: "attached" });
    assert.equal(await toggle.getAttribute("aria-checked"), "true");
    await post("mention", { account: "bob", room: 2 });
    await page.waitForFunction("posted.length === 1");
    await post("mention", { account: "bob", room: 2 });
    await post("mention", { account: "carol", room: 2 });
    await post("mention", { account: "bob", room: 2 });
    await post("mention", { account: "bob", room: 7 });
    await page.waitForFunction("posted.length === 3");
    const items = await page.evaluate("posted") as { id: string; title: string; body: string; quiet: boolean }[];
    assert.equal(items[0].id, items[1].id);
    assert.notEqual(items[0].id, items[2].id);
    assert.deepEqual(items.map(i => i.quiet), [false, true, false]);
    assert.deepEqual(items.map(i => i.body), ["1 new mention in a room", "3 new mentions in a room", "1 new mention in a room"]);
    assert.ok(items.every(i => i.title === "@discuss"));
    await page.evaluate('dispatchEvent(new CustomEvent("psibase-notification-click", {detail: posted[0].id}))');
    await page.locator("body[data-open='2']").waitFor();
    await post("mention-clear", { room: 2 });
    await page.waitForFunction("cleared.length === 1");
    assert.deepEqual(await page.evaluate("cleared"), [items[0].id]);
    await page.evaluate("display(true)");
    const keep = page.getByRole("switch", { name: /Keep discuss/ });
    await keep.click();
    await page.locator("iframe").waitFor({ state: "detached" });
    assert.deepEqual(await page.evaluate("ready()"), { status: "allowed", retained: false });
    await page.waitForFunction("cleared.length === 2");
    assert.deepEqual(await page.evaluate("cleared"), [items[0].id, items[2].id]);
    await keep.click();
    await frame.locator("body").waitFor({ state: "attached" });
    await page.evaluate("display(false)");
    await page.getByRole("switch", { name: /Background access for discuss/ }).click();
    await frame.locator("html[data-access=denied]").waitFor({ state: "attached" });
    assert.equal(await page.locator("iframe").count(), 1);
    await page.evaluate("display(true)");
    await page.locator("iframe").waitFor({ state: "detached" });
    await page.reload();
    await ready();
    assert.equal(await page.locator("iframe").count(), 0);
    assert.deepEqual(await page.evaluate("ready()"), { status: "denied", retained: false });
    assert.deepEqual(errors, []);
    console.log(engine, "passed persistence, hidden launch, grouped local desktop updates, click routing, clear on read, revocation, foreground update and reload");
} finally {
    await browser.close();
}
