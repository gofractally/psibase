// The node's session for a passkey that has no account behind it (yet): a
// token that says which passkey is asking, which the node wants on the few
// requests it answers before there is an account (an account's keys and
// state among them).
import { type GuestSession } from "../guest-session";
import { signText } from "./account-keys";
import { type Unlocked } from "./passkey";

interface GuestLoginReply {
    access_token: string;
    guest: string;
    exp: number;
}

/** `rootName` is the network's host without its port; `transactOrigin` the transact service's origin. */
export const guestLogin = async (
    rootName: string,
    transactOrigin: string,
    unlocked: Unlocked,
): Promise<GuestSession> => {
    const exp = Math.floor(Date.now() / 1000) + 60;
    const proof = signText(
        `psibase guest login\n${rootName}\n${exp}`,
        unlocked.guest.secret,
    );
    const res = await fetch(`${transactOrigin}/guest-login`, {
        method: "POST",
        headers: {
            "Content-Type": "application/json",
            Accept: "application/json",
        },
        body: JSON.stringify({ key: unlocked.guest.publicKey, exp, sig: proof }),
    });
    if (!res.ok) {
        throw new Error("The network did not accept the sign-in. Try again.");
    }
    const reply = (await res.json()) as GuestLoginReply;
    return {
        token: reply.access_token,
        guest: reply.guest,
        exp: reply.exp,
        publicKey: unlocked.guest.publicKey,
        credentialId: unlocked.credentialId,
    };
};
