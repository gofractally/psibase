export type PluginCall = (service: string, plugin: string, intf: string, method: string, params: unknown[]) => Promise<unknown>;

/**
 * Signs `account` in to `app` through `host:login`. A token the app holds for
 * the account that is less than a day old is used as it is. Otherwise a new one
 * is minted with the claim of the account's auth service's plugin
 * (`session.login-claim`), asked here so that host:login depends on no auth
 * plugin. If that claim cannot be had, a token that is still usable does.
 *
 * `admin`: `login-for` for an account known to this device, or
 * `adopt-vault-account-for` for one that is to become known.
 */
export const signInTo = async (
    call: PluginCall,
    admin: "login-for" | "adopt-vault-account-for",
    app: string,
    account: string,
): Promise<void> => {
    const resume = (recent: boolean) => call("host", "login", "admin", "resume-for", [app, account, recent]);
    if ((await resume(true)) === true) return;
    let claim: unknown;
    try {
        const found = (await call("accounts", "query", "api", "get-account", [account])) as { authService?: unknown } | undefined;
        const service = found?.authService;
        if (typeof service !== "string" || !service) throw new Error(`There is no account named ${account}.`);
        claim = await call(service, "plugin", "session", "login-claim", [account]);
    } catch (e) {
        if ((await resume(false)) === true) return;
        throw e;
    }
    await call("host", "login", "admin", admin, [app, account, claim ?? undefined]);
};
