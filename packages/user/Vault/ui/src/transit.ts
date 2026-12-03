// A value handed from one of the vault's documents to another that does not
// share its storage: the vault's own page to a frame in a partition, or a
// frame to the vault's page (gofractally/psibase#2334, #2380).
//
// The node keeps it for the vault's host in a cookie that no script reads
// (HttpOnly, `__Host-`, SameSite=Strict, two minutes), through two routes
// that every host has for itself and that take requests from that host
// alone:
//
//   PUT  /common/transit/<slot>        body: the value (text/plain, at most
//                                      2,048 characters of A-Z a-z 0-9 - _ .)
//   POST /common/transit/<slot>/take   answers the value and clears it; 404
//                                      when there is none. One use.
//
// NOTHING IN THE VAULT'S CODE READS OR WRITES THESE VALUES AS COOKIES: a
// frame's script was once seen not to find a cookie the vault's page had
// just written, while the frame's requests carried it. Everything that
// crosses this way is either sealed to a key only its reader has (the
// one-time key of a grant, what a passkey unlocked) or is not secret (the
// note that an account was chosen for an app).

export type Slot = "key" | "chosen" | "pk";

export const MAX_VALUE = 2048;
const VALUE = /^[A-Za-z0-9._-]+$/;

/** Leaves `value` for the one who takes `slot`. Throws if the node did not keep it. */
export const put = async (slot: Slot, value: string): Promise<void> => {
    if (value.length === 0 || value.length > MAX_VALUE || !VALUE.test(value)) throw new Error("not a value that can be handed over");
    const reply = await fetch(`/common/transit/${slot}`, {
        method: "PUT",
        headers: { "Content-Type": "text/plain" },
        body: value,
        credentials: "same-origin",
        cache: "no-store",
    });
    if (reply.status !== 204 && !reply.ok) throw new Error(`the value could not be handed over (${reply.status})`);
};

/** What was left under `slot`, once: nothing if there is none, or it could not be asked for. */
export const take = async (slot: Slot): Promise<string | undefined> => {
    try {
        const reply = await fetch(`/common/transit/${slot}/take`, { method: "POST", credentials: "same-origin", cache: "no-store" });
        if (reply.status !== 200) return undefined;
        const value = await reply.text();
        return value.length > 0 && value.length <= MAX_VALUE && VALUE.test(value) ? value : undefined;
    } catch {
        return undefined;
    }
};
