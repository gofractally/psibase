// AN ANSWER OF NO BYTES IS AN ANSWER (plugin-host.ts `sendRequestNow`; gofractally/psibase#3275).
//
// A plugin's request is made with the browser's synchronous XMLHttpRequest and handed back as a status, the headers
// and a body: bytes, text or JSON by the answer's content type, and NONE where the node said nothing. The list of
// which code checks a key is packed bytes, and on a chain with no key checker it is no bytes at all (common-lib
// checkers.ts: "an empty list is no bytes at all"). The http plugin's `get-bytes` takes the bytes of an answer of
// status 2xx and says of an answer with no body that its body is absent: so an empty list handed on as NO BODY
// reaches a plugin as a failure, where it is an answer. The host hands zero bytes as zero bytes.
//
// What is played here is the browser's request itself (status, content type, body as the binary-safe text the
// host reads), through the call a plugin's request arrives by (`supervisor:bridge/intf` `send-request`).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { readCheckers } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import type { Supervisor } from "../supervisor";
import { PluginHost } from "./plugin-host";

type Body = { tag: string; val: Uint8Array | string } | null;
type Response = { status: number; headers: { key: string; value: string }[]; body: Body };

/** The lists of doc/consensus/vectors/checkers.json (read, not copied), by the case's name; a name the file does not hold is red here. */
const LISTS = (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/checkers.json"), "utf8")) as { cases: { name: string; packed: string }[] }).cases;
const listOf = (name: string) => {
    const one = LISTS.find((c) => c.name === name);
    if (!one) throw new Error(`the file holds no case named "${name}"`);
    return one;
};
const fromHex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));

describe("a plugin's GET that the node answers with no bytes", () => {
    const BYTES = "application/octet-stream";
    const CHECKERS = "https://transact.psibase.localhost/common/checkers";
    const supervisor = { checkOutgoing: () => undefined, pushAnswered: () => undefined, headForSigning: () => undefined } as unknown as Supervisor;

    /** What the node answers, set by each test: the status, the content type ("": it gives none) and the body's bytes. */
    let node: { status: number; type: string; body: number[] };
    /** The browser's request, played. (A byte of 128 or more comes as the browser hands it under `x-user-defined`.) */
    class PlayedXhr {
        status = node.status;
        responseText = String.fromCharCode(...node.body.map((byte) => (byte < 0x80 ? byte : 0xf700 + byte)));
        withCredentials = false;
        open() {}
        overrideMimeType() {}
        setRequestHeader() {}
        send() {}
        getResponseHeader(name: string) {
            return name.toLowerCase() === "content-type" && node.type ? node.type : null;
        }
        getAllResponseHeaders() {
            return `content-length: ${node.body.length}\r\n${node.type ? `content-type: ${node.type}\r\n` : ""}`;
        }
    }

    /** What a plugin's GET of the list is answered, where the node answers `status`, `type` and `body`. */
    const answered = (status: number, type: string, body: number[] = []): Response => {
        node = { status, type, body };
        const host = new PluginHost(supervisor);
        return host.bridge["supervisor:bridge/intf"].sendRequest({ uri: CHECKERS, method: "GET", headers: [{ key: "Accept", value: BYTES }] }) as Response;
    };
    /** What the http plugin's `get-bytes` takes of an answer (its get.rs `bytes_of`): the bytes of a 2xx, and nothing else. */
    const bytesOf = (answer: Response): Uint8Array => {
        if (answer.status < 200 || answer.status > 299) throw new Error(`the node answered ${answer.status}`);
        if (answer.body?.tag !== "bytes" || !(answer.body.val instanceof Uint8Array)) throw new Error("Http response body absent or wrong type");
        return answer.body.val;
    };

    beforeEach(() => {
        window.location.href = "https://supervisor.psibase.localhost/";
        vi.stubGlobal("XMLHttpRequest", PlayedXhr);
        vi.spyOn(console, "error").mockImplementation(() => {});
    });
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });

    it("AN EMPTY LIST IS READ AS AN EMPTY LIST: a 200 of bytes with no body is handed as zero bytes, not as no body", () => {
        expect(readCheckers(bytesOf(answered(200, BYTES)))).toEqual([]);
    });

    it("the same of any 2xx, and of the content type as a node may write it", () => {
        expect([answered(204, BYTES).body, answered(200, "Application/Octet-Stream; charset=binary").body]).toEqual([
            { tag: "bytes", val: new Uint8Array(0) },
            { tag: "bytes", val: new Uint8Array(0) },
        ]);
    });

    it("A LIST OF ONE ENTRY IS ITS BYTES, AS IT WAS: every byte of it, in order", () => {
        // The vector file's list of one entry: an account's number, then all 32 bytes of the hash of its code.
        const listed = fromHex(listOf("one entry").packed);
        expect(bytesOf(answered(200, BYTES, [...listed]))).toEqual(listed);
        // And an entry made here, whose hash holds each edge of a byte (0, 127, 128, 255), as the list's reader gives it.
        const entry = [1, 0, 0, 0, 0, 0, 0, 0, 0xde, 0xad, 0xbe, 0xef, 0x00, 0x7f, 0x80, 0xff, ...Array.from({ length: 24 }, (_, at) => at + 1)];
        expect(readCheckers(bytesOf(answered(200, BYTES, entry)))).toEqual([{ account: 1n, codeHash: Uint8Array.from(entry.slice(8)) }]);
    });

    it("ONLY BYTES ARE ZERO BYTES: an empty body of JSON, of text, of a type no plugin is handed, or of no type is no body, and none of them is an error", () => {
        const none = ["application/json", "text/plain", "image/png", ""].map((type) => answered(200, type).body);
        expect(none).toEqual([null, null, null, null]);
    });

    it("ONLY AN ANSWER THAT ANSWERED: an empty body of bytes under a status that is not 2xx is no body (the node said nothing)", () => {
        expect([199, 304, 404, 503].map((status) => answered(status, BYTES).body)).toEqual([null, null, null, null]);
    });
});
