// Types of terms-logic.js, for the wallet's unit tests.
export type Standing = "none" | "accepted" | "rejected";
export type Facts = {
    name: string;
    issuer: string;
    cancelled: boolean;
    approves: boolean;
    user: string | null | undefined;
    standing: Standing | null;
};
export type Does = "accept" | "allow" | "refuse" | "decline";
export type Choice = { does: Does; says: string };
export type View = {
    status: string;
    accept: Choice | null;
    reject: Choice | null;
    signIn: boolean;
    check: boolean;
};
export function view(facts: Facts): View;
export function afterAsking(pressed: "accept" | "reject", now: View): Choice | null;
export function done(did: Does, facts: Facts): string;
export function call(
    does: Does,
    token: number,
): { intf: string; method: string; params: unknown[] } | null;
export function returnAddress(given: string | null, here: string): string | null;
