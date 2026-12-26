// THE PRODUCTION WALK, PART 2 (B): THE TERMINAL. A person who signed up by passkey in a browser (part 2 (A)) signs
// in at a terminal: clpsi, with a home of its own in which nothing is kept yet and whose vault is LOCKED, shows a
// link and a code; the person opens the link in the browser where their passkey is, names the account, types the
// code and approves with the passkey AT THE VAULT'S PAGE; the page hands the terminal the account's signing key,
// sealed for that terminal; and the terminal sends one transaction of its own, which another person's browser
// session reads from the chain.
//
// The terminal reaches the node as a person's terminal does: https, trusting the hand-off's CA, no socket.
// clpsi is `handOff.tools.clpsi` (built from the same tree as the chain's Vault package: the two speak one
// hand-off). Its home is a new directory under /tmp (a short path: a UNIX socket's is at most 104 bytes on macOS),
// NEVER ~/.clpsi; what it makes for a passphrase is kept in a file there, NEVER in a keychain.
//
// THE HOME GOES WITH THE WALK, HOWEVER THE WALK ENDS: passed (the last step removes it and says so), a step that
// failed (the library ends the process there), or told to end by whoever runs it, at a limit of theirs (SIGINT,
// SIGTERM, SIGHUP: the process then ends by its own exit, status 128 and the signal's number, so that what it started
// is ended and the home removed; a process that is KILLED outright can do neither). KEEP_TERMINAL_HOME=1 leaves the
// home to be looked at, and the walk says where it is. Checked without a chain: ./production-walk-terminal.selftest.mjs.
//
// THE TERMINAL AND THE BROWSER MAY BE ON TWO MACHINES. The browser hands the key to a port on its own machine
// (127.0.0.1) where the terminal listens. CLPSI_SIGNIN_PORT, when set, is passed to clpsi and fixes that port;
// with that port forwarded from the browser's machine to the terminal's, the walk holds with clpsi on one and the
// browser on the other (shown 2026-12-14: clpsi on Linux, the browser on a Mac, 18 passed).
// CLPSI_SIGNIN_TIMEOUT_S, when set, is passed too: how long the terminal waits for the hand-off.
//
//   const { people, accounts, ... } = await personWalk(handOff);
//   await terminalWalk(handOff, { person: people[0], name: accounts[0], other: people[1], otherName: accounts[1], lib });
import { execFile, execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

export const terminalWalk = async (handOff, { person, name, other, otherName, lib, plant }) => {
    const { network, tools, chain } = handOff;
    const { step, check, frameOf, root, HOME, T } = lib;
    if (!tools?.clpsi || !fs.existsSync(tools.clpsi)) throw new Error(`the hand-off names no terminal client (tools.clpsi = ${JSON.stringify(tools?.clpsi)})`);
    const home = fs.mkdtempSync("/tmp/pw-");
    const keep = process.env.KEEP_TERMINAL_HOME === "1";
    /** The terminal's home is removed: the directory this walk made, a directory of its own right under /tmp, and nothing else (not a link, not another path). */
    const removeHome = () => {
        if (keep || path.dirname(home) !== "/tmp" || !path.basename(home).startsWith("pw-")) return;
        if (fs.lstatSync(home, { throwIfNoEntry: false })?.isDirectory()) fs.rmSync(home, { recursive: true, force: true });
    };
    check(!home.startsWith(os.homedir()), "the terminal's home is under the person's own");
    const env = {
        PATH: process.env.PATH,
        HOME: home, // (so that nothing of the terminal's is looked for, or put, in the home of whoever runs the walk)
        CLPSI_HOME: home,
        CLPSI_NO_BROWSER: "1",
        CLPSI_PASSPHRASE_STORE: "file",
        CLPSI_LOG: path.join(home, "dev.log"),
        CLPSI_SIGNIN_LINK_FILE: path.join(home, "link.txt"),
    };
    // (Where the terminal waits for the browser's hand-off, and for how long: the walker's to say, see above.)
    for (const k of ["CLPSI_SIGNIN_PORT", "CLPSI_SIGNIN_TIMEOUT_S"]) if (process.env[k]) env[k] = process.env[k];
    const node = ["-a", `https://${network.host}:${network.httpsPort}`, "--ca", path.dirname(network.caCert)];
    /** One command of the terminal client: `{ code, out, err }`. `input`: its standard input. */
    const clpsi = (args, input) =>
        new Promise((resolve) => {
            const child = execFile(state.clpsi ?? tools.clpsi, [...node, ...args], { env, timeout: 120000 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, out: String(out), err: String(err) }));
            child.stdin.end(input ?? "");
        });
    const words = (text) => text.replace(/\s+/g, " ").trim();
    let signIn;
    const state = { home, env, node, person, other };
    // However the walk ends, the terminal's own processes end with it (a step that fails ends the walk there), AND
    // THEN ITS HOME IS REMOVED: the processes first, which keep their sockets and files in it.
    process.on("exit", () => {
        signIn?.child.kill();
        for (const which of ["broker", "vault"]) try { execFileSync(tools.clpsi, [...node, which, "stop"], { env, timeout: 15000, stdio: "ignore" }); } catch {}
        removeHome();
        if (keep) console.log(`the terminal's home is left (KEEP_TERMINAL_HOME=1): ${home}`);
    });
    // (Told to end by whoever runs the walk: the process ends by its own exit, and the lines above are run.)
    for (const [signal, status] of [["SIGHUP", 129], ["SIGINT", 130], ["SIGTERM", 143]]) process.once(signal, () => process.exit(status)); // prettier-ignore
    await plant?.(state);

    let screen = "";
    /** The terminal's sign-in screen, up to where it waits for the browser; `then`: what it is to show after the browser's answer. */
    const screenUp = async (then) => {
        try { fs.unlinkSync(env.CLPSI_SIGNIN_LINK_FILE); } catch {}
        const keys = `until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:Which_account text:${name} Enter until:Type_it_there dump until:${then} dump`;
        const child = spawn(tools.clpsi, [...node, "open", "--headless", "--size", "120x34", "--keys", keys], { env, stdio: ["ignore", "pipe", "pipe"] });
        signIn = { child, out: "", err: "", done: new Promise((resolve) => child.on("exit", (code) => resolve(code))) };
        child.stdout.on("data", (d) => (signIn.out += d));
        child.stderr.on("data", (d) => (signIn.err += d));
        const end = Date.now() + 60000;
        while (!(signIn.out.includes("----\n") && fs.existsSync(env.CLPSI_SIGNIN_LINK_FILE) && fs.readFileSync(env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n").length >= 2)) {
            if (Date.now() > end) throw new Error(`the terminal did not come to its sign-in screen: ${words(signIn.out + signIn.err).slice(-300)}`);
            await new Promise((r) => setTimeout(r, 200));
        }
        screen = signIn.out.split("----\n")[0];
        [state.link, state.code] = fs.readFileSync(env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n");
        const at = new URL(state.link);
        check(at.protocol === "https:" && at.host.endsWith(`.${root}`) && at.pathname === "/cli-login.html", `the link is to ${at.origin}${at.pathname}`);
        check(/^[A-Z0-9]{4}(-[A-Z0-9]{4}){2}$/.test(state.code), `the code is "${state.code}"`);
        check(screen.includes(state.code) && words(screen).includes(`code for ${name}`), "the screen does not show the code for the account");
        check(words(screen).includes("Waiting for your browser"), "the screen does not wait for the browser");
        return `${at.origin}${at.pathname}#… and ${state.code.replace(/[A-Z0-9]/g, "X")}`;
    };
    /** What the terminal showed after the browser's answer, its program ended. */
    const answered = async () => {
        const code = await Promise.race([signIn.done, new Promise((r) => setTimeout(() => r("still running"), 100000))]);
        if (code === "still running") signIn.child.kill();
        return { code, after: words(signIn.out.split("----\n").slice(1).join(" ")) };
    };

    const used = async (p) => (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials[0]?.signCount ?? 0;
    const approve = async () => {
        const { page } = person;
        const before = await used(person);
        await page.goto(state.link);
        await page.waitForSelector("#view-start:not([hidden]) #cl-name", { timeout: T });
        check(new URL(page.url()).host === `vault.${root}`, `the page that asks is at ${new URL(page.url()).host}, not the Vault's`);
        await page.fill("#cl-name", name);
        await page.fill("#cl-code", state.typed ?? state.code);
        await page.waitForSelector("#cl-approve:not([disabled])", { timeout: T });
        await page.click("#cl-approve");
        const end = Date.now() + 90000;
        let said = "";
        for (;;) {
            said = words(await page.locator("main").innerText().catch(() => ""));
            if (/signed in as|not signed in/i.test(said)) break;
            if (Date.now() > end) throw new Error(`the page did not finish: "${said.slice(0, 300)}"`);
            if (await page.locator("#act:not([hidden])").isVisible().catch(() => false)) await page.click("#act").catch(() => {});
            await page.waitForTimeout(300);
        }
        const after = await used(person);
        check(after > before, `the passkey was not presented (used ${before} times before, ${after} after): "${said.slice(0, 200)}"`);
        check(new RegExp(`signed in as ${name}`, "i").test(said), `the page says: "${said.slice(0, 300)}"`);
        return `the passkey used ${before} -> ${after} times; "${said.slice(0, 120)}"`;
    };

    await step(person, "a terminal with a home of its own: nobody is signed in, it holds no key, and its vault has no password", async () => {
        const who = await clpsi(["whoami"]);
        check(!words(who.out + who.err).includes(name), `the new terminal knows ${name}: ${words(who.out + who.err)}`);
        const keys = await clpsi(["key", "list"]);
        check(words(keys.out) === "", `the new terminal's vault has keys: ${words(keys.out + keys.err).slice(0, 200)}`);
        const vault = await clpsi(["vault", "status"]);
        check(/no password yet|no vault process runs/.test(vault.out + vault.err), `the new terminal's vault: ${words(vault.out + vault.err)}`);
        return home;
    });

    await step(person, `A VAULT WITH NO PASSWORD REFUSES THE HAND-OFF: ${name} approves with the passkey at the Vault's page, and the terminal takes nothing in and says why`, async () => {
        await screenUp("no_password_yet");
        const touched = await approve();
        const { code, after } = await answered();
        check(after.includes("the vault has no password yet") && !after.includes("were taken in"), `the terminal after the browser's answer (it ended with ${code}): ${after.slice(-400)}`);
        const keys = await clpsi(["key", "list"]);
        check(words(keys.out) === "", `a vault with no password has keys: ${words(keys.out + keys.err).slice(0, 200)}`);
        const who = await clpsi(["whoami"]);
        check(!words(who.out).includes(`${name} on`), `whoami: ${words(who.out + who.err)}`);
        return `${touched}; the terminal: "the vault has no password yet"; it holds no key`;
    });

    await step(person, "the vault is given a password and LOCKED", async () => {
        const password = `walk ${Math.random().toString(36).slice(2)} ${Math.random().toString(36).slice(2)}`;
        state.password = password; // (kept in this process only; the terminal keeps it nowhere)
        const set = await clpsi(["vault", "unlock", "--password-stdin"], password + "\n");
        check(set.code === 0, `the vault's password could not be chosen: ${words(set.out + set.err).slice(-300)}`);
        const locked = await clpsi(["vault", "lock"]);
        check(locked.code === 0, `the vault did not lock: ${words(locked.out + locked.err).slice(-300)}`);
        const vault = await clpsi(["vault", "status"]);
        check(/^locked\b/m.test(vault.out), `the terminal's vault: ${words(vault.out + vault.err)}`);
        return `${home}: ${words(vault.out).slice(0, 160)}`;
    });

    await step(person, `the terminal's sign-in screen shows a link to the network's own cli-login page and a NEW code for ${name}, and waits`, async () => {
        const before = state.code;
        const shown = await screenUp("taken_in");
        check(state.code !== before, "the second sign-in shows the first one's code");
        return shown;
    });

    await step(person, `${name} opens the link in the browser where the passkey is: the Vault's page asks which account and the terminal's code, and approves WITH THE PASSKEY; the page says to look at the terminal`, approve);

    const headless = async (keys) => {
        const r = await clpsi(["open", "--headless", "--size", "120x34", "--keys", keys]);
        return words(r.out + " " + r.err);
    };
    await step(person, `the LOCKED vault took ${name}'s keys in, and the terminal does NOT act as ${name}: nobody is signed in, and it signs nothing`, async () => {
        const { code, after } = await answered();
        check(after.includes(`The keys of ${name} were taken in, and this terminal does NOT act as ${name} yet: its vault is locked.`), `the terminal after the browser's answer (it ended with ${code}): ${words(signIn.err).slice(-300)} | ${after.slice(-500)}`);
        const vault = await clpsi(["vault", "status"]);
        check(/^locked \(1 taken in while locked\)/m.test(vault.out), `the terminal's vault after the sign-in: ${words(vault.out + vault.err)}`);
        const who = await clpsi(["whoami"]);
        check(!words(who.out).includes(`${name} on`), `whoami, the vault locked: ${words(who.out + who.err)}`);
        const refused = await clpsi(["call", "tokens", "send", JSON.stringify({ token: chain.tokenId, to: otherName, amount: "1", memo: "from a locked vault", require_ack: false }), "--yes"]);
        check(refused.code !== 0, `a send with the vault locked and nobody signed in: exit ${refused.code}: ${words(refused.out + refused.err).slice(-300)}`);
        return `${words(vault.out).slice(0, 120)}; a send: "${words(refused.err).slice(-120)}"`;
    });

    await step(person, `${name} unlocks the vault with its password (a wrong one does not), chooses the account at the terminal, and the terminal is signed in as ${name}`, async () => {
        const wrong = await clpsi(["vault", "unlock", "--password-stdin"], "not the password at all\n");
        check(wrong.code !== 0, "the vault opened to a password that is not its own");
        const opened = await clpsi(["vault", "unlock", "--password-stdin"], state.password + "\n");
        check(opened.code === 0, `the vault did not unlock: ${words(opened.out + opened.err).slice(-300)}`);
        const now = await clpsi(["vault", "status"]);
        check(/^unlocked\b/m.test(now.out), `the vault after its password: ${words(now.out + now.err)}`);
        const chosen = await headless("until:Create_an_account Enter until:its_key_is_in_this_terminal Down Enter wait:6000 dump");
        const who = await clpsi(["whoami"]);
        check(words(who.out).includes(`${name} on`), `whoami: ${words(who.out + who.err)} | the screen: ${chosen.slice(-500)}`);
        const keys = await clpsi(["key", "list"]);
        check(keys.out.split(/\s+/).includes(name), `the vault's keys: ${words(keys.out + keys.err)}`);
        return words(who.out);
    });

    const memo = `from the terminal ${Math.random().toString(36).slice(2, 8)}`;
    await step(person, `ONE TRANSACTION FROM THE TERMINAL: ${name} sends ${otherName} 1 of the network's token, signed with the key that was handed over; ${otherName}'s browser session reads it from the chain`, async () => {
        const heldBefore = async () => {
            await other.page.goto(`${HOME}/@tokens/`);
            const end = Date.now() + 60000;
            for (;;) {
                const frame = frameOf(other.page, "tokens");
                const row = frame?.locator(`main [data-testid="token-row"][data-token="${chain.tokenId}"]`);
                if (row && (await row.isVisible().catch(() => false))) {
                    // (The wallet's row shows one short number and carries an amount in full only where it is not
                    // zero, gofractally/psibase#2848: a row drawn with no `data-held-for-you` says that none is held.)
                    const held = row.locator('[data-testid="token-total"][data-held-for-you]');
                    if ((await held.count().catch(() => 1)) === 0) return { frame, held: 0 };
                    const figure = /([\d,]+\.\d{4})/.exec((await held.getAttribute("data-held-for-you").catch(() => "")) ?? "")?.[1];
                    if (figure) return { frame, held: Number(figure.replace(/,/g, "")) };
                }
                if (Date.now() > end) throw new Error(`${otherName}'s wallet did not come up`);
                await other.page.waitForTimeout(300);
            }
        };
        const before = (await heldBefore()).held;
        const sent = await clpsi(["call", "tokens", "send", JSON.stringify({ token: chain.tokenId, to: otherName, amount: "1", memo, require_ack: false }), "--yes"]);
        check(sent.code === 0, `the terminal's send failed: ${words(sent.err).slice(-400)}`);
        const receipt = JSON.parse(sent.out);
        check(/^[0-9a-f]{64}$/i.test(receipt.transaction ?? ""), `the terminal's receipt: ${words(sent.out).slice(0, 200)}`);
        const end = Date.now() + T;
        let now;
        for (;;) {
            now = await heldBefore();
            if (now.held === before + 1 || Date.now() > end) break;
        }
        check(now.held === before + 1, `${otherName} was held ${before} and is held ${now.held}`);
        await now.frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Activity", exact: true }).click();
        await now.frame.locator("main").getByText(memo, { exact: false }).first().waitFor({ timeout: T });
        return `transaction ${receipt.transaction.slice(0, 16)}…; ${otherName} is held ${before} -> ${now.held}`;
    });

    await step(person, "the terminal's processes are ended, and its home is removed", async () => {
        await clpsi(["broker", "stop"]);
        await clpsi(["vault", "stop"]);
        removeHome();
        check(keep || !fs.existsSync(home), `the terminal's home is still there: ${home}`);
        return keep ? `${home} is left (KEEP_TERMINAL_HOME=1)` : `${home} is gone`;
    });
    return state;
};
