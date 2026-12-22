// WHAT THE NETWORK BILLED, READ WHERE THE HOST HEARS ITS EVENTS.
//
// The billing service (`vserver`) emits one UI event to the PAYER of each transaction, `Billed`: what the
// transaction used and what it cost (packages/system/VirtualServer/INTERFACE.md: 201 bytes of data, little-endian;
// not stored on the chain). The service's own plugin subscribes to its service's events for its user while it is
// loaded, and it is loaded before a transaction is built (it is asked for the fuel). Those events arrive on the
// host's one event socket: ./events.ts hands each block's events of a subscription HERE before it hands them on, and
// this file reads those that are bills and SAYS them (./billed.ts): an account's bills in that block, as their
// number, with the one bill's figures where it is one.
//
// NOTHING IS ASKED OF THE NODE FOR THIS and nothing more is subscribed to; the billing service and its plugin are as
// they were, and none of the plugin's tables is read. What the plugin's subscription does not bring is not heard:
// with no billing plugin loaded in this host, or for an account that turned its billing events off
// (`BILLING_QUIET`), nothing is said, and a transaction's row says so.
//
// IT HOLDS NOTHING, and tying a bill to a transaction is not done here (./signed-rows.ts `billsFor`: the frames
// have the rows). NEVER THROWS: it is called while a block's events are on their way to a plugin.
import * as psio from "../../../../../../external/psio/js/src/index";
import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Bill, type BilledGroup, sayBilled } from "./billed";

const { record, field, bytes, u64 } = psio;
/** psibase/UiEvent.hpp, as ./codec.ts declares it for the socket (which gives no reader of a body's data). */
const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });

/** The billing service (./consent.ts `FUEL_APP`). */
export const BILLING_APP = "vserver";
const BILLING_NUMBER = accountNumber(BILLING_APP);
/** A body's type for `Billed`: a UI event (the kind, 1, in the top 8 bits) and the service's event bit 1 (`UI_EVENT_BILLED`). */
export const BILLED_TYPE = (1n << 56n) | 1n;
/** The length of a `Billed`'s data, and where in it the figures kept are (INTERFACE.md's table of offsets). */
export const BILLED_BYTES = 201;
const AT = { account: 0, reserve: 8, netBytes: 9, cpuNs: 17, cost: 57, diskAdded: 73, diskRemoved: 81 } as const;

/**
 * The bill in an event's body and whose it is. None: the body is not a `Billed` of the billing service, as the
 * service's own plugin reads one (its event bit, exactly 201 bytes, the reserve's mark 0 or 1), or names no account.
 */
export const readBilled = (body: Uint8Array): { account: string; bill: Bill } | undefined => {
    if (!UiEventBody.validate(body).ok) return undefined;
    const { service, type, data } = UiEventBody.decode(body);
    if (service !== BILLING_NUMBER || type !== BILLED_TYPE || data.length !== BILLED_BYTES || data[AT.reserve] > 1) return undefined;
    const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
    const count = (at: number) => view.getBigUint64(at, true).toString();
    const account = accountName(view.getBigUint64(AT.account, true));
    if (!account) return undefined;
    return { account, bill: { cpuNs: count(AT.cpuNs), netBytes: count(AT.netBytes), diskAdded: count(AT.diskAdded), diskRemoved: count(AT.diskRemoved), cost: view.getBigInt64(AT.cost, true).toString() } };
};

/**
 * A block's events of one subscription, as the socket got them (`service`: whose events the subscription follows).
 * Where that is the billing service, the bills among them are said, payer by payer: how many, and the one's figures
 * where it is one. Anything else among them is passed over, and another service's events are not looked at.
 * `reader`: for a test, in place of `readBilled` (one that throws stands for a body the codec fails on).
 */
export const tapBilled = (service: string, block: number, bodies: Uint8Array[], reader: typeof readBilled = readBilled): void => {
    if (service !== BILLING_APP) return;
    const groups = new Map<string, BilledGroup>();
    for (const body of bodies) {
        let read: ReturnType<typeof readBilled>;
        try {
            read = reader(body);
        } catch {
            continue; // not a body this can read: the plugin's to judge, and its events still reach it
        }
        if (!read) continue;
        const group = groups.get(read.account);
        if (!group) groups.set(read.account, { account: read.account, block, count: 1, bill: read.bill });
        else {
            group.count += 1;
            delete group.bill;
        }
    }
    for (const group of groups.values()) sayBilled(group);
};
