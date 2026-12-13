// THE DUMMY DATA LAYER: made-up balances, usage, prices and statements. Scenarios: typical · no-hosts (the person
// has chosen no host) · low-balance (little is left at a host and fuel is low) · refused (more is used at a host than is paid ahead
// plus what it lets run up: reads and its relay are stopped) · unlimited (the host's administrator set no limit) · host-down (a host's node
// does not answer: its last known figures are shown) · slow · error.
import { act, answer, is } from "@shared/lib/dummy";

import type { Billing, Data, HostBill, Statement } from "./api";

const GB = 2 ** 30;
const MB = 2 ** 20;
const now = Date.now();

const psiber = (): HostBill => ({
    account: "psiber", name: "Psiber", domain: "psiber.psinet.example", reachable: true, asOf: now - 40000,
    used: { storageBytes: 1.3 * GB, transferBytes: 4.2 * GB, relayBytes: 310 * MB }, quotaBytes: 10 * GB,
    prices: { storage: "0.80", transfer: "0.02" }, offersRelay: true, chargedThisMonth: "1.14", noticeDays: 30,
    ...(is("unlimited")
        ? { prepaid: "0.00", grace: "0.00", unlimited: true, owed: "6.41", left: "", drawn: "0.00" }
        : is("refused")
          ? { prepaid: "0.31", grace: "2.00", unlimited: false, owed: "2.97", left: "-0.66", drawn: "21.90" }
          : is("low-balance")
            ? { prepaid: "0.31", grace: "2.00", unlimited: false, owed: "1.95", left: "0.36", drawn: "21.90" }
            : { prepaid: "12.40", grace: "2.00", unlimited: false, owed: "1.14", left: "13.26", drawn: "9.80" }),
});
const nordhost = (): HostBill => ({
    account: "nordhost", name: "Nordhost", domain: "nordhost.example", reachable: !is("host-down"), asOf: is("host-down") ? now - 3 * 3600000 : now - 55000,
    used: { storageBytes: 220 * MB, transferBytes: 380 * MB, relayBytes: 0 }, quotaBytes: 5 * GB,
    prices: { storage: "0.55", transfer: "0.02" }, offersRelay: false, prepaid: "5.00", grace: "1.00", unlimited: false, owed: "0.13", left: "5.87", drawn: "0.00", chargedThisMonth: "0.13", noticeDays: 14,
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
        return { payee, month, open, total: "1.73", drawn: "0.00",
            lines: [{ what: "fuel", quantity: "212 transactions", price: "as each cost", psi: "1.31" }, { what: "chain storage", quantity: "1 MB reserved", price: "0.42 PSI per MB", psi: "0.42" }] };
    if (payee === "nordhost")
        return { payee, month, open, total: "0.13", drawn: "0.00",
            lines: [{ what: "storage", quantity: "0.21 GB for a month", price: "0.55 PSI per GB each month", psi: "0.12" }, { what: "transfer", quantity: "0.37 GB", price: "0.02 PSI per GB", psi: "0.01" }] };
    return { payee, month, open, total: open ? "1.14" : "3.26", drawn: open ? "0.00" : "3.26",
        lines: open
            ? [{ what: "storage", quantity: "1.3 GB for 12 days", price: "0.80 PSI per GB each month", psi: "0.40" }, { what: "transfer", quantity: "4.2 GB", price: "0.02 PSI per GB", psi: "0.08" }, { what: "relay", quantity: "0.3 GB", price: "0.02 PSI per GB, as transfer", psi: "0.02" }, { what: "storage", quantity: "0.8 GB for 30 days (sealed backups)", price: "0.80 PSI per GB each month", psi: "0.64" }]
            : [{ what: "storage", quantity: "2.9 GB for a month", price: "0.80 PSI per GB each month", psi: "2.32" }, { what: "transfer", quantity: "38.5 GB", price: "0.02 PSI per GB", psi: "0.87" }, { what: "relay", quantity: "3.4 GB", price: "0.02 PSI per GB, as transfer", psi: "0.07" }] };
};

export const data: Data = {
    billing: () => answer(billing),
    months: () => answer(MONTHS, { sure: true }),
    statement: (payee, month) => answer(() => statement(payee, month), { words: "The statement did not load: the host did not answer." }),
    topUpHost: () => act("Nothing was paid: the network did not answer."),
    buyFuel: () => act("Nothing was paid: the network did not answer."),
};
