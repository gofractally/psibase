import { describe, it, expect, vi } from "vitest";
import { displayRequest, displayKey, displayLifetime, isolateDisplay } from "./capture";

const raw = { type: "psibase-display", op: "request", id: "example", scope: "preview", purpose: "Check a preview", target: {} };
const key = { owner: "alice", origin: "https://pside.net.example", app: "pside", purpose: raw.purpose, scope: "preview" as const };

describe("Home screen sharing", () => {
    it("accepts only a well-formed request, never the caller's identity or authority", () => {
        expect(displayRequest({ ...raw, app: "other", owner: "bob", grant: "always" })).toEqual({ scope: "preview", purpose: raw.purpose, target: raw.target });
        expect(displayRequest({ ...raw, scope: "display", target: undefined })).toEqual({ scope: "display", purpose: raw.purpose });
        for (const edit of [
            { target: undefined },
            { target: "element" },
            { scope: "display" },
            { scope: "camera" },
            { id: "" },
            { purpose: "" },
            { purpose: " " },
            { purpose: "fake\u202e label" },
            { purpose: "a".repeat(301) },
            { op: "play" },
        ]) {
            expect(displayRequest({ ...raw, ...edit })).toBeUndefined();
        }
    });
    it("offers a separate valid preview purpose without accepting disguised duplicates or malformed alternatives", () => {
        expect(displayRequest({ ...raw, alternativePurpose: "  Include model review  " })?.alternativePurpose).toBe("Include model review");
        for (const alt of [undefined, null, "", "  ", 4, " " + raw.purpose, "bad\u202e", "x".repeat(301)]) {
            expect(displayRequest({ ...raw, alternativePurpose: alt })?.alternativePurpose).toBeUndefined();
        }
        expect(displayRequest({ ...raw, scope: "display", target: undefined, alternativePurpose: "Include model review" })?.alternativePurpose).toBeUndefined();
    });
    it("accepts bounded physical size hints only for element capture", () => {
        const size = (width: unknown, height: unknown, subject: object = raw) => displayRequest({ ...subject, width, height })?.size;
        expect(size(1444, 972)).toEqual({ width: { max: 1444 }, height: { max: 972 } });
        for (const bad of [-1, 0, 1.1, 8193, NaN, Infinity, "120", {}]) expect(size(bad, 400)).toBeUndefined();
        expect(size(400, 200, { ...raw, scope: "display", target: undefined })).toBeUndefined();
    });
    it("binds decisions to the network, caller, account, purpose and scope", () => {
        const keys = [
            key,
            { ...key, owner: "bob" },
            { ...key, origin: "https://pside.another.example" },
            { ...key, app: "other" },
            { ...key, purpose: "Other purpose" },
            { ...key, scope: "display" as const },
        ];
        expect(new Set(keys.map(displayKey)).size).toBe(keys.length);
        expect(displayLifetime(key, 7, "session", undefined, 100).page).toBe(7);
        const timed = displayLifetime(key, 7, "quarter", undefined, 100);
        expect(timed.until).toBe(900100);
        expect(displayLifetime(key, 8, "quarter", timed, 450000).until).toBe(timed.until);
        expect(displayLifetime(key, 8, "always", undefined, 0)).toEqual({ ...key, until: 0, duration: "always" });
    });
    const tracks = (surface: string, options: { restricted?: boolean; refused?: boolean; audio?: boolean } = {}) => {
        const restrictTo = vi.fn(async () => {
            if (options.refused) throw Error("Wrong tab");
        });
        const video = { kind: "video", readyState: "live", stop: vi.fn(), getSettings: () => ({ displaySurface: surface }), ...(options.restricted ? { restrictTo } : {}) };
        const audio = { kind: "audio", stop: vi.fn() };
        const stream = { getTracks: () => (options.audio ? [video, audio] : [video]) } as unknown as MediaStream;
        return { stream, video, audio, restrictTo };
    };
    it("requires successful restriction before enabling preview video", async () => {
        const { stream, video, restrictTo } = tracks("browser", { restricted: true });
        expect(await isolateDisplay(stream, raw.target)).toBe(video);
        expect(restrictTo).toHaveBeenCalledWith(raw.target);
        expect(video.stop).not.toHaveBeenCalled();
    });
    it("refuses an unsupported browser, a different tab, a window or monitor without a crop fallback", async () => {
        for (const { video, stream } of [
            tracks("browser"),
            tracks("browser", { restricted: true, refused: true }),
            tracks("window", { restricted: true }),
            tracks("monitor", { restricted: true }),
        ]) {
            await expect(isolateDisplay(stream, raw.target)).rejects.toThrow();
            expect(video.stop).toHaveBeenCalledTimes(1);
        }
    });
    it("permits an explicitly chosen video-only display and tears down every track on unexpected audio", async () => {
        const display = tracks("window");
        expect(await isolateDisplay(display.stream)).toBe(display.video);
        const withAudio = tracks("monitor", { audio: true });
        await expect(isolateDisplay(withAudio.stream)).rejects.toThrow();
        expect(withAudio.audio.stop).toHaveBeenCalledTimes(1);
        expect(withAudio.video.stop).toHaveBeenCalledTimes(1);
    });
});
