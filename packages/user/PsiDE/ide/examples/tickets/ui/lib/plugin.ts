import type { DeskData } from "../generated/desk.pql";
import type { ClientPlugin } from "@psibase/common-lib";

export type Desk = DeskData["desk"];
export type EventInfo = Desk["events"][number];
export type Ticket = Desk["tickets"][number];
export type Quote = EventInfo["prices"][number];
export type Price = { token: number; amount: string };
type Call<A, R = string> = { args: A; result: R };
type Id = { id: number };
type Binding = Id & { key: Uint8Array };
export type Methods = {
    create: Call<{
        title: string;
        venue: string;
        zone: string;
        starts: number;
        ends: number;
        sale: number;
        capacity: number;
        prices: Price[];
        brochure: string;
    }>;
    assign: Call<{ event: string; account: string; active: boolean }>;
    buy: Call<
        Binding & Price & { event: string; revision: string; resale: boolean },
        number
    >;
    send: Call<Id & { to: string }>;
    accept: Call<Binding>;
    list: Call<Id & { prices: Price[] }>;
    withdraw: Call<Id>;
    bind: Call<Binding & { revision: string }>;
    consume: Call<{ event: string; code: Uint8Array }>;
};
export type TicketsPlugin = Pick<
    ClientPlugin<Methods, Record<string, never>>,
    "call" | "live" | "onSession"
>;
export function amount(value: string, precision: number) {
    const [whole, fraction = ""] = value.split(".");
    if (
        !/^\d+(\.\d+)?$/.test(value) ||
        fraction.length > precision ||
        precision > 18
    )
        throw new Error(
            "Enter a positive price with up to " +
                precision +
                " decimal places.",
        );
    const units = BigInt(whole + fraction.padEnd(precision, "0"));
    if (units <= 0n || units > 0xffffffffffffffffn)
        throw new Error("Price is outside the supported range.");
    return units.toString();
}
export function format(q: Quote) {
    const digits = q.amount.toString().padStart(q.precision + 1, "0");
    const at = digits.length - q.precision;
    const fraction = digits.slice(at).replace(/0+$/, "");
    return (
        digits.slice(0, at) +
        (fraction ? "." + fraction : "") +
        " " +
        (q.label || "#" + q.token)
    );
}
export const now = () => Math.floor(Date.now() / 1000);
export function date(
    e: EventInfo,
    options: Intl.DateTimeFormatOptions,
    seconds = e.starts,
) {
    try {
        return new Intl.DateTimeFormat("en-US", {
            ...options,
            timeZone: e.zone,
        }).format(seconds * 1000);
    } catch {
        return new Intl.DateTimeFormat("en-US", {
            ...options,
            timeZone: "UTC",
        }).format(seconds * 1000);
    }
}
export const day = (e: EventInfo, seconds = e.starts) =>
    date(
        e,
        { weekday: "short", month: "short", day: "numeric", year: "numeric" },
        seconds,
    );
export const time = (e: EventInfo, seconds = e.starts) =>
    date(
        e,
        { hour: "numeric", minute: "2-digit", timeZoneName: "short" },
        seconds,
    );
export const when = (e: EventInfo) => day(e) + " · " + time(e);
