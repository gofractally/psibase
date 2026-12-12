// What goes between the dock and a provider's introducer (the node-local service `x-intro`,
// packages/local/XIntro): the records of services/local/XIntro.hpp, packed (pssz) and unpacked by psio's JS.
// Nothing on that socket is JSON, and no byte of it is laid out by hand here.
import * as psio from "../../../../../external/psio/js/src/index";

// (An account's name as its number, as psibase::AccountNumber has it: ONE statement of it for the network's own
// pages, the supervisor's.)
import { accountName, accountNumber } from "../../../Supervisor/ui/src/account-number";

const { record, optional, list, bytes, u8, u32, u64 } = psio;

const nameToNumber = (name: string): bigint => {
    const number = accountNumber(name);
    if (number === 0n) throw new Error("not an account's name");
    return number;
};
const numberToName = accountName;

// An AccountNumber is its u64.
const account = u64;

const IntroSend = record("IntroSend", { id: u32, to: account, app: account, kind: u8, data: bytes });
const IntroRequest = record("IntroRequest", { present: optional(list(account)), send: optional(IntroSend) });
const IntroHello = record("IntroHello", { account });
const IntroResult = record("IntroResult", { id: u32, status: u8 });
const IntroDelivery = record("IntroDelivery", { from: account, app: account, kind: u8, data: bytes });
const IntroMessage = record("IntroMessage", { hello: optional(IntroHello), result: optional(IntroResult), delivery: optional(IntroDelivery) });

/** `LocalService::maxIntroBlob`: the most bytes of a blob. */
export const MAX_BLOB = 4096;
/** `LocalService::maxIntroApps`. */
export const MAX_LABELS = 16;

/** `LocalService::IntroStatus`, by its number. */
export const STATUS = ["accepted", "not-present", "too-large", "rate", "invalid"] as const;
export type Status = (typeof STATUS)[number] | "unknown";

/**
 * What a blob is, in the DOCKS' own words (the node passes the number on and reads nothing into it):
 * an app's blob; "are you there for this app?" (its bytes: the asker's own number for the question); "yes"
 * (the same bytes back). The last two are asked and answered by the docks and never reach an app's page.
 */
export const KIND = { blob: 0, ask: 1, here: 2 } as const;

export type Request = {
    /** The whole set of app labels this socket is present for, from now. */
    present?: string[];
    send?: { id: number; to: string; app: string; kind: number; data: Uint8Array };
};

export type Message =
    | { type: "hello"; account: string }
    | { type: "result"; id: number; status: Status }
    | { type: "delivery"; from: string; app: string; kind: number; data: Uint8Array };

export const introCodec = {
    /** The packed IntroRequest. Throws on a name that is no account's. */
    pack: ({ present, send }: Request): Uint8Array =>
        IntroRequest.encodeChecked({
            present: present ? present.map((app) => nameToNumber(app)) : null,
            send: send ? { id: send.id, to: nameToNumber(send.to), app: nameToNumber(send.app), kind: send.kind, data: send.data } : null,
        }),
    /** One packed IntroMessage. Throws on bytes that are not one. */
    unpack: (data: ArrayBuffer | Uint8Array): Message => {
        const raw = data instanceof Uint8Array ? data : new Uint8Array(data);
        if (!IntroMessage.validate(raw).ok) throw new Error("not a message of the introducer's");
        const { hello, result, delivery } = IntroMessage.decode(raw);
        if (hello) return { type: "hello", account: numberToName(hello.account) };
        if (result) return { type: "result", id: result.id, status: STATUS[result.status] ?? "unknown" };
        if (delivery) return { type: "delivery", from: numberToName(delivery.from), app: numberToName(delivery.app), kind: delivery.kind, data: delivery.data };
        throw new Error("an empty message");
    },
};
export type IntroCodec = typeof introCodec;
