// THE DOOR FOR ANOTHER PROTOCOL'S TEXT on its way to the vault's key store.
//
// A `ks/` message carries bytes as bytes and the number of a child key as a number
// (packages/user/Vault/ui/src/keystore-wire.ts). Supervisor's own code that holds bytes hands them to `vaultRequest`
// as they are. A request written in another protocol's text (a plugin's arguments, a page's `seal` / `unseal`, a
// key the vault's answer is compared with as the chain gave it, in hex) is turned ONCE, here: its hex into bytes
// and its decimal number into a number before it is sent, and the answer's bytes into hex for whoever reads the
// answer in that protocol. Nothing else in this origin converts a member of a `ks/` message.
//
// TEXT THAT IS NOT THAT PROTOCOL'S IS REFUSED HERE AND NOTHING IS SENT: the caller is answered as the vault answers
// a request it cannot read, `invalid-input`, with the refusal's own words, which name the member and never repeat
// what came.
import { TextRefusal, fromWire, toWire } from "../../../Vault/ui/src/keystore-wire";
import { type VaultAnswer, vaultRequest } from "./vault-client";

/** A `ks/` request as another protocol writes it: bytes as hex in small letters, a child's number in decimal. */
export type TextRequest = { op: string } & Record<string, unknown>;

/**
 * Has `send` carry `request` as the message has it, and answers as the request's protocol reads: every byte member
 * of the answer as hex. A member of the answer that should be bytes and is not is LEFT OUT, never converted: its
 * reader then says the answer was not understood. A refusal of the vault's is handed on as it came.
 */
export const askInText = async (send: (message: Record<string, unknown>) => Promise<VaultAnswer>, request: TextRequest): Promise<VaultAnswer> => {
    let message: Record<string, unknown>;
    try {
        message = toWire(request);
    } catch (e) {
        if (!(e instanceof TextRefusal)) throw e;
        return { ok: false, code: e.code, message: e.message };
    }
    const answer = await send(message);
    return answer.ok ? { ...answer, value: fromWire(request.op, answer.value) } : answer;
};

/** The same, asked of the vault's frame as Supervisor's own `host`. */
export const hostAsksInText = (request: TextRequest): Promise<VaultAnswer> => askInText((message) => vaultRequest("host", "host", message), request);
