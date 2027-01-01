// THE SIGN-IN PAGES' RECORD AS IT IS STORED, ITS WRITER, AND THE CHOICE MADE FOR AN APP, WITH NOTHING ELSE OF THE
// RECORD'S MODULE (gofractally/psibase#3742).
//
// The record is device.ts's, and that module brings the plugins, the vault's client and the key code with it
// (device-mark.ts says so of the one reading it holds apart). The supervisor's frame has to WRITE one thing of the
// record by itself, there and then, with no module to load first: which account an app is entered as, where the
// node answered the request that set the app's session (../host/session-line.ts; ../supervisor.ts
// `sessionAnswered`). WHETHER that frame writes at all in the storage it sees is asked there, before it calls
// (`writesLineHere`), never here. So the record as it is stored, its one writer and the choice made for an app are
// here, in a module that imports the notes, the mark and the name of the record and nothing of the keys. device.ts
// writes every other change of the record through these same functions, and exports `rememberChoice` as it did.
import { takeUpArrivals } from "../arrived-list";
import { markSigned, seesOwnPage } from "../signed-mark";
import type { DeviceAccounts } from "./device";
import { DEVICE_KEY } from "./device-mark";
import { nodeOwn } from "./node-own";

/**
 * THE RECORD AS IT IS STORED, FOR WHOEVER WRITES IT: the account in front (`current`) is the one the record stores
 * where that account is listed, and NOBODY otherwise. Every function that writes the record back (here and in
 * device.ts) starts from this one, so that nobody is put in front by a write that was about something else.
 */
export const storedDevice = (): DeviceAccounts => {
    // (Accounts made on the vault's own page, which came by none of these pages: arrived-list.ts.)
    if (window.top === window) takeUpArrivals();
    try {
        const parsed = JSON.parse(
            window.localStorage.getItem(DEVICE_KEY) ?? "{}",
        ) as Partial<DeviceAccounts>;
        const accounts = Array.isArray(parsed.accounts) ? parsed.accounts : [];
        const current = accounts.some((a) => a.name === parsed.current) ? parsed.current : undefined;
        return { ...parsed, accounts, current };
    } catch {
        return { accounts: [] };
    }
};

/**
 * THE BROWSER'S MARK FOLLOWS THE SIGN-IN PAGES' RECORD, AND NO COPY OF IT (../signed-mark.ts, its header;
 * gofractally/psibase#3415). `listed`: the record just written lists an account. Only a document that sees the
 * sign-in pages' own storage says so to the browser (`seesOwnPage`: a page at the top, or a frame that finds their
 * mark). A frame kept apart has written a copy of its own under the record's name, which says nothing of what the
 * pages know: after a return it lists no account, and the mark was deleted by it. The one rule for both writers:
 * `saveDevice` below, and device.ts where it takes the whole record away (`clearDevice`).
 */
export const markByRecord = (listed: boolean): void => {
    if (seesOwnPage()) markSigned(listed);
};

/** Writes the record. Handed what `storedDevice` answered with the writer's own change, never what device.ts `loadDevice` did. */
export const saveDevice = (device: DeviceAccounts) => {
    window.localStorage.setItem(DEVICE_KEY, JSON.stringify(device));
    // What a frame of this origin can see under any app's page (signed-mark.ts).
    markByRecord(device.accounts.length > 0);
};

/**
 * The choice made for `app` is recorded: `account`, or that the visitor left it (nothing given).
 *
 * NO ACCOUNT IS RECORDED FOR ONE OF THE NODE'S OWN SERVICES (node-own.ts; gofractally/psibase#3386): no account is
 * entered into one. THAT ONE WAS LEFT IS RECORDED AS FOR ANY APP: a browser that entered one before that was refused
 * has the choice in its record, and leaving it is what takes it out.
 */
export const rememberChoice = (app: string, account: string | undefined) => {
    if (account && nodeOwn(app)) return;
    const device = storedDevice();
    saveDevice({ ...device, apps: { ...device.apps, [app]: account ?? "" } });
};
