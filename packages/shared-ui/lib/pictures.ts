// WHETHER THERE IS A PICTURE IS ASKED AS DATA, BEFORE THE PICTURE IS ASKED FOR.
//
// An account's picture (profiles: `/avatar/<account>`) and the network's
// logo (branding: `/network_logo`) are files that are usually NOT there: a
// new account has no picture, and a network has no logo until someone
// uploads one. Asking for the file to find out answers "not found", which
// the browser writes to the console as an error for every such request:
// every page with the account menu or the network's name logged one or two
// on every load (seen 2026-12-10 in the Wallet: `/proxy/branding/network_logo`
// and `/proxy/profiles/avatar/<account>`, both 404).
//
// So the service that keeps the picture is asked, in its query, where the
// picture is: `avatar(account)` of profiles, `logo` of branding. Each
// answers the picture's path on its own site, or EMPTY for none; then
// nothing is asked for. The question is a POST to the service's `/graphql`
// through this page's own host (`proxyUrl`), answered 200 either way.
//
// A service that does not have the field yet (an older one) says so in a
// GraphQL error: `undefined` here, "not said". The caller then does what it
// did before (asks for the file), so nothing is lost where a picture
// exists; the request that may not be found stays only on such a network.
import { accountNamePattern } from "./account-form.ts";
import { proxyUrl } from "@psibase/common-lib";

type Ask = (url: string, init: RequestInit) => Promise<Pick<Response, "ok" | "json">>;

/** The field's text from the service's query; undefined: the service does not say (or could not be asked). */
export const askPicture = async (service: string, query: string, field: string, ask: Ask = fetch): Promise<string | undefined> => {
    try {
        const reply = await ask(proxyUrl(service, "/graphql"), { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
        if (!reply.ok) return undefined;
        const answer = (await reply.json()) as { data?: Record<string, unknown> | null };
        const value = answer?.data?.[field];
        return typeof value === "string" ? value : undefined;
    } catch {
        return undefined;
    }
};

// One question per picture for as long as the page lives (and per `version`:
// who changes a picture asks again under a new one). A page shows the same
// account in many places.
const asked = new Map<string, Promise<string | undefined>>();
const once = (key: string, ask: () => Promise<string | undefined>) => {
    let answer = asked.get(key);
    if (!answer) {
        answer = ask();
        asked.set(key, answer);
        // "Not said" is not kept: the service may be asked again.
        void answer.then((value) => value === undefined && asked.delete(key));
    }
    return answer;
};

const NAME = accountNamePattern;

/** The path of the account's picture on the profiles service's site; "": it has none; undefined: not said. */
export const avatarPathOf = (account: string, version = "", ask?: Ask): Promise<string | undefined> =>
    NAME.test(account) ? once(`avatar/${account}/${version}`, () => askPicture("profiles", `{ avatar(account: "${account}") }`, "avatar", ask)) : Promise.resolve("");

/** The path of the network's logo on the branding service's site; "": it has none; undefined: not said. */
export const logoPath = (version = "", ask?: Ask): Promise<string | undefined> => once(`logo/${version}`, () => askPicture("branding", "{ logo }", "logo", ask));

/** (For tests: what was asked is forgotten.) */
export const forgetPictures = () => asked.clear();

/**
 * One part of a path as an address writes it. A part that cannot be written
 * so (one half of a character pair, alone) stays as it is: nothing is thrown
 * where a picture is drawn.
 */
const writtenPart = (part: string): string => {
    try {
        return encodeURIComponent(part);
    } catch {
        return part;
    }
};

/**
 * THE ADDRESS OF AN ACCOUNT'S PICTURE THAT WAS HANDED IN AS DATA: `picture`,
 * its path on the profiles service's site, and `pictureBlock`, the block in
 * which the picture was last seen to change (0, or not given: not seen to
 * change), as Profiles' client plugin answers them. Through this page's own
 * host (`proxyUrl`). NOTHING IS ASKED HERE.
 *
 * The path stays the same when the picture changes, so a block that is not 0
 * is put in the address: a picture that changed is at another address, and
 * the browser asks for it again. While the block is 0 the address is the
 * plain one.
 *
 * EACH PART OF THE PATH IS WRITTEN PERCENT-ENCODED, the `/` between the parts
 * kept (`writtenPart`). A part that holds `#`, `?` or `%` would otherwise end
 * or change the address: an account whose name does not fit its number is
 * written `#` and thirteen characters, and its picture's path ends in that.
 */
export const pictureAddress = (picture: string, pictureBlock?: number): string =>
    proxyUrl("profiles", picture.split("/").map(writtenPart).join("/")) + (pictureBlock ? `?v=${pictureBlock}` : "");
