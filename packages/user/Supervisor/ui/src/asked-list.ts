import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
// SWITCHES AN APP'S OWN PAGE ASKED FOR (gofractally/psibase#2390). "Don't
// ask again" for an app means the APP'S OWN switch goes on with no
// question. The switching page's address is anybody's to write, and a
// press on any page of the network (another app's) carries the visitor's
// mark; so the switching page cannot tell from its address, or from the
// navigation, that the app itself asked. The supervisor's frame under the
// app's page can: it reads the origin of the page that asks it. When the
// app's library is about to switch (common-lib `account.switchTo`), it
// asks that frame, and the frame notes here the app (by that origin), the
// account and the one-use value of the address. The switching page skips
// its question only where it finds this note for the same three, and
// takes it out as it does.
//
// A cookie of this host, because it is the one thing the frame under an
// app's page and the supervisor's own pages both see in every browser (a
// browser that keeps a framed origin's storage apart shares nothing else).
// Only a script of this origin writes it (`__Host-`, SameSite=Strict). It
// holds names and a random value, nothing secret, for one minute.
const secure = window.location.protocol === "https:";
const NAME = secure ? "__Host-ASKED" : "ASKED";
const attributes = `Path=/; SameSite=Strict${secure ? "; Secure" : ""}`;
const APP = appNamePattern;
const ONCE = /^[A-Za-z0-9_-]{8,64}$/;
const GOOD_MS = 60_000;
const MOST = 4;

export interface Asked {
    app: string;
    account: string;
    n: string;
    at: number;
}

/** The notes a cookie's value lists: only whole ones. `app.account.n.at`, joined by `~`. */
export const askedIn = (value: string | undefined): Asked[] => {
    const list: Asked[] = [];
    for (const each of (value ?? "").split("~")) {
        const [app, account, n, at, ...more] = each.split(".");
        if (more.length || !APP.test(app ?? "") || !accountNamePattern.test(account ?? "") || !ONCE.test(n ?? "") || !/^\d{1,15}$/.test(at ?? "")) continue;
        list.push({ app, account, n, at: Number(at) });
    }
    return list.slice(-MOST);
};

const read = (): Asked[] => {
    try {
        return askedIn(
            document.cookie
                .split(/;\s*/)
                .find((part) => part.startsWith(`${NAME}=`))
                ?.slice(NAME.length + 1),
        );
    } catch {
        return [];
    }
};

const write = (list: Asked[]) => {
    try {
        document.cookie = `${NAME}=${list.map((a) => [a.app, a.account, a.n, a.at].join(".")).join("~")}; ${attributes}; Max-Age=${list.length ? GOOD_MS / 1000 : 0}`;
    } catch {
        // No cookies here: the switching page asks.
    }
};

const fresh = (a: Asked, now: number) => now - a.at >= 0 && now - a.at <= GOOD_MS;

/** For the frame under an app's page: that app's page asked to switch to `account`, by the address with `n`. False if it is not such a thing. */
export const noteAsked = (app: string, account: unknown, n: unknown, now = Date.now()): boolean => {
    if (!APP.test(app) || typeof account !== "string" || !accountNamePattern.test(account) || typeof n !== "string" || !ONCE.test(n)) return false;
    write([...read().filter((a) => fresh(a, now) && a.n !== n), { app, account, n, at: now }].slice(-MOST));
    return true;
};

/** For the switching page: whether the app's own page asked for this very switch; the note is taken out. */
export const takeAsked = (app: string, account: string, n: string, now = Date.now()): boolean => {
    const list = read();
    const found = list.find((a) => a.app === app && a.account === account && a.n === n);
    if (!found) return false;
    write(list.filter((a) => a !== found && fresh(a, now)));
    return fresh(found, now);
};
