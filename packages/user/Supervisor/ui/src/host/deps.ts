// What a host is given, made from what any context of the supervisor's
// origin has: `fetch`, `WebSocket`, timers, IndexedDB. Nothing here touches
// `window`, a document or localStorage, so the same function serves a host
// in the supervisor's frame and a host in a worker. What only a document
// has (who is signed in, the key store) is passed in.
import { accountNumber } from "../sign-in/account-keys";
import { socketCodec } from "./codec";
import { failure } from "./events";
import type { HostDeps, SubmitRequest, Submitted } from "./host";
import { createTableStore, indexedDbBackend, memoryBackend } from "./tables";
import { idbVouches, memoryVouches } from "./vouches";
import { compileResponse } from "./wasm-module";

export type Environment = {
    user: string;
    /** The user's token as it is now. */
    token(): string | undefined;
    /** The chain's id, hex. */
    chain: string;
    session: number;
    /** The address of `path` at `app`'s host on this network. */
    sibling(app: string, path: string): string;
    /** Signs and pushes: only a document of the supervisor's origin can. */
    submit(request: SubmitRequest): Promise<Submitted>;
    /** The node no longer takes the token. */
    refused?(): void;
    log(line: string): void;
};

let broker: Promise<WebAssembly.Module> | undefined;

const SUPERVISOR_WASM = { site: "supervisor", path: "/supervisor.wasm" } as const;
const CLIENT_PLUGIN_PATH = "/client-plugin.wasm";
type FileId = { site: string; path: string };
const fileKey = (f: FileId) => `${f.site}${f.path}`;
/**
 * A file's version as its site names it: the ETag of the file, which is the
 * first 16 hex digits of its content hash, spelled as the node spells them
 * (packages/user/Sites/src/Sites.cpp: `etag`, `namesContent`). A request
 * with `?v=` EXACTLY that is answered `immutable`; with anything else it is
 * answered `no-cache` and its content is the same, so a version that is
 * wrong or old costs a revalidation and never a wrong file.
 */
const VERSION = /^[0-9A-Fa-f]{16}/;

export const makeDeps = async (env: Environment): Promise<HostDeps> => {
    const { user, chain } = env;
    let tables;
    try {
        tables = createTableStore(user, indexedDbBackend(chain, user));
    } catch {
        tables = createTableStore(user, memoryBackend());
    }
    const authorized = (): Record<string, string> => {
        const token = env.token();
        return token ? { Authorization: `Bearer ${token}` } : {};
    };
    const post = async (app: string, contentType: string, body: Uint8Array, tellRefused: boolean) => {
        const res = await fetch(env.sibling(app, "/graphql"), {
            method: "POST",
            headers: { "Content-Type": contentType, ...authorized() },
            body: body as BodyInit,
        });
        if (res.status === 401 || res.status === 403) {
            if (tellRefused) env.refused?.();
            throw new Error(failure("not-signed-in", "the network no longer takes this sign-in"));
        }
        if (!res.ok)
            throw new Error(failure("refused", `the node refused the query (${res.status}): ${(await res.text()).slice(0, 200)}`));
        // The block the answer is as of, where the node says it (gofractally/psibase#2357).
        // (Both are exposed to a page of another origin by the node's Access-Control-Expose-Headers.)
        const block = Number(res.headers.get("Psibase-Block") ?? 0);
        const id = res.headers.get("Psibase-Block-Id") ?? "";
        return {
            body: new Uint8Array(await res.arrayBuffer()),
            block: Number.isSafeInteger(block) && block > 0 ? block : 0,
            id: /^[0-9a-fA-F]{64}$/.test(id) ? id.toLowerCase() : "",
        };
    };
    // THE MODULES ARE ASKED FOR BY VERSION (`?v=`): the browser then keeps
    // them without asking again (`immutable`), and what is asked at each
    // start is ONE request of `sites` for the versions of the files this
    // host is about to load (`/plugin-hashes`: the hash of each named
    // file), instead of one conditional request per file. Where the
    // versions cannot be had (the endpoint is not there, or refuses) the
    // files are asked for plainly, as before.
    const versions = new Map<string, Promise<string | undefined>>();
    const askVersions = (files: FileId[]) => {
        const answer: Promise<(unknown)[]> = fetch(env.sibling("sites", "/plugin-hashes"), {
            method: "POST",
            headers: { "Content-Type": "application/json", ...authorized() },
            body: JSON.stringify({ files }),
        })
            .then(async (res) => (res.ok ? ((await res.json())?.hashes ?? []) : []))
            .catch(() => []);
        files.forEach((file, i) =>
            versions.set(
                fileKey(file),
                answer.then((hashes) => {
                    const hash = hashes[i];
                    return typeof hash === "string" ? VERSION.exec(hash)?.[0] : undefined;
                }),
            ),
        );
    };
    /** `file`'s version, asked together with `others` that are not known yet. */
    const versionOf = (file: FileId, others: FileId[] = []) => {
        if (!versions.has(fileKey(file))) askVersions([file, ...others].filter((f) => !versions.has(fileKey(f))));
        return versions.get(fileKey(file))!;
    };
    const versioned = async (file: FileId, others: FileId[] = []) => {
        const version = await versionOf(file, others);
        return env.sibling(file.site, file.path) + (version ? `?v=${version}` : "");
    };
    return {
        user,
        chain,
        token: env.token,
        session: env.session,
        broker: () => {
            // One compiled broker for every host of this context.
            const loading = (broker ??= versioned(SUPERVISOR_WASM).then((url) => compileResponse(fetch(url))));
            // A load that failed is tried again by the next host.
            loading.catch(() => broker === loading && (broker = undefined));
            return loading;
        },
        loadPlugin: async (app) => {
            // Its version is asked with the broker's, if that is not known yet: one request for both.
            const url = await versioned({ site: app, path: CLIENT_PLUGIN_PATH }, broker ? [] : [SUPERVISOR_WASM]);
            // A network that lets nobody in unidentified asks who this is
            // for an app's files too.
            const res = await fetch(url, { headers: authorized() });
            return res.ok ? res : undefined;
        },
        query: async (app, contentType, body) => (await post(app, contentType, body, true)).body,
        read: (app, contentType, body) => post(app, contentType, body, true),
        // The host's own question (the network's name): a refusal of it fails that question and
        // does not put the user's sign-in in doubt (a guest without a token is refused it).
        stamped: (app, contentType, body) => post(app, contentType, body, false),
        submit: env.submit,
        socket: {
            codec: socketCodec,
            accountNumber,
            connect: () => new WebSocket(env.sibling("x-events", "/subscribe").replace(/^http/, "ws")) as any,
        },
        tables,
        // (No IndexedDB: nothing is vouched in this context, and nothing under a standing permission is signed.)
        vouches: typeof indexedDB !== "undefined" ? idbVouches(indexedDB) : memoryVouches(),
        now: () => Date.now(),
        setTimeout: (run, ms) => setTimeout(run, ms),
        clearTimeout: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
        log: env.log,
    };
};
