// WHAT "SIGN-IN & SECURITY" READS AND DOES, REAL, against auth-sig as it is today.
//
// Everything comes through auth-sig's own plugin (the page holds no key and no token, and in the dock its own host
// does not know the person: the plugin is called as the dock's account):
//   reads    queries.get-status, queries.get-partner-accounts, queries.get-partner-requests
//   acts     partner.confirm / reject / end-pause / unfreeze / reject-recovery   (what a recovery partner may do)
//
// WHAT IS NOT HERE, and why. What only the account's OWNER KEY may sign (a new sign-in key, pause, freeze, a new
// recovery partner, new wait lengths) is not sent from this page: that key exists only on the vault's page, for a
// moment after the passkey. Those are done in "Account & keys", which this page opens (main.js `toKeys`). A new
// OWNER key has no sender anywhere yet (NOTES.md).
//
// The shapes are the account page's own (the request list of hooks.js), so the tab draws the same from either.
import { fingerprintWords, getSupervisor } from "/common/common-lib.js";

const SERVICE = "auth-sig";

const call = (intf, method, params = []) => getSupervisor().functionCall({ service: SERVICE, plugin: "plugin", intf, method, params });

/** A field of a plugin record, whichever way its name was written on the way here. */
const f = (o, name) => o?.[name] ?? o?.[name.replace(/-([a-z])/g, (_, c) => c.toUpperCase())] ?? undefined;

/** A time as the chain writes it. */
const time = (t) => (t ? new Date(/[zZ]|[+-]\d\d:?\d\d$/.test(t) ? t : `${t}Z`) : null);

/** The last letters of a key, for telling two keys apart by eye. */
const ending = (pem) => String(pem).replace(/-----[^-]+-----/g, "").replace(/\s+/g, "").replace(/=+$/, "").slice(-8);

/** How much of a hash a person reads before asking for all of it: its first four groups of four digits. */
const DIGITS_SHOWN = 16;

/**
 * WHAT CHECKS A KEY, as a card's Details says it ("Checked by"). A KEY'S CHECKER IS A HASH, NEVER A NAME: the 32
 * bytes of the hash of the code that checks the key's signatures, as the account's record holds it (`checker`).
 * Beside it the plugin hands the account that holds that code now (`checker-account`), FOR SHOWING ONLY: it is shown
 * as it came (`said`), and no hash is made of it. Where no checker account holds the code any more, that is said,
 * with the hash in fours: `short`, its first four groups and "…", is what a person reads, and `whole`, all of it, is
 * what the page shows in that place when asked (main.js `details`). The beginning stands for the hash nowhere but
 * before a person's eyes. A key that comes without a hash of 32 bytes is not shown at all.
 */
const checkedBy = (k) => {
    const hash = f(k, "checker");
    if (hash?.length !== 32) throw new Error("a key's checker is the 32 bytes of a hash, and this key came without them");
    const holder = f(k, "checker-account");
    if (holder) return { said: String(holder) };
    const digits = Array.from(hash, (byte) => byte.toString(16).padStart(2, "0")).join("");
    return { said: "code that no checker account holds any more", short: `${fingerprintWords(digits.slice(0, DIGITS_SHOWN))} …`, whole: fingerprintWords(digits) };
};

const key = (use, k) => ({ use, sequence: Number(f(k, "seq")), checkedBy: checkedBy(k), ending: ending(f(k, "key")) });

const KIND = { ownerKeys: "replace-owner-key", partner: "change-partner", delays: "change-waits" };

const pending = (p) =>
    p
        ? {
              what: KIND[f(p, "kind")] ?? "change",
              partner: f(p, "partner") ?? null,
              pauseHours: f(p, "pause-seconds") == null ? null : f(p, "pause-seconds") / 3600,
              freezeDays: f(p, "freeze-seconds") == null ? null : f(p, "freeze-seconds") / 86400,
              asked: time(f(p, "requested")),
          }
        : null;

/**
 * THE RECOVERY REQUESTS THAT CAME WITH A RECORD, AS THEY CAME. The member is an option. In an entry of a recovery
 * partner's list it is always there, empty where no set of new keys waits. For the one account's own record it is
 * NOT ASKED and comes as none. NOT ASKED IS NOT "NONE WAIT": it is null here, and nothing counts it.
 */
const requests = (list) => {
    return list == null ? null : list.map((r) => ({ id: Number(f(r, "id")), asked: time(f(r, "time")) }));
};

const shaped = (s) => {
    const state = f(s, "state");
    const until = time(f(s, "state-until"));
    return {
        account: f(s, "account"),
        status: state === "normal" ? { state: "ok" } : { state, until },
        recovery: { partner: f(s, "partner") ?? null, pauseHours: f(s, "pause-seconds") / 3600, freezeDays: f(s, "freeze-seconds") / 86400 },
        keys: [key("sign-in", f(s, "active")), key("owner", f(s, "owner"))],
        pending: pending(f(s, "pending")),
        recoveryRequests: requests(f(s, "recovery-requests")),
    };
};

/** The account's record as of the current block; null if no key controls it. (Its `recoveryRequests` are null: not asked with it.) */
export const record = async (account) => {
    const s = await call("queries", "get-status", [account]);
    return s ? shaped(s) : null;
};

/** The accounts `person` is the recovery partner of. Answered to `person` alone. */
export const partnerOf = async (person) => (await call("queries", "get-partner-accounts", [person])).map((s) => f(s, "account"));

/**
 * What waits on `person` as somebody's recovery partner. Each: the account, `what` ("replace-owner-key" |
 * "change-partner" | "change-waits" | "paused" | "recover" | "frozen"), when it was asked, when it takes effect by
 * itself, and what the partner may answer (`can`: "confirm", "reject", "end-pause", "unfreeze", "reject-recovery").
 * A FROZEN account's entry is read by its recovery requests (with one or more, the partner answers each; with none,
 * there is nothing to answer). Where they did not come with the entry the list was not read, and this throws: such
 * an account is never drawn as one with nothing to answer.
 */
export const helping = async (person) => {
    const out = [];
    for (const s of await call("queries", "get-partner-requests", [person])) {
        const r = shaped(s);
        if (r.status.state === "frozen" && r.recoveryRequests === null) throw new Error(`The recovery requests of @${r.account} did not come with the list`);
        if (r.status.state === "paused" && r.pending)
            out.push({ account: r.account, ...r.pending, takesEffect: r.status.until, can: ["reject", "confirm"] });
        else if (r.status.state === "paused") out.push({ account: r.account, what: "paused", asked: null, takesEffect: r.status.until, can: ["end-pause"] });
        else if (r.status.state === "frozen" && r.recoveryRequests.length)
            for (const q of r.recoveryRequests) out.push({ account: r.account, what: "recover", requestId: q.id, asked: q.asked, takesEffect: null, can: ["reject-recovery", "unfreeze"] });
        else if (r.status.state === "frozen") out.push({ account: r.account, what: "frozen", asked: null, takesEffect: r.status.until, can: [] });
    }
    return out;
};

// What a recovery partner answers. Each is one transaction of the person's own, sent by the plugin.
export const confirmFor = (account) => call("partner", "confirm", [account]);
export const rejectFor = (account) => call("partner", "reject", [account]);
export const endPauseFor = (account) => call("partner", "end-pause", [account]);
export const unfreezeFor = (account, requestId) => call("partner", "unfreeze", [account, requestId]);
export const rejectRecoveryFor = (account, requestId) => call("partner", "reject-recovery", [account, requestId]);
