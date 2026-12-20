// WHO THE HOST BEHIND ONE OF THE DOCK'S OWN CHANNELS RUNS AS, WHETHER IT IS ANOTHER SESSION, AND WHETHER IT IS LIVE
// (carry.ts `hostRuns`): said at each state that says who, in the state's own word, with the app whose channel it was
// said on; "another" for another numbered session than the last, and only after what was asked of that one was ended;
// "live" only for a state that says so. The supervisor's frame is played here; the apps are made-up ones.
import { describe, expect, it } from "vitest";

import { MESSAGE, carrier } from "./carry";

const made = (who: string | null = "alice1", more: Partial<Parameters<typeof carrier>[0]> = {}) => {
    const posted: Record<string, unknown>[] = [];
    const carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: () => undefined,
        who: () => who,
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
        ...more,
    });
    return { carry, posted };
};
const back = (channel: string, payload: object) => ({ type: MESSAGE, channel, payload });
const state = (session: number, user = "alice1") => ({ kind: "state", state: { user, status: session ? "live" : "starting", session } });
const turn = async () => {
    for (let n = 0; n < 4; n++) await Promise.resolve();
};

describe("who the host behind the dock's channel to an app runs as", () => {
    it("WHAT A HOST SAYS OF ITSELF IS HANDED ON at each state that says who it runs as: who, in the state's own word, with the app whose channel it was said on; another numbered session than the last is said to be another, the first is not; live only where the state says so", () => {
        const runs: string[] = [];
        // (A role's account, entered: the dock's own person is who the device is entered as, and the host's word is still the role's.)
        const { carry } = made("alice1", {
            onStack: (account) => account === "team9",
            hostRuns: (app, user, another, live) => void runs.push(`${app} ${JSON.stringify(user)}${another ? " another" : ""}${live ? " live" : ""}`),
        });
        carry.listen("talk3");
        carry.listen("files7");
        carry.back(back("dock/talk3", state(0)));
        carry.back(back("dock/talk3", state(4)));
        carry.back(back("dock/talk3", state(4)));
        // (Starting again, and then the next host's number.)
        carry.back(back("dock/talk3", state(0)));
        carry.back(back("dock/talk3", state(5)));
        carry.back(back("dock/files7", state(5)));
        carry.back(back("dock/talk3", state(6, "team9")));
        carry.back(back("dock/talk3", state(6, "")));
        // (The same session, not connected to the network for now.)
        carry.back(back("dock/talk3", { kind: "state", state: { user: "alice1", status: "stale", reason: "the network is not reached", session: 6 } }));
        expect(runs).toEqual([`talk3 "alice1"`, `talk3 "alice1" live`, `talk3 "alice1" live`, `talk3 "alice1"`, `talk3 "alice1" another live`, `files7 "alice1" live`, `talk3 "team9" another live`, `talk3 "" live`, `talk3 "alice1"`]);
        // (Nothing is said for what says nobody without meaning it, for what is no state, and for a channel that is not the dock's own.)
        carry.back(back("dock/talk3", { kind: "state", state: { user: "", status: "stale", reason: "the host could not start: no such plugin", session: 7 } }));
        carry.back(back("dock/talk3", { kind: "state", state: { status: "live", session: 7 } }));
        carry.back(back("dock/talk3", { kind: "reply", id: 999, ok: true, json: "1" }));
        carry.back(back("talk3:1:c1", state(8)));
        expect(runs.length).toBe(9);
        carry.forgetOwn();
    });

    it("ANOTHER SESSION IS SAID AFTER WHAT WAS ASKED OF THE LAST ONE WAS ENDED: what is asked at that word is asked of the new session, and is answered", async () => {
        const answers: string[] = [];
        const { carry, posted } = made("alice1", {
            hostRuns: (app, _user, another) => {
                if (another) void carry.ask(app, "badge").then((said) => void answers.push(`again: ${JSON.stringify(said)}`), (why: Error) => void answers.push(`again failed: ${why.message}`));
            },
        });
        void carry.ask("talk3", "badge").then((said) => void answers.push(`first: ${JSON.stringify(said)}`), (why: Error) => void answers.push(`first failed: ${why.message}`));
        carry.back(back("dock/talk3", state(4)));
        carry.back(back("dock/talk3", state(5)));
        const calls = posted.filter((m) => m.action === "call");
        expect(calls.map((m) => m.method)).toEqual(["badge", "badge"]);
        carry.back(back("dock/talk3", { kind: "reply", id: calls[1].id, ok: true, json: `{"count":2,"notices":[]}` }));
        await turn();
        expect(answers).toEqual(["first failed: the session ended", `again: {"count":2,"notices":[]}`]);
        carry.forgetOwn();
    });
});
