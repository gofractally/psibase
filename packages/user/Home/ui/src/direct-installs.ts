import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { isApp } from "./desk";

// A review link carries only an account in this network. It never supplies
// an action, a destination URL, an app route or an identity.
const prefix = "#settings/apps/install/";
export const directAccount = (name: string) =>
    isApp(name) && !["home", "supervisor", "appstore"].includes(name) && accountNumber(name) !== 0n;

export const directAt = (hash: string) => {
    const name = hash.slice(prefix.length);
    return hash.startsWith(prefix) && directAccount(name) ? name : undefined;
};

export function directLink(origin: string, app: string) {
    if (!directAccount(app)) throw new Error("Invalid app account");
    return new URL("/" + prefix + app, origin).href;
}
