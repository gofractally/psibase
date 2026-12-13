// A WALK AGAINST TWO RUNNING HOSTS, without a browser. Skipped unless
// XFILES_WALK is set (it needs a chain, two nodes with x-files, and the key
// helper): see `packages/local/XFiles/XFILES.md`, "Trying it".
//
// What is real here: both x-files nodes, the chain's registry, every
// signature and seal (the helper is the wire crate's own functions, with the
// account's keys from a seed), this library. What stands in: the vault (the
// helper), and Home (a function that lets an approved domain through).
import { type ChildProcessWithoutNullStreams, execFileSync, spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { describe, expect, it } from "vitest";

import { fileCid } from "./cid";
import { DeviceStore, MemoryDir } from "./device-store";
import { type HostFile, type HostKeys, HostStore, type Opening, SEALED_PART, type Seen } from "./host-store";
import { measure, quality } from "./ping";
import { NotAllowed, Seam, type Transport, directTransport } from "./seam";
import { Transfers, alsoAt, memoryJournal, readBack } from "./transfer";
import { collect, pieces } from "./types";

const env = process.env;
const live = !!env.XFILES_WALK;
const ROOT = env.WALK_ROOT ?? "psihosts.localhost";
const PORT = env.WALK_PORT ?? "8840";
const OUTSIDE = env.WALK_OUTSIDE ?? "hostb.localhost";
const OUTSIDE_PORT = env.WALK_OUTSIDE_PORT ?? "8841";
const API = `http://${ROOT}:${PORT}/`;

const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");
const unhex = (text: string) => new Uint8Array(Buffer.from(text.toLowerCase(), "hex"));

const query = async (text: string) => {
    const answer = await fetch(`http://hosts.${ROOT}:${PORT}/graphql`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query: text }) });
    return ((await answer.json()) as { data: Record<string, unknown> }).data;
};

class Helper {
    private child: ChildProcessWithoutNullStreams;
    private waiting: ((line: string) => void)[] = [];
    private gone = "";
    constructor(seed: string, chain: string, account: string) {
        this.child = spawn(env.WALK_KEYS!, [seed, chain, account, "ipfs"]);
        createInterface({ input: this.child.stdout }).on("line", (line) => this.waiting.shift()?.(line));
        // A helper that stops answers every question still open, and says why.
        let said = "";
        this.child.stderr.on("data", (chunk: Buffer) => (said += chunk.toString()));
        this.child.on("close", (code) => {
            const line = JSON.stringify({ error: `the key helper stopped (${code}): ${said.trim().slice(-400)}` });
            for (const waiting of this.waiting.splice(0)) waiting(line);
            this.gone = line;
        });
    }
    ask<T>(command: object): Promise<T> {
        return new Promise((resolve, reject) => {
            this.waiting.push((line) => {
                const got = JSON.parse(line);
                if (got && got.error) reject(new Error(got.error));
                else resolve(got as T);
            });
            if (this.gone) return reject(new Error((JSON.parse(this.gone) as { error: string }).error));
            this.child.stdin.write(`${JSON.stringify(command)}\n`);
        });
    }
    stop() {
        this.child.kill();
    }
}

const keysOf = (helper: Helper): HostKeys => ({
    async hello(domain) {
        return unhex((await helper.ask<{ body: string }>({ do: "hello", domain })).body);
    },
    async open(domain, answer): Promise<Opening> {
        // THE CHAIN'S WORD, through this network's own node: the row of the account the node names.
        const { account } = await helper.ask<{ account: string }>({ do: "claimed", answer: hex(answer) });
        const row = /^[a-z0-9-]{1,18}$/.test(account) ? ((await query(`{ host(account: "${account}") { account hostKey domains } }`)).host as { account: string; hostKey: string; domains: string[] } | null) : null;
        const got = await helper.ask<Opening & { body: string }>({ do: "open", domain, answer: hex(answer), host: row?.account ?? "", key: row?.hostKey ?? "", domains: row?.domains ?? [] });
        return { ...got, body: unhex(got.body) };
    },
    async root(domain, last, root, bytes, files) {
        return unhex((await helper.ask<{ body: string }>({ do: "root", domain, last: hex(last), root: hex(root), bytes, files })).body);
    },
    async seen(domain, sent, ack): Promise<Seen> {
        const got = await helper.ask<Seen & { root: string }>({ do: "seen", domain, sent: hex(sent), ack: hex(ack) });
        return { ...got, root: unhex(got.root) };
    },
    async sealKeys(count) {
        return (await helper.ask<{ key: string; sealed: string }[]>({ do: "sealKeys", count })).map((k) => ({ key: unhex(k.key), sealed: unhex(k.sealed) }));
    },
    async openKeys(sealed) {
        return (await helper.ask<string[]>({ do: "openKeys", sealed: sealed.map(hex) })).map(unhex);
    },
    async treeSeal(files) {
        return unhex((await helper.ask<{ block: string }>({ do: "treeSeal", files: files.map((f) => ({ ...f, sealedKey: hex(f.sealedKey), parts: f.parts.map(hex) })) })).block);
    },
    async treeOpen(block) {
        const got = await helper.ask<{ files: (Omit<HostFile, "sealedKey" | "parts"> & { sealedKey: string; parts: string[] })[] | null }>({ do: "treeOpen", block: hex(block) });
        return got.files && got.files.map((f) => ({ ...f, sealedKey: unhex(f.sealedKey), parts: f.parts.map(unhex) }));
    },
});

const push = (actions: object[]) => execFileSync(env.WALK_PSIBASE!, ["push", "-a", API, "-"], { input: JSON.stringify(actions), stdio: ["pipe", "pipe", "pipe"] });

const bytesOf = (size: number, seed: number): Uint8Array => {
    const out = new Uint8Array(size);
    for (let i = 0; i < size; i++) out[i] = Math.imul(i + seed, 2654435761) >>> 24;
    return out;
};
const MB = 1048576;
const rate = (bytes: number, ms: number) => `${(bytes / MB / (ms / 1000)).toFixed(0)} MiB/s`;

describe.skipIf(!live)("a walk against two running hosts", () => {
    it(
        "uploads sealed, copies host to device, moves host to an outside host, and both hosts refuse what is not theirs",
        async () => {
            const told: string[] = [];
            // Each step is told as it ends, so a walk that stops says where.
            const say = { push: (line: string) => (told.push(line), process.stderr.write(`walk: ${line}\n`)) };
            // ---- an account of its own, with key roots (the vault's part, from a seed made here)
            const account = `walk${Math.random().toString(36).replace(/[^a-z]/g, "").slice(0, 6)}`;
            const seed = hex(crypto.getRandomValues(new Uint8Array(32)));
            const whoami = (await (await fetch(`http://x-files.${ROOT}:${PORT}/whoami`, { headers: { Accept: "application/json" } })).json()) as { account: string; block: number };
            const chain = ((await (await fetch(`http://${ROOT}:${PORT}/native/admin/status`).catch(() => null))?.json().catch(() => null)) as unknown) ?? null;
            void chain;
            const chainId = env.WALK_CHAIN_ID!;
            execFileSync(env.WALK_PSIBASE!, ["create", "-a", API, "-i", account], { stdio: "pipe" });
            const helper = new Helper(seed, chainId, account);
            try {
                const roots = await helper.ask<{ encRoot: string; sigRoot: string; suite: number }>({ do: "roots" });
                push([
                    { sender: "prod", service: "tokens", method: "transfer", data: { token_id: 1, from: { trustee: "prod", beneficiary: "prod", kind: 0, tag: "" }, to: { trustee: "vserver", beneficiary: account, kind: 31, tag: "" }, amount: { value: 1000000 }, memo: "", data: "", flags: 0, terms: 0 } },
                ]);
                push([{ sender: account, service: "key-roots", method: "set", data: { expectVersion: 0, suite: roots.suite, encRoot: roots.encRoot, sigRoot: roots.sigRoot } }]);
                say.push(`account ${account}: created, key roots published (2 transactions; the only ones of this walk). Host of the network: ${whoami.account}`);
                await new Promise((r) => setTimeout(r, 2500));

                // ---- the seam: directly under the root, through "Home" otherwise
                const approved = new Set<string>();
                const outside = directTransport("http:", OUTSIDE_PORT);
                const viaHome: Transport = async (domain, request) => {
                    if (!approved.has(domain)) throw new NotAllowed(domain, "not-approved", `Files may not contact ${domain}`);
                    return outside(domain, request);
                };
                const seam = new Seam({
                    root: ROOT,
                    direct: directTransport("http:", PORT),
                    viaHome,
                    registered: async (domain) => ((await query(`{ claimants(domain: "${domain}") }`)).claimants as string[]).length > 0,
                });
                const keys = keysOf(helper);
                const hostA = new HostStore(ROOT, seam, keys);
                const hostB = new HostStore(OUTSIDE, seam, keys);
                const device = new DeviceStore(new MemoryDir());
                const transfers = new Transfers(() => [device, hostA, hostB], memoryJournal());

                // ---- a name under the root that is not a host: nothing is asked of it
                await expect(new HostStore(`${account}.${ROOT}`, seam, keys).list()).rejects.toMatchObject({ reason: "not-a-host" });

                // ---- speed (two hosts on this machine: the numbers say only that it works)
                for (const domain of [ROOT]) {
                    const speed = await measure(async () => {
                        const got = await seam.ask(domain, { method: "GET", path: "/ping" });
                        if (got.status !== 200) throw new Error("no answer");
                    });
                    say.push(`ping ${domain}: ${speed.ms} ms (${quality(speed.ms)})`);
                }

                // ---- upload to the network's host, sealed
                const small = bytesOf(4200, 1);
                const big = bytesOf(20 * MB + 12345, 2);
                const parts = Math.ceil(big.length / SEALED_PART);
                await device.put("notes.md", small.length, pieces(small));
                await device.put("video/holiday.mov", big.length, pieces(big));
                let t = performance.now();
                const up = await transfers.copy(device, "video/holiday.mov", hostA);
                say.push(`device -> ${ROOT} sealed: ${big.length} bytes in ${Math.round(performance.now() - t)} ms (${rate(big.length, performance.now() - t)}), id ${up.cid}`);
                await transfers.copy(device, "notes.md", hostA);
                expect(up.cid).toBe(await fileCid(big));
                expect((await hostA.list()).map((f) => [f.path, f.sealed])).toEqual([
                    ["notes.md", true],
                    ["video/holiday.mov", true],
                ]);
                expect(hostA.account).toBe(whoami.account);
                const statsA = await hostA.hostStats();
                say.push(`${ROOT} says: ${statsA.bytes} bytes in ${statsA.blocks} blocks, quota ${statsA.quota}, storage price ${statsA.storagePrice}`);
                // The file's sealed parts, the small file's one part, and ONE tree: the tree before it is gone.
                expect(statsA.blocks).toBe(parts + 1 + 1);

                // ---- a second "device" (a new session, nothing remembered) sees the same files and reads them
                const again = new HostStore(ROOT, new Seam({ root: ROOT, direct: directTransport("http:", PORT), viaHome, registered: async () => true }), keys);
                t = performance.now();
                expect((await readBack(again, "video/holiday.mov")).cid).toBe(up.cid);
                say.push(`${ROOT} -> read back whole and checked: ${Math.round(performance.now() - t)} ms (${rate(big.length, performance.now() - t)})`);
                expect(await again.root()).toBe(await hostA.root());

                // ---- host -> device
                await device.delete("video/holiday.mov");
                t = performance.now();
                await transfers.copy(hostA, "video/holiday.mov", device);
                // (Compared as bytes: the test runner's own deep comparison of 20 MiB runs out of memory.)
                expect(Buffer.from(await collect(device.get("video/holiday.mov"))).equals(Buffer.from(big))).toBe(true);
                say.push(`${ROOT} -> device: ${Math.round(performance.now() - t)} ms (${rate(big.length, performance.now() - t)})`);

                // ---- the outside host: refused until "Home" has the person's yes; then move host -> host
                const refused = await transfers.move(hostA, "video/holiday.mov", hostB).catch((e) => e);
                expect(refused).toBeInstanceOf(NotAllowed);
                expect((refused as NotAllowed).reason).toBe("not-approved");
                approved.add(OUTSIDE);
                t = performance.now();
                const moved = await transfers.move(hostA, "video/holiday.mov", hostB);
                say.push(`${ROOT} -> ${OUTSIDE} moved (copy, read back, delete): ${Math.round(performance.now() - t)} ms`);
                expect(moved).toMatchObject({ phase: "done", cid: up.cid });
                expect(hostB.account).toBe("hostb");
                expect(await hostA.stat("video/holiday.mov")).toBeNull();
                expect((await readBack(hostB, "video/holiday.mov")).cid).toBe(up.cid);
                expect((await hostA.hostStats()).blocks).toBe(1 + 1);
                expect((await hostB.hostStats()).blocks).toBe(parts + 1);
                expect(new Set(seam.sent.filter((s) => s.domain === OUTSIDE).map((s) => s.how))).toEqual(new Set(["home"]));

                // ---- "also kept at"
                const lists = [
                    { store: device, files: await device.list() },
                    { store: hostA, files: await hostA.list() },
                    { store: hostB, files: await hostB.list() },
                ];
                expect(alsoAt(lists, hostB.id, up.cid)).toEqual(["local"]);
                expect(alsoAt(lists, device.id, await fileCid(small))).toEqual([ROOT]);

                // ---- A STATEMENT FOR HOST A IS REFUSED BY HOST B (a real statement, relayed)
                const hello = await keys.hello(ROOT);
                const answer = await seam.ask(ROOT, { method: "POST", path: "/challenge", body: hello });
                const forA = await keys.open(ROOT, answer.body);
                expect(forA.state).toBe("ok");
                const atB = await outside(OUTSIDE, { method: "POST", path: "/session", body: forA.body });
                expect(atB.status).toBe(403);
                expect(new TextDecoder().decode(atB.body)).toContain("another host");
                // ... and taken once by A, then refused (replay).
                const first = await seam.send(ROOT, { method: "POST", path: "/session", body: forA.body });
                const second = await seam.send(ROOT, { method: "POST", path: "/session", body: forA.body });
                expect([first.status, second.status]).toEqual([200, 403]);
                // ---- A's token opens nothing at B; another account reads none of this one's blocks.
                const tokenA = (JSON.parse(new TextDecoder().decode((await seam.send(ROOT, { method: "POST", path: "/session", body: (await keys.open(ROOT, (await seam.ask(ROOT, { method: "POST", path: "/challenge", body: await keys.hello(ROOT) })).body)).body, json: true })).body)) as { token: string }).token.toLowerCase();
                expect((await outside(OUTSIDE, { method: "GET", path: "/stats", token: tokenA })).status).toBe(401);
                // ---- A NODE ANSWERING FOR A DOMAIN ITS ACCOUNT DID NOT REGISTER signs nothing
                const cross = await directTransport("http:", PORT)(ROOT, { method: "POST", path: "/challenge", body: await keys.hello(OUTSIDE) });
                expect(cross.status).toBe(400);

                // ---- clean up what the walk stored
                await hostB.delete("video/holiday.mov");
                await hostA.delete("notes.md");
                say.push(`requests that left: ${seam.sent.length} (${seam.sent.filter((s) => s.how === "home").length} through the stand-in for Home)`);
            } finally {
                helper.stop();
                console.log(told.join("\n"));
            }
        },
        240_000,
    );
});
