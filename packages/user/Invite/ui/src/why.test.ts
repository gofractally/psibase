// A FAILED CALL OF THE PLUGIN AS THE INVITER'S PAGE SAYS IT (why.ts, over the library's own `needsUser` and the
// library's own failure: its source, as the page's build takes it).
// THE FAULT THIS HOLDS OFF: the page saying which app and which request of that app a refusal names (they are not
// the person's), or offering somewhere to go: a refusal is a sentence, and the same press asks again.
import { describe, expect, it } from "vitest";

// (The library reads the page's address as it loads: the inviter's page, in Home's frame.)
(globalThis as { window?: unknown }).window = { location: new URL("https://invite.net.example:8443/") };
const { ClientPluginError } = await import("../../../CommonApi/common/packages/common-lib/src/client-plugin");
const { why } = await import("./why");

const failed = (message: string) => new ClientPluginError("plugin", message);

describe("what the page says of a failed call", () => {
    it("the person is needed first: the refusal's sentence, without the app and the request before it", () => {
        expect(why(failed("needs-user: tokens 9f3a01: invite asks to move 1.5000 PSI out of your balance"))).toBe("invite asks to move 1.5000 PSI out of your balance");
        expect(why(failed("needs-user: contacts c-7: whether carol1 is added to your contacts is yours to decide, in Contacts"))).toBe("whether carol1 is added to your contacts is yours to decide, in Contacts");
        // (The supervisor's own, which names no app: as it stands.)
        expect(why(failed("needs-user: alice1's vault is locked. Use your passkey to unlock it, then try again."))).toBe("alice1's vault is locked. Use your passkey to unlock it, then try again.");
    });

    it("any other failure: its words without its kind, and nothing else taken off", () => {
        expect(why(failed("declined: you answered Not now"))).toBe("you answered Not now");
        expect(why(failed("chain: tokens r9: not enough"))).toBe("tokens r9: not enough");
        expect(why(failed("the node did not answer"))).toBe("the node did not answer");
        expect(why("gone")).toBe("gone");
    });
});
