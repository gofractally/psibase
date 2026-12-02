// A network that is renamed: the app under the network's name, old
// addresses and the front page (gofractally/psibase#2275).
//
// IT RENAMES THE NETWORK AND CANNOT NAME IT BACK (see the end): run it only
// against a chain that is thrown away afterwards, never one others use.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   CHAIN_DIR=<chain directory> PSIBASE=<path to the psibase client> \
//   node renamed-network.mjs <port>
//
// Run from a tree that has signin-lib.mjs beside it and
// ../../../Tokens2/ui/e2e/chain-cli.mjs (or name that with CHAIN_CLI).
import os from "node:os";
import path from "node:path";

import { S, app, browser, done, newAccount, port, rand, root, sessionSub, step } from "./signin-lib.mjs";

const A = `rn${rand()}1`;
const host = root.replace(/:\d+$/, "");
const idle = (page) => page.waitForLoadState("networkidle", { timeout: 8000 }).catch(() => {});


import fs from "node:fs";
import { execFileSync } from "node:child_process";
// The command-line client, pointed at the node under test through its socket.
//   PSIBASE    the client (default ~/psibase-tokens2-build/rust/release/psibase)
//   CHAIN_DIR  the node's directory, which holds its `socket`
const psibase = process.env.PSIBASE ?? path.join(os.homedir(), "psibase-tokens2-build/rust/release/psibase");
const chainDir = process.env.CHAIN_DIR ?? "/tmp/tokens2-chain-c";
fs.mkdirSync("/tmp/pw-signin", { recursive: true });
const rename = (name) => {
    const f = "/tmp/pw-signin/rename.json";
    fs.writeFileSync(f, JSON.stringify([{ sender: "branding", service: "branding", method: "setNetworkName", data: { name } }]));
    try {
        return execFileSync(psibase, ["push", "-a", `http://${host}/`, "--proxy", `unix:${chainDir}/socket`, f], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim().split("\n").pop();
    } catch (e) {
        return "FAILED " + (e.stderr || e.message).trim().split("\n").slice(-2).join(" | ");
    }
};
// Where a host sends a stranger's request, if anywhere (asked through the node's socket).
const redirectOf = (label) => {
    try {
        return execFileSync("curl", ["-s", "-o", "/dev/null", "-w", "%{redirect_url}", "--unix-socket", `${chainDir}/socket`, `http://${label}.${host}/common/rootdomain`], { encoding: "utf8" }).trim() || "(itself)";
    } catch {
        return "(not asked)";
    }
};
// The home page is entered, at the host the network is named after now, as
// the account, and stays entered: the host accepts the session it is given.
const entersHome = async (p, page, from, name, account) => {
    await page.goto(from);
    const end = Date.now() + 60000;
    let clicked = false;
    while (!(new URL(page.url()).host === `${name}.${root}` && new URL(page.url()).pathname !== "/common/accept-session")) {
        if (Date.now() > end) throw new Error(`did not reach ${name}.${root}; at ${page.url().slice(0, 140)}`);
        const choice = page.locator(`text=Continue as ${account}`).first();
        if (!clicked && (await choice.isVisible().catch(() => false))) { clicked = true; await choice.click().catch(() => {}); }
        await page.waitForTimeout(300);
    }
    await idle(page); await page.waitForTimeout(3000);
    const at = new URL(page.url());
    if (at.host !== `${name}.${root}`) throw new Error(`${name}.${root} sent the visitor on to ${at.href.slice(0, 140)}`);
    const sub = await sessionSub(p, name);
    if (sub !== account) throw new Error(`the session at ${name}.${root} is ${sub}`);
    return `at ${at.host} as ${sub}`;
};
// The network's bare name is its front page, `www`, whatever the network
// is called: the app that lives under the network's name is the older
// homepage, reached by that name.
const frontPage = async (page) => {
    await page.goto(`${S}://${root}/`);
    await page.waitForURL((u) => u.host === `www.${root}`, { timeout: 60000 });
    return "the bare name leads to www";
};
// Renaming the network is the branding service acting as its own account
// (governance, in a real network): on a network that bills it needs fuel
// for that, which the script gives it. The helper is beside the wallet's
// scripts; CHAIN_CLI names it when this one is run from a copy.
const { findCli } = await import(process.env.CHAIN_CLI ?? new URL("../../../Tokens2/ui/e2e/chain-cli.mjs", import.meta.url).href);
findCli(port)?.fuel("branding");
const a = await newAccount("A", A);
console.log(`ok   ${A} signs up`);
try {
    await step(a, "a network that was never named: the app under the network's name is entered at its host and stays entered", async (page) => {
        const landed = await entersHome(a, page, `${S}://supervisor.${root}/sign-in.html?app=network&path=/`, "network", A);
        return `${landed}; ${await frontPage(page)}`;
    });
    await step(a, "named once: an old address signs the account in at the new host, where it stays; the old name leads to the new", async (page) => {
        const out = rename("renamed1");
        if (out.startsWith("FAILED")) throw new Error(out);
        await page.waitForTimeout(2500);
        const landed = await entersHome(a, page, `${S}://supervisor.${root}/sign-in.html?app=network&path=/`, "renamed1", A);
        return `${landed}; homepage -> ${redirectOf("homepage")}; network -> ${redirectOf("network")}`;
    });
    await step(a, "renamed again: the first new name leads to the newest host, entered as the account, and the bare name is still the front page", async (page) => {
        const out = rename("renamed2");
        if (out.startsWith("FAILED")) throw new Error(out);
        await page.waitForTimeout(2500);
        const old = await entersHome(a, page, `${S}://supervisor.${root}/sign-in.html?app=renamed1&path=/`, "renamed2", A);
        return `by the first new name: ${old}; ${await frontPage(page)}; homepage -> ${redirectOf("homepage")}; renamed1 -> ${redirectOf("renamed1")}`;
    });
} finally {
    // The name the chain started under cannot be given back: a name set
    // by setNetworkName needs 8 characters, and "network" has 7. So this
    // script leaves its chain renamed. Run it on a chain that is thrown
    // away afterwards.
    const out = rename("network");
    console.log(out.startsWith("FAILED") ? "left renamed: the chain's first name cannot be set again (" + out.slice(0, 140) + ")" : "restored: " + out);
}
await done(`account: ${A}`);
