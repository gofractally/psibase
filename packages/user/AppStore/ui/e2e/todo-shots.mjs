// Real captures of the tutorial app for its listing: node todo-shots.mjs <port>; env OUT (a directory).
// The app runs on its own host as a new account; each capture is 1280 x 800, stored as WebP.
import fs from "node:fs";
import path from "node:path";
import { T, carryOn, done, originOf, person, rand, root, signUpAtWww, step } from "./lib.mjs";

const out = process.env.OUT;
const who = `sc${rand()}`;
const p = await person({ width: 1280, height: 800 });
const webp = async (name) => {
    const png = await p.page.screenshot({ type: "png" });
    const tab = await p.page.context().newPage();
    const data = await tab.evaluate(async (b64) => {
        const img = new Image();
        img.src = `data:image/png;base64,${b64}`;
        await img.decode();
        const canvas = document.createElement("canvas");
        canvas.width = img.naturalWidth;
        canvas.height = img.naturalHeight;
        canvas.getContext("2d").drawImage(img, 0, 0);
        return canvas.toDataURL("image/webp", 0.82).split(",")[1];
    }, png.toString("base64"));
    await tab.close();
    fs.writeFileSync(path.join(out, name), Buffer.from(data, "base64"));
    return `${name}: ${fs.statSync(path.join(out, name)).size} bytes`;
};
await step(p, "the tutorial app, running: two captures for its listing", async () => {
    await signUpAtWww(p, who);
    await p.page.goto(`${originOf("todo")}/`);
    await carryOn(p, who, async () => new URL(p.page.url()).host === `todo.${root}` && (await p.page.locator("#add").isVisible()), 90000);
    const add = async (text) => {
        await p.page.fill("#text", text);
        await p.page.click("#add button");
        await p.page.locator("#items li", { hasText: text }).waitFor({ timeout: T });
    };
    // (The page's first read can be cut off by the round of signing in: load it again.)
    await p.page.waitForTimeout(1500);
    await p.page.reload();
    await p.page.waitForSelector("#items li.empty", { timeout: T });
    const first = await webp("screenshot-2.webp");
    for (const text of ["Buy milk", "Call mum", "Water the plants", "Book the train"]) await add(text);
    await p.page.locator("#items li", { hasText: "Buy milk" }).locator("input").check();
    await p.page.waitForFunction(() => document.querySelector("#items li input")?.checked, null, { timeout: T });
    await p.page.waitForTimeout(800);
    return `${await webp("screenshot-1.webp")}; ${first}`;
});
await done();
