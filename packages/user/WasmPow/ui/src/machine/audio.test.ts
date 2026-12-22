import { afterEach, describe, expect, it, vi } from "vitest";
import { MachineAudio } from "./audio";

afterEach(() => vi.unstubAllGlobals());

function speaker() {
    const started = vi.fn();
    const disconnect = vi.fn();
    const close = vi.fn(async () => {});
    const parameter = {
        setValueAtTime: vi.fn(),
        exponentialRampToValueAtTime: vi.fn(),
        linearRampToValueAtTime: vi.fn(),
        setTargetAtTime: vi.fn(),
        cancelScheduledValues: vi.fn(),
    };
    class Context {
        currentTime = 0;
        sampleRate = 8000;
        close = close;
        createBuffer = (_channels: number, length: number) => {
            const samples = new Float32Array(length);
            return { getChannelData: () => samples, sampleRate: this.sampleRate };
        };
        createGain = () => ({ context: this, gain: { ...parameter }, connect: vi.fn(), disconnect });
        createBufferSource = () => ({
            context: this, playbackRate: parameter, connect: vi.fn(), start: started, stop: vi.fn(),
        });
    }
    vi.stubGlobal("AudioContext", Context);
    return { started, disconnect, close };
}

describe("machine sound", () => {
    it("cuts off every effect and keeps automatic pulls quiet until unmuted", () => {
        const output = speaker();
        const audio = new MachineAudio();
        audio.unlock();
        audio.pull();
        audio.start();
        audio.click(0);
        audio.win(25);
        expect(output.started).toHaveBeenCalledTimes(6);
        audio.setMuted(true);
        expect(output.disconnect).toHaveBeenCalledOnce();
        expect(output.close).toHaveBeenCalledOnce();
        audio.unlock();
        audio.pull();
        audio.start();
        audio.click(1);
        audio.win(1000);
        expect(output.started).toHaveBeenCalledTimes(6);

        audio.setMuted(false);
        expect(output.started).toHaveBeenCalledTimes(6);
        audio.start();
        expect(output.started).toHaveBeenCalledTimes(9);
        audio.dispose();
    });

    it("restores the saved preference before a new machine can make sound", () => {
        const saved = new Map();
        vi.stubGlobal("localStorage", { getItem: saved.get.bind(saved), setItem: saved.set.bind(saved) });
        const output = speaker();
        new MachineAudio().setMuted(true);
        const audio = new MachineAudio();
        expect(audio.isMuted).toBe(true);
        audio.unlock();
        audio.pull();
        expect(output.started).not.toHaveBeenCalled();
        audio.setMuted(false);
        expect(new MachineAudio().isMuted).toBe(false);
        audio.dispose();
    });

    it("still toggles when the browser blocks storage and Web Audio", () => {
        const denied = () => { throw new Error("Storage disabled"); };
        vi.stubGlobal("localStorage", { getItem: denied, setItem: denied });
        vi.stubGlobal("AudioContext", undefined);
        const audio = new MachineAudio();
        audio.setMuted(true);
        expect(audio.isMuted).toBe(true);
        audio.setMuted(false);
        expect(audio.isMuted).toBe(false);
    });
});
