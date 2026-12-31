// FOR TESTS: an action WRITTEN BY NAME, turned to what the host holds, which is its numbers. A test says
// `tokens` and `credit` where it means them; the host's own code is handed numbers and numbers no name of an
// action's on the way to a signature. The turn is the host's one codec (../host/transaction.ts `numbered`, `sentBy`),
// so a name a test writes is numbered exactly as a name the host numbers.
import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type PackedAction, numbered, sentBy } from "../host/transaction";
import { actionMethod, methodName } from "../method-number";

/** An action a test writes by name, as a transaction the host holds has it: service and method by number. */
export const byNumber = <A extends { service: string; method: string; data: Uint8Array }>(a: A): { service: bigint; method: bigint; data: Uint8Array } => numbered(a);

/**
 * An action the host holds, as a test reads it: the service's name and the method's AS THE NUMBERS SPELL THEM (a
 * method's number spells its name in small letters, so `publishAccount` reads `publishaccount`).
 */
export const spelt = (a: { service: bigint; method: bigint }): { service: string; method: string } => ({ service: accountName(a.service), method: methodName(a.method) });

/**
 * A reader of an action the host holds, for a test that knows the names it expects: `service.method`, the method
 * written as the one of `methods` WHOSE NUMBER THE ACTION HAS (so a test reads `publishAccount` as it writes it, and
 * the compare is of numbers), and as the number spells it where it is none of them.
 */
export const writtenWith =
    (...methods: string[]) =>
    (a: { service: bigint; method: bigint }): string =>
        `${accountName(a.service)}.${methods.find((m) => actionMethod(m) === a.method) ?? methodName(a.method)}`;

/** Actions a test writes by name, each with its sender, as `packTransaction` takes them. */
export const named = (actions: readonly { sender: string; service: string; method: string; data: Uint8Array }[]): PackedAction[] => actions.flatMap((a) => sentBy(a.sender, [numbered(a)]));
