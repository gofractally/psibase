// One dedicated App Store decision, independently checked on the final packed
// actions. This is the only shape of a service release. No standing grant,
// caller-supplied service name, or arbitrary actAs action is accepted.
import { bytes, fixedBytes, list, record, u64, u8, utf8, bool } from "../../../../../../external/psio/js/src/index";
import { accountNumber, methodNumber, type PackedAction } from "./transaction";

const Target = record("target", { account: u64 });
const Create = record("newAccount", { name: u64, owner: u64, mode: u8 });
const Auth = record("authCode", { service: u64, hash: fixedBytes(32), vm: u8, version: u8 });
const File = record("CodeFile", { sub: u8, name: utf8 });
const Deploy = record("deploy", { folder: utf8, files: list(File), site: bool });
const Action = record("Action", { sender: u64, service: u64, method: u64, rawData: bytes });
const ActAs = record("actAs", { account: u64, actions: list(Action) });
const Install = record("install", { folder: utf8, expected: utf8, schemas: list(utf8) });
const Release = record("release", { folder: utf8, expected: utf8 });
const Listing = record("list", { folder: utf8, name: utf8, line: utf8, category: utf8 });

export function approvedInstallation(actions: PackedAction[], owner: bigint): boolean {
    if (owner === 0n || (owner & 255n) !== 0n || ![5, 6, 10, 11].includes(actions.length)) return false;
    let i = 0;
    function take(service: string, method: string) {
        const a = actions[i++];
        if (a.sender !== owner || a.service !== accountNumber(service) || a.method !== methodNumber(method))
            throw new Error("Unexpected installation action");
        return a.data;
    }
    function read<T>(codec: { validate(data: Uint8Array): { ok: boolean }; decode(data: Uint8Array): T; encodeChecked(value: T): Uint8Array }, data: Uint8Array): T {
        if (!codec.validate(data).ok) throw new Error("Invalid installation data");
        const value = codec.decode(data);
        const encoded = codec.encodeChecked(value);
        if (encoded.length !== data.length || !encoded.every((b, j) => data[j] === b)) throw new Error("Invalid installation encoding");
        return value;
    }
    try {
        const query = owner + 1n;
        const roles = actions.length >= 10 ? ["service", "query"] : ["service"];
        if (roles.length === 2) {
            if (read(Target, take("accounts", "preapproveAcc")).account !== query) return false;
            const create = read(Create, take("auth-delg", "newAccount"));
            if (create.name !== query || create.owner !== owner || create.mode !== 1) return false;
            if (read(Target, take("http", "registerServer")).account !== query) return false;
        }
        for (const j of roles.keys()) {
            const auth = read(Auth, take("setcode", "authCode"));
            if (auth.service !== owner + BigInt(j) || auth.vm !== 0 || auth.version !== 0 || !auth.hash.some(Boolean)) return false;
        }
        const deploy = read(Deploy, take("ipfs", "deploy"));
        if (deploy.site || deploy.files.length !== roles.length || !deploy.folder.startsWith("/apps/")) return false;
        for (const [j, f] of deploy.files.entries()) if (f.sub !== j || f.name !== "server/" + roles[j] + ".wasm") return false;
        take("packages", "setSchema");
        if (roles.length === 2) {
            const call = read(ActAs, take("auth-delg", "actAs"));
            if (call.account !== query || call.actions.length !== 1) return false;
            const inner = call.actions[0];
            if (inner.sender !== query || inner.service !== accountNumber("packages") || inner.method !== methodNumber("setSchema")) return false;
        }
        const install = read(Install, take("appstore", "install"));
        const release = read(Release, take("appstore", "release"));
        if (install.schemas.length !== roles.length || install.folder !== deploy.folder || release.folder !== deploy.folder ||
            release.expected.length !== 59 || release.expected !== install.expected) return false;
        if (i < actions.length && read(Listing, take("appstore", "list")).folder !== "/site") return false;
        return i === actions.length;
    } catch {
        return false;
    }
}
