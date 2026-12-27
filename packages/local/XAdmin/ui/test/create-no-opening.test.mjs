// A CREATE HAS NO OPENING STEP AND ASKS THE SIGN-UP SERVICE NOTHING (gofractally/psibase#3474).
//
// THE FAULT: "the opening" was the boot's own last step. After every package, as the producer's
// account, the boot made a sign-up account on a key of the node's and paid it, and a miner's pot,
// in the token one of its packages made (Genesis; the pot only with Mining). Neither package is in
// this tree and no package of it makes a token, but the page still carried all of it: every Create
// asked the node's sign-up service how it is set, wrote its setting, asked for its key, and handed
// the builder a place for an opening (an opening itself where a set named Genesis); the summary had
// three amounts to type; and after the last transaction the page asked the sign-up service again
// and again whether the account was there.
//
// WHAT IS RUN: the page's own way from a template to the boot's packages
// (src/hooks/use-templated-packages.ts, src/lib/chain-packages.ts), its own preparation
// (src/lib/boot-chain.ts, `prepareBoot`), and the run after it (src/lib/boot-setup.ts,
// src/lib/boot-run.ts), with stand-ins for the node, for the wasm's resolver and for the worker
// that builds. The worker's stand-in answers as the boot library does: a step "Opening the network"
// where it is handed an opening, and only there (rust/psibase/src/boot.rs).
//
// WHAT IS READ INSTEAD OF RUN: the page's component (src/pages/create-page.tsx) and the summary it
// draws cannot be loaded here (they are drawn by the browser's libraries), so what the component
// gives the set-up and what the summary draws are held by their sources, in the last two tests.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { register } from "node:module";
import test from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");

// (The files name their neighbours as the bundler finds them; what reaches for the node, the wasm
// or the worker is a stand-in of this file's.)
register(
    `data:text/javascript,${encodeURIComponent(`
        const src = new URL("../src/", ${JSON.stringify(import.meta.url)}).href;
        const stand = (source) => ({ url: "data:text/javascript," + encodeURIComponent(source), shortCircuit: true });
        const STAND_INS = {
            "@/types": "export const PackageInfo = undefined, PackageMeta = undefined, PackageRef = undefined;",
            "@shared/lib/query-client": "export const queryClient = { invalidateQueries() {} };",
            "@psibase/common-lib": "export const siblingUrl = (base, service, path) => 'https://' + service + '.node.example' + (path ?? '');",
            "@/lib/get-required-packages": "export const getRequiredPackages = (index, names) => globalThis.createStandIns.resolve(index, names);",
            "./admin-fetch": "export const adminFetch = (url, init) => globalThis.createStandIns.otherHost(url, init);",
            "./chain-endpoints": "export const chain = new Proxy({}, { get: (_, name) => (...given) => globalThis.createStandIns.chain[name](...given) });",
            "./boot-worker": "export {};",
        };
        export async function resolve(specifier, context, next) {
            if (!(context.parentURL ?? "").startsWith(src)) return next(specifier, context);
            if (specifier in STAND_INS) return stand(STAND_INS[specifier]);
            if (specifier.startsWith("@/")) return next(src + specifier.slice(2) + ".ts", context);
            const near = specifier.startsWith("./") || specifier.startsWith("../");
            if (near && !/[.](ts|mjs|js|json)$/.test(specifier)) return next(specifier + ".ts", context);
            return next(specifier, context);
        }
    `)}`,
);

const KEY = "-----BEGIN PUBLIC KEY-----\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE\n-----END PUBLIC KEY-----\n";
const named = (bytes) => new TextDecoder().decode(bytes);
const json = (body) => new Response(JSON.stringify(body), { status: 200, headers: { "Content-Type": "application/json" } });

/** One node, one Create: every request the page makes is written down as "METHOD host/path". */
const node = () => {
    const asked = [];
    const requests = [];
    let pushed = 0;
    let of = 0;
    // (The sign-up service's settings as a new node has them: its account is `signup`, the gift
    // 100.)
    let signup = { open: false, inviter: "signup", gift: "100", max_per_day: 100, dev_provider: false, providers: [] };
    const standIns = {
        // The wasm's resolver: what is named, and all it depends on.
        resolve: (index, names) => {
            const found = new Map();
            const add = (name) => {
                const pack = index.find((each) => each.name === name);
                assert.ok(pack, `${name}: in the index`);
                if (found.has(name)) return;
                found.set(name, pack);
                pack.depends.forEach((each) => add(each.name));
            };
            names.forEach(add);
            return [...found.values()];
        },
        // x-admin's own host.
        chain: {
            extendConfig: async () => void asked.push("PUT x-admin/config"),
            getPackages: async (files, each) => {
                asked.push("GET x-admin/packages");
                return files.map((file) => (each(), new TextEncoder().encode(file).buffer));
            },
            pushArrayBufferBoot: async () => (asked.push("POST x-admin/boot"), (pushed += 1), { actionTraces: [] }),
            pushArrayBufferTransactionToBlock: async () => (asked.push("POST transact/push"), (pushed += 1), { actionTraces: [] }),
            bootState: async () => ({ chain: pushed > 0, finished: pushed === of, left: of - pushed }),
        },
        // Every other host of the node (src/lib/admin-fetch.ts): here only the sign-up service's
        // would be asked.
        otherHost: async (url, init = {}) => {
            const at = new URL(url);
            const method = init.method ?? "GET";
            asked.push(`${method} ${at.host.split(".")[0]}${at.pathname}`);
            if (at.pathname === "/config" && method === "PUT") return (signup = JSON.parse(init.body)), json({});
            if (at.pathname === "/config") return json(signup);
            // (Its vault has a key for the account, and the account is not on the chain: nothing
            // made it.)
            if (at.pathname === "/inviter") return json({ account: signup.inviter, key: KEY, exists: false, ready: false, made_today: 0, made_total: 0 });
            return new Response("", { status: 404 });
        },
    };
    /** The worker that builds (src/lib/boot-worker.ts), answering as the boot library does. */
    class Builder {
        constructor() {
            queueMicrotask(() => this.onmessage({ data: { ready: true } }));
        }
        postMessage(request) {
            requests.push(request);
            const names = request.packages.map((bytes) => named(bytes).replace(/[.]psi$/, ""));
            const labels = [...names.map((name) => `Installing ${name}`), "Finalizing installation", "Starting the network", ...(request.opening ? ["Opening the network"] : [])];
            // One transaction for each package, and one for the boot's own last steps together.
            const transactions = [
                ...names.map((_, i) => ({ bytes: new Uint8Array([i]), completed: i, started: i + 1 })),
                { bytes: new Uint8Array([255]), completed: names.length, started: labels.length },
            ];
            of = 1 + transactions.length;
            queueMicrotask(() => this.onmessage({ data: { prepared: names.length, of: names.length } }));
            queueMicrotask(() => this.onmessage({ data: { ok: true, boot: new Uint8Array([100]), transactions, labels } }));
        }
        terminate() {}
    }
    return { asked, requests, standIns, Builder };
};

// THE THREE SETS CREATE OFFERS, as this tree builds them: the packages each names in its rule.
const cmake = read("../../../../../CMakeLists.txt");
const members = (set) => {
    const rule = new RegExp(`\\n    NAME ${set}\\n[\\s\\S]*?\\n    PACKAGE_DEPENDS ([\\s\\S]*?)\\n\\)`).exec(cmake);
    assert.ok(rule, `${set}: its rule in CMakeLists.txt`);
    return rule[1].split(/\s+/).filter(Boolean);
};
const SETS = ["DevDefault", "ProdDefault", "PrivDefault"];
const entry = (name, depends = []) => ({
    name,
    version: "0.29.0",
    description: "",
    depends: depends.map((each) => ({ name: each, version: "^0.29.0" })),
    accounts: [],
    file: `${name}.psi`,
    sha256: "",
    ipfs: "",
    scope: "network",
});
/** The node's index: the three sets and their packages. `more`: what every set names besides. */
const indexWith = (more = []) => {
    const sets = SETS.map((set) => entry(set, [...members(set), ...more]));
    const names = new Set(sets.flatMap((set) => set.depends.map((each) => each.name)));
    // (And one of the node's own services, which no boot is of.)
    return [...sets, ...[...names].map((name) => entry(name)), { ...entry("XAdmin"), scope: "local" }];
};

/** A Create of `template` on a node with `index`, from the template's choice to the set-up's end. */
const create = async (template, index) => {
    const world = node();
    globalThis.createStandIns = world.standIns;
    globalThis.Worker = world.Builder;
    // (The page's waits are bounded by timers of up to a quarter of an hour: none of them holds
    // this run open.)
    const realTimeout = globalThis.setTimeout;
    globalThis.setTimeout = (...given) => {
        const timer = realTimeout(...given);
        timer.unref?.();
        return timer;
    };
    let setup;
    try {
        const { bootTemplates, getDefaultSelectedPackages } = await import("../src/hooks/use-templated-packages.ts");
        const { bootPackageList, chainPackages } = await import("../src/lib/chain-packages.ts");
        const { getId } = await import("../src/lib/get-id.ts");
        const { bootSender, prepareBoot } = await import("../src/lib/boot-chain.ts");
        const { bootRun } = await import("../src/lib/boot-run.ts");
        const { setupRun } = await import("../src/lib/boot-setup.ts");
        assert.ok(bootTemplates.includes(template), template);

        // As the page does it (src/pages/create-page.tsx): the template's set is the selection, and
        // the boot is of the selection and what it depends on.
        const selection = getDefaultSelectedPackages(template, chainPackages(index));
        const packages = bootPackageList(index, selection.map(getId), world.standIns.resolve);
        let last;
        setup = setupRun({
            prepare: (onProgress) => prepareBoot({ packages, producerName: "prod", blockSigningPubKey: undefined, txSigningPubKeyPem: KEY, compression: 7, onProgress }),
            run: (plan, onBoot) => bootRun(plan, bootSender, onBoot),
            state: bootSender.state,
            onView: (view) => (last = view),
        });
        await setup.start();
        // (What a page that still had something to ask after the boot would ask next.)
        await new Promise((resolve) => realTimeout(resolve, 20));
        return { ...world, packages: packages.map((pack) => pack.name), view: last };
    } finally {
        setup?.stop();
        globalThis.setTimeout = realTimeout;
    }
};

const TEMPLATES = { dev: "DevDefault", prod: "ProdDefault", priv: "PrivDefault" };

for (const [template, set] of Object.entries(TEMPLATES)) {
    // The set as this tree builds it; and the same set on a node whose package folder holds
    // packages named Genesis and Mining and whose sets name them (what the opening was given for).
    for (const [which, more] of [
        ["as this tree builds it", []],
        ["where the node's sets also name packages called Genesis and Mining", ["Genesis", "Mining"]],
    ]) {
        test(`a Create of ${set}, ${which}: it ends with no opening step, and the sign-up service was asked nothing`, async () => {
            const made = await create(template, indexWith(more));
            assert.ok(made.packages.includes(set) && members(set).every((name) => made.packages.includes(name)), `${set}: its packages are the boot's`);
            assert.ok(!made.packages.includes("XAdmin"));

            // What happened, in one: it ended with every step done, the last of them the boot
            // library's own last; the builder was handed the producer, the packages, the two keys
            // and the compression and nothing else (so no place for an opening either); and the
            // sign-up service, during the Create and after its last transaction, was asked nothing.
            // (The faults: the step still asked for; the service's setting read, or written, for an
            // account the boot would make; its key asked for; the service asked after the boot
            // whether the account is there.)
            assert.equal(made.view.prepError, undefined);
            assert.equal(made.requests.length, 1);
            const steps = made.view.boot.steps;
            assert.deepEqual(
                {
                    ended: made.view.done,
                    statuses: [...new Set(steps.map((step) => step.status))],
                    lastStep: steps.at(-1).label,
                    handed: Object.keys(made.requests[0]).sort(),
                    askedOfOtherHosts: made.asked.filter((request) => !/ (x-admin|transact)\//.test(request)),
                    lastAsked: made.asked.at(-1),
                },
                {
                    ended: true,
                    statuses: ["done"],
                    lastStep: "Starting the network",
                    handed: ["accountKeyPem", "blockSigningKeyPem", "compression", "packages", "producer"],
                    askedOfOtherHosts: [],
                    lastAsked: "POST transact/push",
                },
            );
            assert.deepEqual(steps.map((step) => step.label).filter((label) => /open/i.test(label)), []);
        });
    }
}

test("the builder's interface has no opening", () => {
    const wit = read("../wasm/wit/world.wit");
    const boot = wit.slice(wit.indexOf("interface boot {"), wit.indexOf("interface progress {"));
    const builder = /\n {4}boot-transactions: func\(([^)]*)\)/.exec(boot);
    assert.ok(builder, "boot-transactions, in world.wit");
    // (The fault: a parameter the page must then give, or leave out, at every boot.)
    assert.deepEqual(
        builder[1].split(",").map((parameter) => parameter.split(":")[0].trim()),
        ["producer", "js-packages", "block-signing-key", "producer-account-key", "compression-level"],
    );
    assert.doesNotMatch(boot, /opening|sign-?up|\b(tokens?|pot)\b/i);
    assert.doesNotMatch(read("../src/lib/boot-worker.ts"), /opening/i);
});

test("the Create page gives the set-up nothing of its own to do after the boot; it and its summary say nothing of sign-up, a token, a gift or a pot", () => {
    const page = read("../src/pages/create-page.tsx");
    assert.equal(page.split("setupRun({").length, 2, "one set-up, in create-page.tsx");
    // (The fault: a last thing of the page's own after the last transaction, in which it asks the
    // sign-up service again and again whether an account is there.)
    assert.doesNotMatch(page, /\bfinish\s*:/);
    const summary = read("../src/components/installation-summary.tsx");
    for (const [file, source] of [
        ["create-page.tsx", page],
        ["installation-summary.tsx", summary],
        ["boot-chain.ts", read("../src/lib/boot-chain.ts")],
    ]) {
        assert.doesNotMatch(source, /sign-?up/i, file);
        assert.doesNotMatch(source, /\b(tokens?|gift|pot)\b|\bin psi\b/i, file);
        assert.doesNotMatch(source, /Genesis|Mining/, file);
    }
    // (The fault: amounts to type at Create.)
    assert.doesNotMatch(summary, /create-(signup|gift|fund|pot)/);
});
