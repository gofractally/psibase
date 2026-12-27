// What goes between the dock and a provider's introducer (the node-local service `x-intro`,
// packages/local/XIntro): the records of services/local/XIntro.hpp, packed (pssz) and unpacked by psio's JS.
// Nothing on that socket is JSON, and no byte of it is laid out by hand here.
// (A file of its own: psio is most of what this weighs, and the dock loads it when it first connects, not to draw.)
import { bytes, list, optional, record, u8, u32, u64 } from "../../../../../external/psio/js/src/types";

import { accountName, accountNumber } from "../../../../shared-ui/lib/account-codec";
import { accountResolver, type AccountLookup } from "../../../../shared-ui/lib/account-resolver";

const nameToNumber = (name: string): bigint => {
    const number = accountNumber(name);
    if (number === 0n) throw new Error("not an account's name");
    return number;
};

// An AccountNumber is its u64.
const account = u64;

const instanceText = (id: bigint) => id.toString(16).padStart(16, "0");
const IntroSend = record("IntroSend", { id: u32, to: account, app: account, kind: u8, data: bytes, instance: optional(u64) });
const IntroRequest = record("IntroRequest", { present: optional(list(account)), send: optional(IntroSend) });
const IntroHello = record("IntroHello", { account, instance: u64 });
const IntroResult = record("IntroResult", { id: u32, status: u8 });
const IntroDelivery = record("IntroDelivery", { from: account, app: account, kind: u8, data: bytes, instance: u64 });
const IntroMessage = record("IntroMessage", { hello: optional(IntroHello), result: optional(IntroResult), delivery: optional(IntroDelivery) });
import { type IntroCodec, type Message, type Request, STATUS } from "./intro-wire";

export const introCodec = {
    pack: ({ present, send }: Request): Uint8Array =>
        IntroRequest.encodeChecked({
            present: present ? present.map((app) => nameToNumber(app)) : null,
            send: send ? { id: send.id, to: nameToNumber(send.to), app: nameToNumber(send.app), kind: send.kind, data: send.data, instance: send.instance === undefined ? null : BigInt(`0x${send.instance}`) } : null,
        }),
    unpack: (data: ArrayBuffer | Uint8Array, numberToName = accountName): Message => {
        const raw = data instanceof Uint8Array ? data : new Uint8Array(data);
        if (!IntroMessage.validate(raw).ok) throw new Error("not a message of the introducer's");
        const { hello, result, delivery } = IntroMessage.decode(raw);
        if (hello) return { type: "hello", account: numberToName(hello.account), instance: instanceText(hello.instance) };
        if (result) return { type: "result", id: result.id, status: STATUS[result.status] ?? "unknown" };
        if (delivery) return { type: "delivery", from: numberToName(delivery.from), app: numberToName(delivery.app), kind: delivery.kind, data: delivery.data, instance: instanceText(delivery.instance) };
        throw new Error("an empty message");
    },
} satisfies IntroCodec;

// The connection has its own directory cache. Never treat a tagged
// account number as a sender's name, app label, or the signed-in user.
export function resolvedIntroCodec(lookup: AccountLookup): IntroCodec {
    const resolve = accountResolver(lookup);
    return {
        pack: introCodec.pack,
        unpack: (data) => resolve((nameOf) => introCodec.unpack(data, nameOf)),
    };
}
