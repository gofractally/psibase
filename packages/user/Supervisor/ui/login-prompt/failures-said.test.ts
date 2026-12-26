// THE LOGIN PROMPT SAYS A FAILURE AS A FAILURE, drawn in happy-dom: the prompt's own page as it is
// (packages/user/Host/LoginPrompt/ui/src/main.tsx: its router, its queries and its three prompts), with the shared
// forms it is made of as they are. What is played: the supervisor's `functionCall` (every call of a plugin that the
// page makes), the network's name, and the card, the picture and the "save your key" step around the forms.
// The test is here because the prompt's page has no test tools of its own (see vitest.config.mts).
//
// THE FAULTS THIS HOLDS OFF. The prompt's plugin (host:login-prompt/api) answers a failure as an error since its
// `can-create-account` and `connect-account` have a `result`, and the invite plugin behind them answers a read of
// the invite that FAILED as an error and no longer by stopping. On the page:
//   - A CHECK THAT FAILED READ AS "NO": `canCreate` was `false` wherever the check failed, and "Create account" said
//     "Cannot create account ... you must either be logged in ... or have an active invite", for an invite that
//     nobody had read.
//   - A SIGN-IN THAT DID NOT HAPPEN was "There was an error logging in. Please try again." in the accounts' place,
//     or "Check your private key" under a key that had just been taken.
//   - AN ACCOUNT THAT WAS NOT CREATED was "An unknown error occurred".
//   - "YOU WERE NOT SIGNED IN." SAID TO A PERSON WHO WAS: the sign-in and the invite's acceptance were one call, and
//     a call that fails keeps what it wrote outside its transaction. An acceptance that failed, in the plugin or when
//     its transaction was sent, failed that call with the log-in standing. They are two calls now (`connect-account`,
//     then `accept-invite`), made in one place for the page's three roads (LoginPrompt ui hooks/use-sign-in.ts).
// Held here: the page says in its own sentence what did not happen, ONCE, and the reason follows as it came; the
// reason never stands alone; a failed check offers to be tried again; a prompt whose sign-in did not happen is
// not finished; and a person who is signed in is told so where the invite was not accepted, with "Try again" and
// "Continue".
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { PluginError } from "@psibase/common-lib";

type Call = { service: string; plugin: string; method: string; params: unknown[] };

/** The played supervisor: what each call answers (in order, the last answer staying), what was asked, which accounts there are. */
const played = vi.hoisted(() => ({ says: new Map<string, unknown[]>(), asked: [] as string[], accounts: new Set<string>() }));
vi.mock("@shared/lib/supervisor", () => ({
    supervisor: {
        functionCall: async ({ service, plugin, method, params }: Call) => {
            const call = `${service}:${plugin}/${method}`;
            played.asked.push(call);
            if (call === "accounts:query/getAccount") return played.accounts.has(String(params[0])) ? { accountNum: "7", authService: "auth-sig" } : undefined;
            const answers = played.says.get(call) ?? [];
            const answer = answers.length > 1 ? answers.shift() : answers[0];
            if (answer instanceof Error) throw answer;
            return typeof answer === "function" ? (answer as (params: unknown[]) => unknown)(params) : answer;
        },
    },
}));
vi.mock("@shared/hooks/use-branding", () => ({ useBranding: () => ({ data: "psibase" }) }));
// (The card and the picture around the forms, and the step that shows the new key, are not what is tested: each is a plain box.)
vi.mock("@shared/components/branded-glowing-card", async () => {
    const { createElement } = await import("react");
    return { BrandedGlowingCard: ({ children }: { children: unknown }) => createElement("div", { id: "card" }, children as never) };
});
vi.mock("@shared/components/avatar", () => ({ Avatar: () => null }));
vi.mock("@shared/components/account-key/save-key-step", async () => {
    const { createElement } = await import("react");
    return { SaveKeyStep: ({ onContinue }: { onContinue: () => void }) => createElement("button", { id: "key-saved", type: "button", onClick: onContinue }, "I saved it") };
});
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
// (A test waits up to 4 seconds for each thing it expects to be drawn, and for some of them one after another.)
vi.setConfig({ testTimeout: 30000 });

const CAN_CREATE = "host:login-prompt/canCreateAccount";
const CREATE = "host:login-prompt/createAccount";
const CONNECT = "host:login-prompt/connectAccount";
const ACCEPT = "host:login-prompt/acceptInvite";
const IMPORT = "host:login-prompt/importExisting";
const ACCOUNTS = "host:login-prompt/getAllAccounts";
/** Where the supervisor shows each prompt. */
const AT = { connect: "/plugin/web/prompt/connect", import: "/plugin/web/prompt/import", create: "/plugin/web/prompt/create" } as const;

/** The words a read of the invite failed with, as the invite plugin's error says them; and a log-in's. */
const DOWN = "Graphql error: the node answered 503: the node is starting";
const NO_LOGIN = "Account not found: alice123";
/** A plugin's error as the page's call is rejected with it. */
const failing = (words: string, service = "invite") => new PluginError({ service, plugin: "plugin" }, words);
const says = (call: string, ...answers: unknown[]) => played.says.set(call, answers);
const asked = (call: string) => played.asked.filter((one) => one === call).length;

/** How often the prompt told the supervisor that it is finished (common-lib `prompt.finished()`: a message to the frame above). */
let told: ReturnType<typeof vi.spyOn>;
const finished = () => told.mock.calls.filter(([message]: unknown[]) => message === "finished").length;

beforeEach(() => {
    played.says.clear();
    played.asked.length = 0;
    played.accounts.clear();
    told = vi.spyOn(window, "postMessage").mockImplementation(() => undefined);
});
afterEach(() => {
    document.body.innerHTML = "";
    vi.restoreAllMocks();
});

/** Opens the prompt's page at `path`, anew: its own entry, with its own router and its own queries. */
const open = async (path: string) => {
    vi.resetModules();
    document.body.innerHTML = '<div id="root"></div>';
    window.history.replaceState(null, "", path);
    await act(async () => {
        await import("../../../Host/LoginPrompt/ui/src/main");
    });
};
/** Waits, a little at a time and each time letting React draw, until `holds` does: at most 4 seconds. */
const until = async (holds: () => boolean) => {
    for (let waited = 0; waited < 4000 && !holds(); waited += 20) await act(async () => new Promise<void>((done) => setTimeout(done, 20)));
};
/** Types `value` into a field React holds, as a person's keys do. */
const type = async (input: HTMLInputElement, value: string) =>
    act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
/** Presses a button that is there. (One that is not there is not pressed: what the test waits for next then does not come.) */
const press = async (button: HTMLElement | null | undefined) => act(async () => button?.click());
/** The button a person reads these words on: in the dialog that is open, where one is named. */
const buttonSaying = (words: string, within: "the page" | "the dialog" = "the page") =>
    [...(within === "the dialog" ? (dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? []) : document.querySelectorAll<HTMLButtonElement>("button"))].find((button) => (button.textContent ?? "").trim() === words);
const pathname = () => window.location.pathname;
const drawn = (words: string) => (document.body.textContent ?? "").includes(words);

/** The dialog that is open, and what it is called and described by (what a screen reader is told, and what a person reads). */
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]');
const named = (by: string) => {
    const id = dialog()?.getAttribute(by);
    return id ? (document.getElementById(id)?.textContent ?? null) : null;
};
const dialogSays = () => ({ said: named("aria-labelledby"), because: named("aria-describedby") });
/** The note of what did not happen: its lines, in order. */
const note = () => [...document.querySelectorAll('[role="alert"] p')].map((line) => line.textContent ?? "");

const fields = () => [...document.querySelectorAll<HTMLInputElement>("form input")];
const nameField = () => fields().find((field) => (field.getAttribute("type") ?? "text") === "text")!;
const keyField = () => fields().find((field) => field.getAttribute("type") === "password")!;
const submit = () => document.querySelector<HTMLButtonElement>('form button[type="submit"]')!;
/** Fills the form that is drawn (a name, and a key where it has a key's field) and presses its own button once the form lets it be pressed. */
const send = async (name: string, key?: string) => {
    await until(() => nameField() !== undefined);
    await type(nameField(), name);
    if (key !== undefined) await type(keyField(), key);
    await until(() => !submit().disabled);
    await press(submit());
};
/** Presses "Create account" once the check is over and the page shows it. */
const pressCreateAccount = async () => {
    await until(() => buttonSaying("Create account") !== undefined);
    await press(buttonSaying("Create account"));
};

describe("whether an account can be created here: a check that failed is not \"no\"", () => {
    it("asks once: a check that failed is not asked again unseen while \"Create account\" is held back", async () => {
        says(CAN_CREATE, failing(DOWN));
        await open(AT.import);
        await until(() => buttonSaying("Create account") !== undefined);
        expect([buttonSaying("Create account") !== undefined, asked(CAN_CREATE)]).toEqual([true, 1]);
    });
    it("says that the check failed, then the reason as it came, and not that no account can be created", async () => {
        says(CAN_CREATE, failing(DOWN));
        await open(AT.import);
        await pressCreateAccount();
        await until(() => dialog() !== null);
        expect(dialogSays()).toEqual({ said: "Could not check if you can create an account", because: DOWN });
    });
    it("says the one sentence alone where the check failed with no words", async () => {
        says(CAN_CREATE, new Error(""));
        await open(AT.import);
        await pressCreateAccount();
        await until(() => dialog() !== null);
        expect(dialogSays()).toEqual({ said: "Could not check if you can create an account", because: null });
    });
    it("offers to try again: a check that then answers yes goes on to the form", async () => {
        says(CAN_CREATE, failing(DOWN), true);
        await open(AT.import);
        await pressCreateAccount();
        await until(() => dialog() !== null);
        await press(buttonSaying("Try again", "the dialog"));
        await until(() => document.querySelector("#create-account-form") !== null);
        expect([pathname(), document.querySelector("#create-account-form") !== null, dialog()]).toEqual([AT.create, true, null]);
    });
    it("stays said where the check fails again, with the reason it failed with now", async () => {
        says(CAN_CREATE, failing(DOWN), failing("the node answered 401"));
        await open(AT.import);
        await pressCreateAccount();
        await until(() => dialog() !== null);
        await press(buttonSaying("Try again", "the dialog"));
        await until(() => dialogSays().because === "the node answered 401");
        expect([dialogSays(), pathname(), asked(CAN_CREATE)]).toEqual([{ said: "Could not check if you can create an account", because: "the node answered 401" }, AT.import, 2]);
    });
    it("says \"Cannot create account\" where the check, tried again, answers no: the answer, and no failure", async () => {
        says(CAN_CREATE, failing(DOWN), false);
        await open(AT.import);
        await pressCreateAccount();
        await until(() => dialog() !== null);
        await press(buttonSaying("Try again", "the dialog"));
        await until(() => dialogSays().said === "Cannot create account");
        expect([dialogSays().said, pathname()]).toEqual(["Cannot create account", AT.import]);
    });
    it("says \"Cannot create account\" at once where the check answered no", async () => {
        says(CAN_CREATE, false);
        await open(AT.import);
        await pressCreateAccount();
        await until(() => dialog() !== null);
        expect(dialogSays().said).toBe("Cannot create account");
    });
    it("goes on to the form at once where the check answered yes", async () => {
        says(CAN_CREATE, true);
        await open(AT.import);
        await pressCreateAccount();
        await until(() => pathname() === AT.create);
        expect([pathname(), dialog()]).toEqual([AT.create, null]);
    });
});

describe("a sign-in that did not happen is said, and the prompt is not finished", () => {
    /** The account a person presses in "Choose an account". */
    const account = (name: string) => buttonSaying(name);

    it("\"Choose an account\": the page's sentence over the accounts, which stay, then the reason as it came", async () => {
        says(ACCOUNTS, ["alice123"]);
        says(CONNECT, failing(NO_LOGIN, "transact"));
        await open(AT.connect);
        await until(() => account("alice123") !== undefined);
        await press(account("alice123"));
        await until(() => note().length > 0);
        expect({ note: note(), accounts: account("alice123") !== undefined, finished: finished() }).toEqual({ note: ["You were not signed in.", NO_LOGIN], accounts: true, finished: 0 });
    });
    it("\"Choose an account\": pressed again and let in, the note is gone and the prompt is finished, once", async () => {
        says(ACCOUNTS, ["alice123"]);
        says(CONNECT, failing(NO_LOGIN, "transact"), null);
        await open(AT.connect);
        await until(() => account("alice123") !== undefined);
        await press(account("alice123"));
        await until(() => note().length > 0);
        await press(account("alice123"));
        await until(() => finished() > 0 && note().length === 0);
        expect({ note: note(), finished: finished(), asked: asked(CONNECT) }).toEqual({ note: [], finished: 1, asked: 2 });
    });
    it("\"Sign in\": after a key that was taken, the sentence and the reason; the key is not blamed", async () => {
        played.accounts.add("alice123");
        says(CAN_CREATE, true);
        says(IMPORT, null);
        says(CONNECT, failing(NO_LOGIN, "transact"));
        await open(AT.import);
        await send("alice123", "QUJD");
        await until(() => note().length > 0);
        expect({ note: note(), keyBlamed: drawn("Check your private key"), finished: finished() }).toEqual({ note: ["You were not signed in.", NO_LOGIN], keyBlamed: false, finished: 0 });
    });
    it("\"Sign in\": a key that was NOT taken is said under the key as it was, and no sign-in is tried with it", async () => {
        played.accounts.add("alice123");
        says(CAN_CREATE, true);
        says(IMPORT, failing("Key cannot authorize account: alice123", "host"));
        await open(AT.import);
        await send("alice123", "QUJD");
        await until(() => drawn("Check your private key"));
        expect({ keyBlamed: drawn("Check your private key"), note: note(), asked: asked(CONNECT), finished: finished() }).toEqual({ keyBlamed: true, note: [], asked: 0, finished: 0 });
    });
    it("\"Sign in\": let in, the prompt is finished, once", async () => {
        played.accounts.add("alice123");
        says(CAN_CREATE, true);
        says(IMPORT, null);
        says(CONNECT, null);
        await open(AT.import);
        await send("alice123", "QUJD");
        await until(() => finished() > 0);
        expect({ note: note(), finished: finished() }).toEqual({ note: [], finished: 1 });
    });
});

describe("the invite is accepted after the sign-in, as a call of its own: a person who is signed in is told so", () => {
    const account = (name: string) => buttonSaying(name);
    const SIGNED_IN = "You are signed in. The invite was not accepted.";
    /** The sign-in and the acceptance, in the order the page asked for them. */
    const order = () => played.asked.filter((call) => call === CONNECT || call === ACCEPT);
    /** "Choose an account", with the sign-in going through and the acceptance answering `accepting` (in order). Waits for the note. */
    const chosen = async (...accepting: unknown[]) => {
        says(ACCOUNTS, ["alice123"]);
        says(CONNECT, null);
        says(ACCEPT, ...accepting);
        await open(AT.connect);
        await until(() => account("alice123") !== undefined);
        await press(account("alice123"));
        await until(() => note().length > 0);
    };

    it("let in: the acceptance is asked for once, after the sign-in, and then the prompt is finished", async () => {
        says(ACCOUNTS, ["alice123"]);
        says(CONNECT, null);
        await open(AT.connect);
        await until(() => account("alice123") !== undefined);
        await press(account("alice123"));
        await until(() => finished() > 0);
        expect({ order: order(), finished: finished() }).toEqual({ order: [CONNECT, ACCEPT], finished: 1 });
    });
    it("a sign-in that did not happen asks for no acceptance", async () => {
        says(ACCOUNTS, ["alice123"]);
        says(CONNECT, failing(NO_LOGIN, "transact"));
        await open(AT.connect);
        await until(() => account("alice123") !== undefined);
        await press(account("alice123"));
        await until(() => note().length > 0);
        expect(asked(ACCEPT)).toBe(0);
    });
    it("\"Choose an account\": signed in and not accepted is said so, with the reason and the two presses; the prompt is not finished by itself", async () => {
        await chosen(failing(DOWN));
        expect({ note: note(), presses: [buttonSaying("Try again") !== undefined, buttonSaying("Continue") !== undefined], finished: finished() }).toEqual({ note: [SIGNED_IN, DOWN], presses: [true, true], finished: 0 });
    });
    it("\"Try again\" asks for the acceptance once more and not for the sign-in; let in, the note is gone and the prompt is finished, once", async () => {
        await chosen(failing(DOWN), null);
        await press(buttonSaying("Try again"));
        await until(() => finished() > 0 && note().length === 0);
        expect({ note: note(), order: order(), finished: finished() }).toEqual({ note: [], order: [CONNECT, ACCEPT, ACCEPT], finished: 1 });
    });
    it("\"Try again\" that fails again stays said, with the reason it failed with now; the prompt is not finished", async () => {
        await chosen(failing(DOWN), failing("the node answered 401"));
        await press(buttonSaying("Try again"));
        await until(() => note()[1] === "the node answered 401");
        expect({ note: note(), finished: finished() }).toEqual({ note: [SIGNED_IN, "the node answered 401"], finished: 0 });
    });
    it("\"Continue\" finishes the prompt, once, and asks for nothing more", async () => {
        await chosen(failing(DOWN));
        await press(buttonSaying("Continue"));
        await until(() => finished() > 0);
        await press(buttonSaying("Continue"));
        expect({ order: order(), finished: finished() }).toEqual({ order: [CONNECT, ACCEPT], finished: 1 });
    });
    it("\"Sign in\" with a key: signed in and not accepted is said so; the key is not blamed, the prompt not finished", async () => {
        played.accounts.add("alice123");
        says(CAN_CREATE, true);
        says(IMPORT, null);
        says(CONNECT, null);
        says(ACCEPT, failing(DOWN));
        await open(AT.import);
        await send("alice123", "QUJD");
        await until(() => note().length > 0 || drawn("Check your private key"));
        expect({ note: note(), keyBlamed: drawn("Check your private key"), finished: finished() }).toEqual({ note: [SIGNED_IN, DOWN], keyBlamed: false, finished: 0 });
    });
    it("a new account's last step: signed in and not accepted is said over the step; the key is not blamed, the prompt not finished", async () => {
        says(CREATE, (params: unknown[]) => (played.accounts.add(String(params[0])), "a key"));
        says("host:login/importExisting", null);
        says(CONNECT, null);
        says(ACCEPT, failing(DOWN));
        await open(AT.create);
        await send("alice123");
        await until(() => document.querySelector("#key-saved") !== null);
        await press(document.querySelector<HTMLElement>("#key-saved")!);
        await until(() => document.querySelector("#import-account-form") !== null);
        await send("alice123", "QUJD");
        await until(() => note().length > 0 || drawn("Check your private key"));
        expect({ note: note(), keyBlamed: drawn("Check your private key"), finished: finished() }).toEqual({ note: [SIGNED_IN, DOWN], keyBlamed: false, finished: 0 });
    });
});

describe("an account that was not created is said", () => {
    /** The lines the form shows now that it did not show at `before`. */
    const lines = () => [...document.querySelectorAll("form p")].map((line) => line.textContent ?? "");
    const newLines = (before: string[]) => lines().filter((line) => !before.includes(line));
    /** Sends the name, and waits for what the form then says. */
    const refused = async (name: string) => {
        await open(AT.create);
        await until(() => nameField() !== undefined);
        const before = lines();
        await send(name);
        await until(() => newLines(before).length > 0);
        return newLines(before);
    };

    it("under the name: the page's sentence, then the reason as it came", async () => {
        says(CREATE, failing(DOWN));
        expect(await refused("alice123")).toEqual(["The account was not created.", DOWN]);
    });
    it("in the sentence alone where the failure came with no words", async () => {
        says(CREATE, new Error(""));
        expect(await refused("alice123")).toEqual(["The account was not created."]);
    });
    it("in the page's own words for a name the plugin refuses, as it was", async () => {
        says(CREATE, failing("Invalid account name"));
        expect(await refused("alice123")).toEqual(["This account name is not available"]);
    });
    it("and where it was created but the sign-in after it did not happen: said over the step, the key not blamed, the prompt not finished", async () => {
        says(CREATE, (params: unknown[]) => (played.accounts.add(String(params[0])), "a key"));
        says("host:login/importExisting", null);
        says(CONNECT, failing(NO_LOGIN, "transact"));
        await open(AT.create);
        await send("alice123");
        await until(() => document.querySelector("#key-saved") !== null);
        await press(document.querySelector<HTMLElement>("#key-saved")!);
        await until(() => document.querySelector("#import-account-form") !== null);
        await send("alice123", "QUJD");
        await until(() => note().length > 0 || drawn("Check your private key"));
        expect({ note: note(), keyBlamed: drawn("Check your private key"), finished: finished() }).toEqual({ note: ["You were not signed in.", NO_LOGIN], keyBlamed: false, finished: 0 });
    });
});
