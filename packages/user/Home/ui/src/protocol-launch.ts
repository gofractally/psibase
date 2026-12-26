import { isAccountName } from "../../../../shared-ui/lib/account-form.ts";

// The fixed query starts a new navigation even from Home's front page. The
// browser puts the entire protocol URL in the fragment, out of HTTP requests.
// Only construct an invite preview. Deciding whether to join belongs to the game.
export function protocolRoute({ pathname, search, hash, host }: Pick<Location, "pathname" | "search" | "hash" | "host">): string | undefined {
    if (pathname !== "/" || search !== "?psibase-launch") return undefined;
    if (hash.length > 1024 || !hash.startsWith("#")) return "/";
    const payload = hash.slice(1);
    let link: string;
    try {
        link = payload.startsWith("web+psibase:") ? payload : decodeURIComponent(payload);
    } catch {
        return "/";
    }
    // Match the original syntax. A URL parser would silently resolve dot
    // segments or discard whitespace before we could reject them.
    const parts = /^web\+psibase:\/\/cryptopoly\/invite\/([a-z0-9-]+)\.([0-9a-f]{12})(?:\?network=([a-z0-9.-]+(?:(?::|%3[Aa])[0-9]+)?))?$/.exec(link);
    if (!parts || !isAccountName(parts[1])) return "/";
    const [, inviter, code, network] = parts;
    if (network !== undefined && network.replace(/%3a/i, ":") !== host) return "/";
    return "/@cryptopoly/#invite=" + inviter + "." + code;
}
