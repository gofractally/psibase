// THE TWO WAYS TO APPROVE A TERMINAL'S SIGN-IN (gofractally/psibase#3314): with the account's passkey, or with the
// account's secret key typed in a passkey's place (../passkey/secret-key.ts). An account that is opened here with its
// key has no passkey any device knows, so its approval asks for the key at once and asks no device for anything.
//
// WHICH IS ASKED FIRST is what the record of the account's vault says opened it last (../store.ts `opensByKey`), read
// as the name is typed. The first screen has ONE button, which asks that way, and one small link under it, which asks
// the other: "Other options" under a passkey's button (the sign-in page's words), "Use a passkey" under the key's.
// A vault whose record says nothing is asked for a passkey, as before.

export type Way = "key" | "passkey";
/** What was pressed on the first screen: its one button, or the small link under it. */
export type Pressed = "button" | "link";

/** What the button and the link say, by whether the record of the account's vault says the key opens it. */
export const offered = (byKey: boolean): { button: string; link: string } =>
    byKey ? { button: "Approve with secret key", link: "Use a passkey" } : { button: "Approve with passkey", link: "Other options" };

/** The way a press asks for: the button as the record says, the link the other of the two. */
export const wayPressed = (byKey: boolean, pressed: Pressed): Way => ((pressed === "button") === byKey ? "key" : "passkey");
