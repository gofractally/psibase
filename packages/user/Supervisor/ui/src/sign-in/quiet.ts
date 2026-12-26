// WHETHER A ROUND AT THE SIGN-IN PAGE IS "QUIET": one that an app's page
// started BY ITSELF for a browser that is signed in to the network
// (`quiet=1`), to be entered with no question. If such a round would take a
// question, the visitor is sent straight back instead: nobody asked to be
// signed in.
//
// The round goes by the app's entering page, which does not carry the
// word, so it is noted for this tab and this app for a minute: a return
// from the entering page within that minute is still the quiet round.
//
// A PERSON'S PRESS IS NEVER QUIET, and ends the note. A page's Sign in
// button says so (`asked=1`, common-lib account.ts `leave`). Without that,
// a press within a minute of the page's own quiet try was taken for the
// quiet round's return and was sent straight back: the press did nothing.
// The limit is for rounds nobody asked for. (`asked=1` gives a page nothing
// it did not have: any page can send a browser here without `quiet`, and
// then the questions are asked.)
//
// THE DOCK'S OWN ROUND FOR A DEVICE THAT CANNOT SIGN says `asked=1` too
// (gofractally/psibase#2905): it is not a press, it is not the quiet round
// either (it is there to ask for the passkey), and it is held to once for an
// account in a tab by the dock (Home ui src/key-round.ts).

export const QUIET_KEY = "psibase.sign-in.quiet.v1";
export const QUIET_MS = 60_000;

type Kept = { app?: string; at?: number } | null;

export const isQuietRound = (query: URLSearchParams, storage: Pick<Storage, "getItem" | "setItem" | "removeItem">, app: string, now: number): boolean => {
    try {
        if (query.get("asked") === "1") {
            storage.removeItem(QUIET_KEY);
            return false;
        }
        if (query.get("quiet") === "1") {
            storage.setItem(QUIET_KEY, JSON.stringify({ app, at: now }));
            return true;
        }
        const kept = JSON.parse(storage.getItem(QUIET_KEY) ?? "null") as Kept;
        return !!kept && kept.app === app && now - (kept.at ?? 0) < QUIET_MS;
    } catch {
        return query.get("asked") !== "1" && query.get("quiet") === "1";
    }
};
