import { describe, expect, it, vi } from "vitest";
import type { Link } from "./intro-link";
import { serviceStreams } from "./service-streams";

const id = "0000000000000123";
const data = new Uint8Array([1, 2]);
const open = { id, data, service: "roomlink", op: "open" };
const event = { type: "delivery" as const, instance: "0000000000000001", from: "roomlink", kind: 243, app: "pit", data };

function setup() {
    const tell = vi.fn();
    const release = vi.fn();
    const hold = vi.fn((_lost: () => void) => release);
    const send = vi.fn<Link["send"]>().mockResolvedValue("accepted");
    const link: Link = {
        send, hold, labels: vi.fn(), close: vi.fn(),
        cost: { sent: 0, received: 0, messagesOut: 0, messagesIn: 0, opened: 0 },
    };
    return { streams: serviceStreams(tell, () => link), tell, send, hold, release, link };
}
describe("local service subscriptions", () => {
    it("separates identical page ids and uses the dock's app name", () => {
        const { streams, send, tell, link } = setup();
        streams.from(4, "pit", { ...open, app: "other" }, true);
        streams.from(5, "pit", open, true);
        expect(send).toHaveBeenCalledWith("roomlink", "pit", 240, data, event.instance);
        expect(link.labels).not.toHaveBeenCalled();
        streams.arrive({ ...event, app: "other" });
        streams.arrive({ ...event, from: "other" });
        expect(tell).not.toHaveBeenCalled();
        streams.arrive(event);
        streams.gone(4);
        streams.arrive(event);
        expect(tell).toHaveBeenCalledTimes(1);
        expect(tell).toHaveBeenCalledWith(4, { dock: 1, type: "service-data", id, data });
        expect(send).toHaveBeenLastCalledWith("roomlink", "pit", 242, new Uint8Array(), event.instance);
        streams.from(5, "pit", { ...open, service: "other", op: "write" }, true);
        expect(send).toHaveBeenLastCalledWith("roomlink", "pit", 241, data, "0000000000000002");
    });

    it("rejects anonymous or oversized opens", () => {
        const { streams, send, tell } = setup();
        streams.from(4, "pit", open, false);
        streams.from(4, "pit", { ...open, data: new Uint8Array(4097) }, true);
        expect(send).not.toHaveBeenCalled();
        expect(tell).toHaveBeenCalledTimes(2);
    });

    it("releases a hold once on disconnect, policy removal or logout", () => {
        for (const mode of ["drop", "policy", "reset"]) {
            const { streams, tell, release, hold } = setup();
            streams.from(4, "pit", open, true);
            if (mode === "policy") streams.arrive({ ...event, kind: 244 });
            if (mode === "reset") streams.reset();
            hold.mock.calls[0][0]();
            streams.arrive(event);
            expect(release).toHaveBeenCalledTimes(1);
            expect(tell).toHaveBeenCalledTimes(1);
            expect(tell).toHaveBeenCalledWith(4, expect.objectContaining({ type: "service-end", id }));
        }
    });
});
