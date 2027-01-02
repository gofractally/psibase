import { afterEach, expect, it, vi } from "vitest";
import { pushPreparedBytes } from "./context";

vi.mock("../host/signed-log", () => ({ noteSending: vi.fn(), noteResponse: vi.fn() }));

afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

it("bounds a stalled prepared send so the dock can accept another", async () => {
    const stop = new AbortController();
    const timer = vi.spyOn(AbortSignal, "timeout").mockReturnValueOnce(stop.signal);
    const post = vi.fn()
        .mockImplementationOnce((_url: string, init: RequestInit) => new Promise((_resolve, reject) => {
            expect(init.signal).toBe(stop.signal);
            init.signal?.addEventListener("abort", () => reject(init.signal?.reason), { once: true });
        }))
        .mockResolvedValueOnce(Response.json({level: "block", outcome: "ok"}));
    vi.stubGlobal("fetch", post);
    const send = () => pushPreparedBytes("https://transact.net.example", Uint8Array.of(1), "demo", "alice");
    const stalled = send();
    stop.abort(new DOMException("Timed out", "TimeoutError"));
    await expect(stalled).rejects.toMatchObject({name: "TimeoutError"});
    expect(timer).toHaveBeenCalledWith(100_000);
    expect((await send()).ok).toBe(true);
});
