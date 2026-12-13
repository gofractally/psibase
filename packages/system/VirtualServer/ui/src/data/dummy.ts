// THE DUMMY DATA LAYER: made-up balances, usage, prices and statements. Scenarios: typical · no-hosts (the person
// has chosen no host) · low-balance (a host's balance is nearly spent and fuel is low) · host-down (a host's node
// does not answer: its last known figures are shown) · slow · error.
import { act, answer, is } from "@shared/lib/dummy";

import type { Billing, Data, HostBill, Statement } from "./api";

const GB = 2 ** 30;
const MB = 2 ** 20;
const now = Date.now();

const psiber = (): HostBill => ({
    account: "psiber", name: "Psiber", domain: "psiber.psinet.example", reachable: true, asOf: now - 40000,
    used: { storageBytes: 1.3 * GB, transferBytes: 4.2 * GB, relayBytes: 310 * MB }, quotaBytes: 10 * GB,
    prices: { storage: "0.80", transfer: "0.02", relay: "0.05" }, allowance: "2.00", allowanceUsed: is("low-balance") ? "2.00" : "1.14",
    prepaid: is("low-balance") ? "0.31" : "12.40", chargedThisMonth: is("low-balance") ? "3.86" : "0.00", daysLeft: is("low-balance") ? 2 : null, noticeDays: 30,
});
const nordhost = (): HostBill => ({
    account: "nordhost", name: "Nordhost", domain: "nordhost.example", reachable: !is("host-down"), asOf: is("host-down") ? now - 3 * 3600000 : now - 55000,
    used: { storageBytes: 220 * MB, transferBytes: 380 * MB, relayBytes: 0 }, quotaBytes: 5 * GB,
    prices: { storage: "0.55", transfer: "0.02", relay: "" }, allowance: "1.00", allowanceUsed: "0.13", prepaid: "5.00", chargedThisMonth: "0.00", daysLeft: null, noticeDays: 14,
});

const billing = (): Billing => ({
    wallet: "184.20",
    network: {
        fuel: is("low-balance") ? "0.42" : "8.75", fuelUsedThisMonth: "1.31", autoFill: is("low-balance") ? null : { below: "2.00", to: "10.00" },
        storedBytes: 38 * MB, reservedBytes: 64 * MB, pricePerMb: "0.42", creditPerMb: "0.39",
    },
    hosts: is("no-hosts") ? [] : [psiber(), nordhost()],
});

const MONTHS = ["2026-12", "2026-11", "2026-10", "2026-09"];

const statement = (payee: string, month: string): Statement => {
    const open = month === MONTHS[0];
    if (payee === "network")
        return { payee, month, open, total: "1.73", fromAllowance: "0.00", fromBalance: "1.73",
            lines: [{ what: "fuel", quantity: "212 transactions", price: "as each cost", psi: "1.31" }, { what: "chain storage", quantity: "1 MB reserved", price: "0.42 PSI per MB", psi: "0.42" }] };
    if (payee === "nordhost")
        return { payee, month, open, total: "0.13", fromAllowance: "0.13", fromBalance: "0.00",
            lines: [{ what: "storage", quantity: "0.21 GB for a month", price: "0.55 PSI per GB each month", psi: "0.12" }, { what: "transfer", quantity: "0.37 GB", price: "0.02 PSI per GB", psi: "0.01" }] };
    return { payee, month, open, total: open ? "1.14" : "3.26", fromAllowance: open ? "1.14" : "2.00", fromBalance: open ? "0.00" : "1.26",
        lines: open
            ? [{ what: "storage", quantity: "1.3 GB for 12 days", price: "0.80 PSI per GB each month", psi: "0.40" }, { what: "transfer", quantity: "4.2 GB", price: "0.02 PSI per GB", psi: "0.08" }, { what: "relay", quantity: "0.3 GB", price: "0.05 PSI per GB", psi: "0.02" }, { what: "storage", quantity: "0.8 GB for 30 days (sealed backups)", price: "0.80 PSI per GB each month", psi: "0.64" }]
            : [{ what: "storage", quantity: "2.9 GB for a month", price: "0.80 PSI per GB each month", psi: "2.32" }, { what: "transfer", quantity: "38.5 GB", price: "0.02 PSI per GB", psi: "0.77" }, { what: "relay", quantity: "3.4 GB", price: "0.05 PSI per GB", psi: "0.17" }] };
};

export const data: Data = {
    billing: () => answer(billing),
    months: () => answer(MONTHS, { sure: true }),
    statement: (payee, month) => answer(() => statement(payee, month), { words: "The statement did not load: the host did not answer." }),
    topUpHost: () => act("Nothing was paid: the network did not answer."),
    buyFuel: () => act("Nothing was paid: the network did not answer."),
};
