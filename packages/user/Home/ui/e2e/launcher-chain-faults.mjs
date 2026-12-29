// launcher-chain-faults.mjs: FAULTS PLANTED IN HOW HOME USES ITS HOME SCREEN ON A CHAIN (src/main.ts: the account's
// apps as its own list says them, the App Store's icon, Remove, and the layout as one of the account's settings), each
// built, put on a chain and walked by launcher.mjs, which must turn red. What the launcher itself does with a hand is
// launcher-faults.mjs (the dummy hooks, no chain); what its layouts are is src/launcher.faults.mjs.
//
// THE ACCOUNT'S APPS ARE ITS OWN LIST NOW (one of its settings: src/grid.ts), no longer what the store says. The
// faults below that were planted in the lines that took the store's answer are planted in the lines that take the
// list: each stands once in the sources. NOT RUN SINCE: launcher.mjs has not been walked on a chain with the list
// as the account's own, and is to be (and turned where it leans on what the store said) before these say anything.
//
// A fault is one change of the sources that leaves every name and signature as it is and that the package's own
// build takes (it is type-checked and linted like any change). It is planted in A CHECKOUT THAT IS NOT THIS ONE (the
// tree the chain's packages are built from), and that file is put back as it was: after each fault, and when this
// script is stopped.
//
//   FAULT_TREE=<that checkout's packages/user/Home/ui>
//   FAULT_PUT=<a command: Home is built from that checkout and put on the chain in place of the one there>
//   FAULT_WALK=<a command: launcher.mjs is run on that chain, Chromium, 1280x900, and what it printed is printed;
//               it is handed LAUNCHER_ONLY and WALK_STOP in its environment>
//       node launcher-chain-faults.mjs [part of a fault's name]
//
// `own`: the walk skips the steps it shares with the dummy page (LAUNCHER_ONLY=own: launcher.mjs says what is left),
// which the fault does not touch. The others are walked whole and stop at the first check that fails (WALK_STOP=1).
// AT THE END Home is built once more with nothing planted and put on the chain.
//
// A BUILD THAT FAILED IS NEVER TAKEN AS BUILT: FAULT_PUT is run by the build step of every fault run here
// (fault-build.mjs). Ended with anything but 0, ended by a signal, not started, WHETHER OR NOT IT SAID ANYTHING: the
// fault is said by name (NOT BUILT, and how the command ended), nothing is walked for it, and the run ends with 1.
// WHAT IS ON THE CHAIN is not looked at here: that the walk walks what this fault's command put there rests on that
// command's own exit. Held by mock-faults.selftest.mjs (FAULT_STAND_INS, below).
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

import { buildStep, standIns } from "./fault-build.mjs";

// (FAULT_STAND_INS: for mock-faults.selftest.mjs and nobody else. A folder whose faults.json is the faults. A run that
// is handed one SAYS SO IN ITS FIRST LINE: asked here, before anything is printed.)
const STAND = standIns();
const tree = process.env.FAULT_TREE;
const lacking = ["FAULT_TREE", "FAULT_PUT", "FAULT_WALK"].filter((name) => !process.env[name]);
if (lacking.length || !existsSync(path.join(tree, "src", "main.ts"))) {
    console.error(lacking.length ? `not started: not set: ${lacking.join(", ")} (see the top of this file)` : `not started: ${tree} is not Home's ui folder`);
    process.exit(2);
}
const only = process.argv[2];
const MAIN = "src/main.ts", TSX = "src/launcher.tsx";

/** `find` stands exactly once in `file`; `more`: further places of the same fault. `own`: see above. */
const OWN = [
    // ---- what is shown: the account's apps as its own list says them, now ----
    // (NOT AMONG THESE: where the App Store's icon stands when the account's list does not name it. When the store
    // said the account's apps it added itself for every new account, no walk came there, and a fault planted in
    // that branch, the icon put first, left the walk green. Not looked at again since the list is the account's.)
    { name: "the icons stand in another order than the account's list says", own: true, file: MAIN, find: "apps: seeded([...apps, ...(store && !inDock(STORE_APP) ? [store] : [])].map(pictured), settings?.get()),", put: "apps: seeded([...apps, ...(store && !inDock(STORE_APP) ? [store] : [])].map(pictured).reverse(), settings?.get())," },
    {
        name: "the home screen shows the apps the list first held, whatever it holds later",
        own: true,
        file: MAIN,
        find: "apps: seeded([...apps, ...(store && !inDock(STORE_APP) ? [store] : [])].map(pictured), settings?.get()),",
        put: 'apps: seeded([...((document.body.dataset.had ||= String(apps.length || "")), apps.slice(0, Number(document.body.dataset.had) || apps.length)), ...(store && !inDock(STORE_APP) ? [store] : [])].map(pictured), settings?.get()),',
    },
    { name: "the App Store's icon opens the store's own page in the frame", file: MAIN, find: "            closePanel();\n            if (app === STORE_APP) {", put: "            closePanel();\n            if (app === STORE_APP && storeUp) {" },
    { name: `"Remove" takes the icon away and the account's list is not changed`, file: MAIN, find: "    putSettings(removed(settingsNow(), list.names(), app));\n    return true;", put: "    void removed(settingsNow(), list.names(), app);\n    return true;" },
    // (ONE THING says "Remove" cannot be asked for with no network: the page's own host is not connected, `link.down`,
    // handed to the one rule of what is offered, src/grid.ts `mayChange`.)
    { name: `"Remove" is offered with no network`, own: true, file: MAIN, find: "mayChange({ down: link.down,", put: "mayChange({ down: false," },
    // (The store's row goes by that rule too, and by the store's own host: both are planted.)
    {
        name: `the store's list offers "Add" with no network`,
        own: true,
        file: MAIN,
        find: "              link.dark(STORE_APP) || !mayAddRemove()\n              ? []",
        put: "              (link.dark(STORE_APP) && mine) || !mayAddRemove()\n              ? []",
        more: [{ find: "mayChange({ down: link.down,", put: "mayChange({ down: false," }],
    },
    // ---- what is kept, and when ----
    { name: "the layout handed back is not put in the account's settings", own: true, file: MAIN, find: "            putSettings(arranged(layout));", put: '            console.warn("home: not kept", layout.pages.length);' },
    { name: "every drop is handed to be kept", own: true, file: TSX, find: "        land(f, air.key, made.into ?? null);", put: "        land(f, air.key, made.into ?? null);\n        dirty = false;\n        props.onKeep(layout());" },
    { name: "ending edit mode keeps nothing", own: true, file: TSX, find: `        set({ mode: "normal", ask: null });\n        keep();`, put: `        set({ mode: "normal", ask: null });` },
    { name: "the settings file is written twice", own: true, file: MAIN, find: "                    const wrote = await hooks.writeSettings(bytes);", put: "                    await hooks.writeSettings(bytes);\n                    const wrote = await hooks.writeSettings(bytes);" },
    {
        name: "what is written is what was sealed first: the file does not change",
        own: true,
        file: MAIN,
        find: '                    return fromHex(await carrying().seal("seal", SETTINGS_NAME, toHex(plain), as));',
        put: '                    return (sealedOnce ??= fromHex(await carrying().seal("seal", SETTINGS_NAME, toHex(plain), as)));',
        more: [{ find: "    const inRole = rolePath.length > 0;\n    const key = settingsStoreFor(who, rolePath);", put: "    const inRole = rolePath.length > 0;\n    let sealedOnce: Uint8Array | undefined;\n    const key = settingsStoreFor(who, rolePath);" }],
    },
    {
        name: "the end of edit mode asks the passkey",
        own: true,
        file: MAIN,
        find: "            putSettings(arranged(layout));",
        put: '            putSettings(arranged(layout));\n            void navigator.credentials.get({ publicKey: { challenge: new Uint8Array(32), rpId: location.hostname.split(".").slice(1).join(".") } }).catch(() => undefined);',
    },
    { name: "with no network the layout is not kept on the device", own: true, file: MAIN, find: "            launcherKept += 1;\n            putSettings(arranged(layout));", put: "            launcherKept += 1;\n            if (link.dark(STORE_APP)) return;\n            putSettings(arranged(layout));" },
    {
        name: "a write that was not made is tried again at once",
        own: true,
        file: MAIN,
        find: '                    const wrote = await hooks.writeSettings(bytes);\n                    if (wrote.state !== "applied") throw',
        put: '                    let wrote = await hooks.writeSettings(bytes);\n                    if (wrote.state !== "applied") wrote = await hooks.writeSettings(bytes);\n                    if (wrote.state !== "applied") throw',
    },
    { name: "what is unwritten is written as soon as the network is back, with no end of edit mode", own: true, file: MAIN, find: "const drawLauncher = () => {\n", put: "const drawLauncher = () => {\n    if (settings?.unwritten && !link.dark(STORE_APP)) syncSettings();\n" },
    {
        name: "after a write that was not made, none is tried again",
        own: true,
        file: MAIN,
        find: "                    carrying();\n                    const wrote = await hooks.writeSettings(bytes);",
        put: '                    carrying();\n                    if (stuck) throw new Error("not tried");\n                    const wrote = await hooks.writeSettings(bytes);',
        more: [
            { find: "    const inRole = rolePath.length > 0;\n    const key = settingsStoreFor(who, rolePath);", put: "    const inRole = rolePath.length > 0;\n    let stuck = false;\n    const key = settingsStoreFor(who, rolePath);" },
            { find: "                    // the change, the panel says where the settings are kept now, and nobody is asked anything.\n                    notWritten();", put: "                    // the change, the panel says where the settings are kept now, and nobody is asked anything.\n                    stuck = true;\n                    notWritten();" },
        ],
    },
    { name: "the kept layout is not what a page starts from", own: true, file: MAIN, find: "        kept: settings?.get().launcher,", put: "        kept: undefined," },
    { name: "the layout another device kept is not taken here", own: true, file: TSX, find: "                    if (!dirty && next.kept) set({ base: next.kept });", put: "                    void dirty;" },
    // ---- an app that comes by itself ----
    {
        name: "the page is loaded again when an app comes",
        own: true,
        file: MAIN,
        find: "const listSaid = () => {\n    takeList();",
        put: "const listSaid = () => {\n    const had = listRead() ? apps.length : -1;\n    takeList();\n    if (had >= 12 && apps.length > had) return location.reload();",
    },
    { name: "an app that comes is handed to be kept", own: true, file: TSX, find: "                const now = layout();\n                // (What was in the air", put: "                const now = layout();\n                if (was.apps.length < next.apps.length) next.onKeep(now);\n                // (What was in the air" },
    { name: "the store's list is asked for again whenever the account's list is said", own: true, file: MAIN, find: "const listSaid = () => {\n    takeList();", put: "const listSaid = () => {\n    takeList();\n    if (listRead()) readStore();" },
    // ---- whose it is ----
    { name: "signed out, the icons of the account stay in the page", own: true, file: MAIN, find: "        storeUp = false;\n        return launcher.clear();", put: "        storeUp = false;\n        return;" },
    // (The device's copies are filed by network and reached through the dock's door, `kept.local`: src/by-network.ts.
    // The two faults below are planted through it; the third reads the browser's store itself, past the door, which
    // the package's lint refuses anywhere else: its line says so.)
    { name: "signing out removes the device's copy of the settings", own: true, file: MAIN, find: "            return void account.signOut();", put: '            kept.local.removeItem(settingsStoreFor(who ?? "", rolePath));\n            return void account.signOut();' },
    { name: "the device keeps one copy of the settings for every account", own: true, file: MAIN, find: "    const copy = settingsCopy(kept.local, who, rolePath);", put: '    const copy = settingsCopy(kept.local, "everybody", rolePath);' },
    {
        name: "an account with no copy on this device starts from a copy another account left here",
        own: true,
        file: MAIN,
        find: "            read: copy.read,",
        put: '            // eslint-disable-next-line no-restricted-globals\n            read: () => copy.read() ?? localStorage.getItem(Object.keys(localStorage).find((name) => name.startsWith("home.settings.")) ?? ""),',
    },
];

const FAULTS = STAND ? JSON.parse(readFileSync(path.join(STAND, "faults.json"), "utf8")) : OWN;
// (Several parts of names: "a|b".)
const chosen = only ? FAULTS.filter((fault) => only.split("|").some((part) => fault.name.includes(part))) : FAULTS;
if (!chosen.length) {
    console.error(`no fault is called "${only}"`);
    process.exit(2);
}

/** What is planted now: each file's own text, to be put back. */
let planted = [];
const putBack = () => {
    for (const [file, text] of planted) writeFileSync(file, text);
    planted = [];
};
/** The build that is running now, if one is. */
const running = new Set();
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
    process.on(signal, () => {
        for (const child of running) child.kill("SIGKILL");
        putBack();
        process.exit(130);
    });

const run = (command, env = {}) => spawnSync("bash", ["-c", command], { encoding: "utf8", env: { ...process.env, ...env }, maxBuffer: 64 * 1024 * 1024 });
/** Home built and put on the chain, by THE BUILD STEP (fault-build.mjs). Null: done; else why it is not taken as built. */
const put = () => buildStep({ command: "bash", argv: ["-c", process.env.FAULT_PUT], running });
const walk = (fault) => {
    const ran = run(process.env.FAULT_WALK, { LAUNCHER_ONLY: fault?.own === false ? "" : fault?.own || !fault ? "own" : "", WALK_STOP: fault && !fault.own ? "1" : "" });
    const lines = `${ran.stdout}`.split("\n");
    return { ok: lines.filter((line) => line.startsWith("ok  ")).length, red: lines.filter((line) => line.startsWith("FAIL ")).map((line) => line.slice(5, 420)), ended: lines.some((line) => / \d+ ok, \d+ FAIL; /.test(line)), tail: lines.slice(-4).join(" | ").slice(0, 400) };
};

let wrong = 0;
try {
    // ---- every fault can be planted (before anything is built) ----
    for (const fault of chosen) {
        for (const edit of [fault, ...(fault.more ?? [])]) {
            const times = readFileSync(path.join(tree, fault.file), "utf8").split(edit.find).length - 1;
            if (times !== 1) throw new Error(`"${fault.name}" cannot be planted: a line of it stands ${times} times in ${fault.file}: ${edit.find.slice(0, 80)}`);
        }
    }
    // ---- no fault planted: the walk is green ----
    let failed = await put();
    if (failed !== null) throw new Error(`Home could not be built and put on the chain with nothing planted: ${failed}`);
    const whole = walk();
    console.log(whole.red.length || !whole.ended ? `no fault planted: NOT GREEN\n   ${whole.red.join("\n   ") || whole.tail}` : `no fault planted: every check green (${whole.ok}; the walk's own steps)`);
    if (whole.red.length || !whole.ended) throw new Error("the walk is not green with no fault planted: nothing below would say anything");
    for (const fault of chosen) {
        const file = path.join(tree, fault.file);
        const text = readFileSync(file, "utf8");
        planted = [[file, text]];
        let next = text;
        for (const edit of [fault, ...(fault.more ?? [])]) next = next.replace(edit.find, () => edit.put);
        writeFileSync(file, next);
        try {
            failed = await put();
            if (failed !== null) {
                wrong++;
                console.log(`NOT BUILT     ${fault.name}: ${failed}`);
                continue;
            }
            const got = walk(fault);
            if (!got.red.length) {
                wrong++;
                console.log(`GREEN         ${fault.name}${got.ended ? "" : ` (the walk did not come to its end: ${got.tail})`}`);
                continue;
            }
            console.log(`RED           ${fault.name}\n   ${got.red.join("\n   ")}`);
        } finally {
            putBack();
        }
    }
    console.log(wrong ? `\n${wrong} of ${chosen.length} faults were NOT seen by the walk` : `\nevery planted fault turned the walk red (${chosen.length})`);
} catch (error) {
    wrong++;
    console.log(`\nFAIL ${String(error?.message ?? error)}`);
} finally {
    putBack();
    // ---- as it was: Home with nothing planted is on the chain again ----
    const failed = await put();
    console.log(failed !== null ? `HOME WITH NOTHING PLANTED COULD NOT BE PUT BACK ON THE CHAIN: ${failed}` : "Home with nothing planted is on the chain again");
    if (failed !== null) wrong++;
}
process.exit(wrong ? 1 : 0);
