// THE NETWORK'S NAME AS THE LEGACY FRAME ASKS AND READS IT (./branding-name.ts), HELD TO THE BRANDING SERVICE'S OWN
// BYTES: the request the text compiles to against the schema the service publishes, and the service's whole answers
// on a chain where no name was ever set (`unset`) and after one was (`set`), each with the name the file states
// beside it. They are read from the service's file when the test runs, and no byte of them is written here
// (./test/held-name.ts, which finds the case by its text).
import { describe, expect, it } from "vitest";

import { networkNameOf, networkNameRequest } from "./branding-name";
import { ClientHost, type HostDeps } from "./host/host";
import { heldName, hex } from "./test/held-name";
import { channelOf } from "./test/named";

const utf8 = (text: string) => new TextEncoder().encode(text);

/** The one sentence this package says of an answer that is no name (./host/no-name.ts), as a person reads it. */
const SENTENCE = "the branding service did not answer a name";

describe("the request for the network's name (`networkNameRequest`)", () => {
    it("IS THE FILE'S, BYTE FOR BYTE: what the text compiles to against the schema the service publishes", () => {
        expect(hex(networkNameRequest())).toBe(heldName.request);
    });
});

describe("the service's answer, read (`networkNameOf`)", () => {
    it.each(["unset", "set"] as const)("the file's answer on a chain whose name is %s reads as the name the file states beside it", (state) => {
        expect(networkNameOf(heldName[state].answer())).toBe(heldName[state].name);
    });

    // (No file holds a refusal or an answer "prepared for other definitions": the two are made here as the answer's
    // first byte says them, the refusal with words of this test's.)
    const whole = heldName.set.answer();
    it.each([
        ["REFUSED by the service", Uint8Array.of(1, ...utf8("only for the account itself"))],
        ["PREPARED FOR OTHER DEFINITIONS than the service has", Uint8Array.of(2)],
        ["NO BYTES", new Uint8Array(0)],
        ["THE FILE'S ANSWER CUT after its first bytes", whole.subarray(0, 4)],
        ["THE FILE'S ANSWER CUT short of its end", whole.subarray(0, whole.length - 3)],
        ["THE FILE'S ANSWER AS JSON TEXT, which names the network", utf8(JSON.stringify(heldName.set.json))],
    ])("%s is no name: it is said in the package's one sentence, and no name is made of it", (_way, answer) => {
        expect(() => networkNameOf(answer)).toThrow(new Error(SENTENCE));
    });
});

describe("the page host's own question for the name (./host/host.ts `networkName`)", () => {
    it("ANSWERED WHAT IS NO NAME, tells its page the same sentence", async () => {
        const stamped: HostDeps["stamped"] = async () => ({ body: utf8(JSON.stringify({ data: {} })), block: 61 });
        const own = new ClientHost({ stamped } as unknown as HostDeps);
        const told = await new Promise<unknown>((send) => own.networkName(channelOf({ app: "tokens", send }), 1));
        expect(told).toEqual({ kind: "network-name", id: 1, ok: false, message: SENTENCE });
    });
});
