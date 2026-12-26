import { readFileSync } from "node:fs";
import { join } from "node:path";
import * as vitest from "vitest";
import { act } from "react";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
export { act };
export const spyOn = vitest.vi.spyOn;
export const restoreTimers = () => vitest.vi.restoreAllMocks();
export const settle = async () => {
    for (let turn = 0; turn < 5; turn++) await act(async () => void (await Promise.resolve()));
};

export const suite = () => vitest;
export const fixture = (name: string) =>
    new Uint8Array(readFileSync(join(__dirname, "tests", "fixtures", name + ".bin")));
export const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");
