// The host against a RUNNING node, with the real supervisor.wasm and a real
// client plugin. Skipped unless HOST_LIVE is set:
//
//   HOST_LIVE=https://psibase.localhost:8703 HOST_MODULES=<dir with supervisor.wasm and <app>/client/client-plugin.wasm> \
//   HOST_USER=alice HOST_TOKEN=<token> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem yarn vitest run src/host/live-node.test.ts
// @vitest-environment node
import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";

import { accountNumber } from "../sign-in/account-keys";
import { socketCodec } from "./codec";
import { ClientHost, type Payload } from "./host";
import { createTableStore, memoryBackend } from "./tables";
import { memorySubscribed } from "./subscribed";
import { memoryOutside } from "./outside-store";
import { channelOf } from "../test/named";

const env = process.env;
const live = env.HOST_LIVE;

describe.skipIf(!live)("the host against a node", () => {
    it("starts tokens's client plugin, answers a page and follows the chain", async () => {
        vi.unstubAllGlobals();
        (globalThis as any).HOST_TRACE = !!env.HOST_TRACE;
        const root = new URL(live!);
        const sibling = (app: string, path: string) => `${root.protocol}//${app}.${root.host}${path}`;
        const dir = env.HOST_MODULES!;
        const user = env.HOST_USER ?? "";
        const token = env.HOST_TOKEN;
        const chain = (await (await fetch(`${root.origin}/common/chainid`)).text()).replace(/"/g, "");
        const log: string[] = [];
        const host = new ClientHost({
            user,
            chain,
            token: () => token,
            session: 1,
            broker: () => WebAssembly.compile(readFileSync(`${dir}/supervisor.wasm`)),
            loadPlugin: async (app) => {
                try {
                    return await WebAssembly.compile(readFileSync(`${dir}/${app}/client/client-plugin.wasm`));
                } catch {
                    return undefined;
                }
            },
            // (A module read from this disk comes with no content id: the host never asks for such a file again.)
            pluginAgain: () => Promise.reject(new Error("the modules of this test are not the node's files")),
            query: async (app, contentType, body) => {
                const res = await fetch(sibling(app, "/graphql"), {
                    method: "POST",
                    headers: { "Content-Type": contentType, ...(token ? { Authorization: `Bearer ${token}` } : {}) },
                    body: body as BodyInit,
                });
                if (!res.ok) throw new Error(`refused: the node refused the query (${res.status}): ${(await res.text()).slice(0, 200)}`);
                return new Uint8Array(await res.arrayBuffer());
            },
            read: async (app, contentType, body) => {
                const res = await fetch(sibling(app, "/graphql"), {
                    method: "POST",
                    headers: { "Content-Type": contentType, ...(token ? { Authorization: `Bearer ${token}` } : {}) },
                    body: body as BodyInit,
                });
                if (!res.ok) throw new Error(`refused: the node refused the query (${res.status}): ${(await res.text()).slice(0, 200)}`);
                return { body: new Uint8Array(await res.arrayBuffer()), block: Number(res.headers.get("Psibase-Block") ?? 0) || 0, id: res.headers.get("Psibase-Block-Id") ?? "" };
            },
            headStamp: async () => Number((await fetch(`${root.origin}/common/chainid`)).headers.get("Psibase-Block") ?? 0),
            stamped: async () => {
                throw new Error("host: this test asks nothing of its own");
            },
            submit: async () => {
                throw new Error("host: this test signs nothing");
            },
            socket: {
                codec: socketCodec,
                accountNumber,
                connect: () => new WebSocket(sibling("x-events", "/subscribe").replace(/^http/, "ws")) as any,
            },
            outsideStore: memoryOutside(),
            outside: () => Promise.reject(new Error("no outside request in this test")),
            subscribed: memorySubscribed(),
            tables: createTableStore(user, memoryBackend()),
            now: Date.now,
            setTimeout: (run, ms) => setTimeout(run, ms),
            clearTimeout: (h) => clearTimeout(h as any),
            log: (line) => void log.push(line),
        });
        const got: Payload[] = [];
        const channel = channelOf({ app: env.HOST_APP ?? "tokens", send: (p: Payload) => void got.push(p) });
        host.attach(channel);
        host.call(channel, 1, env.HOST_METHOD ?? "wallet", env.HOST_ARGS ?? "{}");
        await new Promise((r) => setTimeout(r, Number(env.HOST_WAIT ?? 6000)));
        console.log(log.join("\n"));
        for (const p of got) console.log(JSON.stringify(p).slice(0, 600));
        const reply = got.find((p) => p.kind === "reply");
        expect(reply).toBeDefined();
        host.end();
    }, 30_000);
});
