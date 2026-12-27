// The codec is independent of the window, dock and broker. PsiDE and a live
// page can use the same plugin schema and the same binary call convention.
import { PsszSchema, type IrAnyType, type PsszMethod } from "../../../../../../../external/psio/js/src/pssz";
import { fromHex, toHex } from "../../../../../../../external/psio/js/src/hex";

// Reserved by Supervisor. This hint does not come from the plugin.
const text = { Custom: { id: "utf8", type: { List: { Int: { bits: 8, isSigned: false } } } } };
const requestWaiting = () => new PsszSchema({
    RequestWaiting: { Object: { route: text, request: text, asker: text, origin: text } },
}).type("RequestWaiting");

export interface PackedPlugin {
    encode(method: string, args: object): Uint8Array;
    decode(method: string, result: Uint8Array, args?: object | boolean): unknown;
    event(name: string, data: Uint8Array, binary?: boolean): unknown;
}

/** Preserve the existing TypeScript byte convention at the page boundary.
 * A request with byte arguments receives byte results. No marker, string
 * representation or argument side table crosses the window boundary. */
export function binaryArguments(args: unknown): boolean {
    if (args instanceof Uint8Array) return true;
    if (args === null || typeof args !== "object") return false;
    if (Array.isArray(args)) return args.some(binaryArguments);
    return Object.values(args).some(binaryArguments);
}

// Legacy page types use decimal strings above MAX_SAFE_INTEGER and hex for
// byte values. Only convert strings where the schema actually declares these
// types, never based on their spelling. The PSSZ codec checks all constraints.
function adapters(schema: PsszSchema) {
    const types = new Map(schema.ir.types.map(t => [t.name, t.type]));
    const adapters = new Map<IrAnyType, (value: unknown) => unknown>();
    function input(ir: IrAnyType): (value: unknown) => unknown {
        const known = adapters.get(ir);
        if (known) return known;
        const t = ir.value;
        // Install a forwarding function before walking recursive records.
        let convert: (v: unknown) => unknown = v => v;
        adapters.set(ir, value => convert(value));
        switch (t.type) {
            case "Type":
                convert = input(types.get(t.value.type)!);
                break;
            case "Custom":
                if (t.value.id === "json") throw Error("Packed plugin methods cannot carry JSON.");
                if (t.value.id === "hex")
                    convert = v => typeof v === "string" ? fromHex(v) : v;
                else if (!["bool", "utf8", "string"].includes(t.value.id))
                    convert = input(t.value.type);
                break;
            case "Int":
                if (t.value.bits >= 64)
                    convert = v => typeof v === "string" && /^-?(0|[1-9][0-9]{0,77})$/.test(v) ? BigInt(v) : v;
                break;
            case "Option": {
                const child = input(t.value.type);
                convert = v => v == null ? v : child(v);
                break;
            }
            case "Enum":
            case "Nested":
                convert = input(t.value.type);
                break;
            case "Array":
            case "List":
            case "BoundedList": {
                const child = input(t.value.type);
                convert = v => Array.isArray(v) ? v.map(child) : v;
                break;
            }
            case "Tuple": {
                const fields = t.value.members.map(input);
                convert = v => Array.isArray(v) ? v.map((item, i) => fields[i] ? fields[i](item) : item) : v;
                break;
            }
            case "Struct":
            case "Object": {
                const fields = new Map(t.value.members.map(m => [m.name, input(m.type)]));
                convert = v => {
                    if (!v || typeof v !== "object" || Array.isArray(v) || ArrayBuffer.isView(v)) return v;
                    const result: Record<string, unknown> = {...v};
                    for (const [key, adapt] of fields) if (Object.hasOwn(result, key)) result[key] = adapt(result[key]);
                    return result;
                };
                break;
            }
            case "Variant": {
                const alternatives = new Map(t.value.members.map(m => [m.name, input(m.type)]));
                convert = v => {
                    if (!v || typeof v !== "object" || !("type" in v) || typeof v.type !== "string" || !("value" in v)) return v;
                    const adapt = alternatives.get(v.type);
                    return adapt ? {type: v.type, value: adapt(v.value)} : v;
                };
                break;
            }
        }
        adapters.set(ir, convert);
        return convert;
    }
    return input;
}

function pageValue(value: unknown, binary: boolean): unknown {
    if (typeof value === "bigint") return Number.isSafeInteger(Number(value)) ? Number(value) : value.toString();
    if (value instanceof Uint8Array) return binary ? value : toHex(value);
    if (value !== null && typeof value === "object") {
        // These plain records and arrays belong to the reader. Reuse them.
        const fields = value as Record<string, unknown>;
        for (const key of Object.keys(fields)) fields[key] = pageValue(fields[key], binary);
    }
    return value;
}

/** Compile once for the current plugin session. Events are the arguments
 * of the plugin's .events interface, independent of equally named calls. */
export function packedPlugin(source: Uint8Array): PackedPlugin {
    const schema = PsszSchema.decode(source);
    const valid = schema.validate();
    if (!valid.ok) throw valid.error;
    const input = adapters(schema);
    const calls = new Map<string, PsszMethod>();
    const events = new Map<string, PsszMethod>();
    for (const name of schema.interfaceNames) {
        const methods = name.endsWith(".events") ? events : calls;
        for (const method of schema.interface(name).methods) {
            if (methods.has(method.name)) throw Error("Ambiguous plugin method " + method.name);
            methods.set(method.name, method);
            input(method.argsIr);
            if (method.func.result) input(method.func.result);
        }
    }
    const lookup = (methods: Map<string, PsszMethod>, name: string) => {
        const method = methods.get(name);
        if (!method) throw Error("Unknown plugin method " + name);
        return method;
    };
    return {
        encode(name, args) {
            const method = lookup(calls, name);
            return method.args.encodeChecked(input(method.argsIr)(args));
        },
        decode(name, bytes, args) {
            const method = lookup(calls, name);
            const value = method.resultFromPssz(bytes, {rejectUnknown: true});
            return method.result ? pageValue(value, typeof args === "boolean" ? args : binaryArguments(args)) : null;
        },
        event(name, bytes, binary = false) {
            if (name === "host:request-waiting") return requestWaiting().decode(bytes, {rejectUnknown: true});
            return pageValue(lookup(events, name).args.decode(bytes, {rejectUnknown: true}), binary);
        },
    };
}
