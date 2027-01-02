// THE DOCK'S QUESTION FOR THE NETWORK'S PROFILE (brand.ts `brand.read`), HELD TO THE BRANDING SERVICE'S OWN BYTES.
//
// packages/user/Branding/service/tests/vectors/branding-pql.json is written by the service's own test. It is READ
// FROM THE TREE when this test runs, and no byte or id of it is written here: the case whose text is the one the dock
// prepares (queries/branding/network-profile.graphql), posted as GraphQL text, FOUND BY THAT TEXT and never by its
// place in the file. Its request is what the text compiles to against the schema the service publishes; its two
// answers are the service's whole answers on a chain where no profile was ever set (`unset`) and after one was
// (`set`), each with the value the file states beside it.
//
// What is played: the browser's `fetch` (each request as it leaves, and the answer the test sets) and the one item
// the device keeps of the network's brand (`localStorage`, which a test under node does not have).
import fs from "node:fs";
import path from "node:path";

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { BRAND_KEY } from "./brand-core";

type Side = { json: { data: { networkProfile: string | null } }; answer: string[] };
type Case = { query: string; as: string; request: string[]; unset: Side; set: Side };

/** The text the dock prepares, and how the file's case posts it. */
const TEXT = "{ networkProfile }";
const { cases } = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../../Branding/service/tests/vectors/branding-pql.json"), "utf8")) as { cases: Case[] };
const found = cases.find((c) => c.query === TEXT && c.as === "application/graphql");
if (!found) throw new Error(`branding-pql.json has no case of the text "${TEXT}" posted as application/graphql`);
const held = found;

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (lines: string[]) => Uint8Array.from(lines.join("").match(/../g) ?? [], (pair) => parseInt(pair, 16));
const utf8 = (text: string) => new TextEncoder().encode(text);

/** The id the file states for the network's profile on the chain where one was set. */
const ID = held.set.json.data.networkProfile as string;
/** The chain this load is of: an id of this test's own. */
const CHAIN = "5a".repeat(32);
/** What the device kept of an earlier reading on this chain: the name the bar shows until a reading says otherwise. */
const KEPT = JSON.stringify({ profile: ID, name: "Kept Net", network: CHAIN });

/** Branding's door for a prepared query, through the dock's own host. */
const ADDRESS = "/proxy/branding/pql";

/** Each request as it left: address, method, content type, body (bytes as hex, text as it is). */
let asked: unknown[][];
/** What the node answers the question with: a status and a body, or a failure of the request itself. */
let node: { status: number; body: Uint8Array } | Error;
/** The device's items. */
let device: Map<string, string>;
/** How often the bar was told that the brand became another. */
let redrawn: number;

/** The dock's brand as a load starts it: with what the device kept, and this load's chain said (main.ts says it before the first reading). */
const open = async (kept?: string) => {
    device = new Map(kept ? [[BRAND_KEY, kept]] : []);
    vi.stubGlobal("localStorage", {
        getItem: (name: string) => device.get(name) ?? null,
        setItem: (name: string, text: string) => void device.set(name, text),
        removeItem: (name: string) => void device.delete(name),
    });
    vi.resetModules();
    const { brand } = await import("./brand");
    brand.onChange(() => redrawn++);
    brand.network(CHAIN);
    return brand;
};

beforeEach(() => {
    asked = [];
    redrawn = 0;
    node = { status: 200, body: bytesOf(held.unset.answer) };
    vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
        const address = String(input);
        const headers = (init?.headers ?? {}) as Record<string, string>;
        asked.push([address, init?.method, headers["Content-Type"], init?.body instanceof Uint8Array ? hex(init.body) : init?.body]);
        // (Anything but the question is for a document by its id: none is there.)
        if (address !== ADDRESS) return { ok: false, status: 404 };
        if (node instanceof Error) throw node;
        const { status, body } = node;
        return { ok: status >= 200 && status < 300, status, arrayBuffer: async () => body.slice().buffer, json: async () => JSON.parse(new TextDecoder().decode(body)) };
    });
});
afterEach(() => vi.unstubAllGlobals());

describe("the dock's question for the network's profile (`brand.read`), a prepared query", () => {
    it("FOR AN ACCOUNT: the file's request, byte for byte, POSTed once to the branding service's `/pql` through the dock's own host, as a prepared query", async () => {
        const brand = await open(KEPT);
        await brand.read("alice");
        expect(asked).toEqual([[ADDRESS, "POST", "application/x-pql", held.request.join("")]]);
    });

    it.each([
        ["nobody", null],
        ["not known yet", undefined],
        ["an empty name", ""],
    ])("FOR A VISITOR (%s): nothing is asked at all, and what the device kept stays", async (_who, who) => {
        const brand = await open(KEPT);
        await brand.read(who);
        expect(asked).toEqual([]);
        expect(brand.name).toBe("Kept Net");
    });

    it("the file's answer on a chain with NO PROFILE (null): that is concluded, and the name kept from before leaves the bar and the device", async () => {
        const brand = await open(KEPT);
        expect(brand.name).toBe("Kept Net");
        await brand.read("alice");
        expect(brand.name).toBeUndefined();
        expect(device.has(BRAND_KEY)).toBe(false);
        expect(redrawn).toBe(1);
    });

    it("the file's answer on a chain whose profile WAS SET: the document of the id the file states is asked for next, through the dock's own host", async () => {
        node = { status: 200, body: bytesOf(held.set.answer) };
        const brand = await open();
        await brand.read("alice");
        expect(asked.map(([address]) => address)).toEqual([ADDRESS, `/proxy/ipfs/ipfs/${ID}`]);
    });

    // (No file holds a refusal or an answer "prepared for other definitions": the two are made here as the answer's
    // first byte says them, the refusal with words of this test's.)
    const set = bytesOf(held.set.answer);
    it.each<[string, { status: number; body: Uint8Array } | Error]>([
        ["REFUSED by the service", { status: 200, body: Uint8Array.of(1, ...utf8("only for the account itself")) }],
        ["PREPARED FOR OTHER DEFINITIONS than the service has", { status: 200, body: Uint8Array.of(2) }],
        ["NO BYTES", { status: 200, body: new Uint8Array(0) }],
        ["THE FILE'S ANSWER CUT short of its end", { status: 200, body: set.subarray(0, set.length - 3) }],
        ["THE FILE'S NO-PROFILE ANSWER AS JSON TEXT", { status: 200, body: utf8(JSON.stringify(held.unset.json)) }],
        ["A STATUS THAT IS NOT OK, with the file's no-profile answer in its body", { status: 503, body: bytesOf(held.unset.answer) }],
        ["NOT ANSWERED AT ALL (the request fails)", new TypeError("Failed to fetch")],
    ])("%s: NOTHING is concluded: the name kept from before stays in the bar and on the device, and nothing more is asked", async (_way, answer) => {
        node = answer;
        const brand = await open(KEPT);
        await brand.read("alice");
        expect(brand.name).toBe("Kept Net");
        expect(device.get(BRAND_KEY)).toBe(KEPT);
        expect(redrawn).toBe(0);
        expect(asked.map(([address]) => address)).toEqual([ADDRESS]);
    });
});
