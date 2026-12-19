// Keep MethodNumber text on the PSIO codec used by service dispatch. The
// empty string represents the null value in queries. An action needs a name.
import { methodToNumber, numberToMethod } from "../../../../../external/psio/js/src/compress-name.ts";

export const methodNumber = (name: string): bigint => {
    const value = typeof name === "string" ? methodToNumber(name) : 0n;
    if (value === 0n && name !== "") throw new Error("Invalid method name");
    return value;
};

export const methodName = (value: bigint): string => {
    const name = numberToMethod(value);
    if (name === "" && value !== 0n) throw new Error("Invalid method number");
    return name;
};

export const actionMethod = (method: string | bigint): bigint => {
    const value = typeof method === "bigint" ? method : methodNumber(method);
    if (value === 0n) throw new Error("Missing action method");
    if (typeof method === "bigint") methodName(value);
    return value;
};
