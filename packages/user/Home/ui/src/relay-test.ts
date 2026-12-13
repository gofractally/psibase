// "TEST" OF ONE OF THE PERSON'S OWN SERVERS (relays.ts): the browser gathers with THAT SERVER ALONE, and what it
// gathered is the result. Nothing calls this but the person's press on "Test": adding a server, switching it on or
// opening Settings contacts nobody. No connection to anybody is made: an offer is written and thrown away.
import { type RelayServer, type TestSeen, kindOf } from "./relays";

/** The longest a test waits. */
export const TEST_MS = 6000;

export const gatherWith = async (server: RelayServer, ms = TEST_MS): Promise<TestSeen> => {
    const kind = kindOf(server);
    const want = kind === "turn" ? "relay" : "srflx";
    const seen: TestSeen = { kinds: [], address: null, errors: [], timedOut: false };
    let pc: RTCPeerConnection;
    try {
        // (A relay is tested as a relay: nothing but its own answer counts.)
        pc = new RTCPeerConnection({ iceServers: [kind === "turn" ? { urls: server.url, username: server.username, credential: server.credential } : { urls: server.url }], iceTransportPolicy: kind === "turn" ? "relay" : "all" });
    } catch {
        return { ...seen, errors: [{ code: 0, text: "not taken by this browser" }] };
    }
    try {
        await new Promise<void>((resolve) => {
            const timer = setTimeout(() => {
                seen.timedOut = true;
                resolve();
            }, ms);
            const done = () => {
                clearTimeout(timer);
                resolve();
            };
            pc.addEventListener("icecandidate", (event) => {
                const candidate = event.candidate;
                if (!candidate) return done();
                const type = candidate.type ?? / typ ([a-z]+)/.exec(candidate.candidate)?.[1] ?? "";
                if (type && !seen.kinds.includes(type)) seen.kinds.push(type);
                if (type === want) {
                    seen.address ??= candidate.address ?? candidate.candidate.split(" ")[4] ?? null;
                    // (What was looked for is there: no need to wait for the rest.)
                    done();
                }
            });
            pc.addEventListener("icegatheringstatechange", () => pc.iceGatheringState === "complete" && done());
            pc.addEventListener("icecandidateerror", (event) => {
                const error = event as RTCPeerConnectionIceErrorEvent;
                seen.errors.push({ code: error.errorCode, text: String(error.errorText ?? "").slice(0, 120) });
            });
            pc.createDataChannel("test");
            pc.createOffer()
                .then((offer) => pc.setLocalDescription(offer))
                .catch(() => {
                    seen.errors.push({ code: 0, text: "no offer" });
                    done();
                });
        });
    } finally {
        pc.close();
    }
    return seen;
};
