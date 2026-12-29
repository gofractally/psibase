// THE ARRIVAL: where the new account lands in Home, and what the address
// says (gofractally/psibase#2532):
//
//   /?welcome=<inviter>&invite=<id>[&next=<app>/<page in the app>]
//
// `next` is WHERE THE PERSON WAS GOING before they signed up. It is never
// taken from the invite's link: not from its query, not from its fragment.
// An invite's link is anybody's to write. It comes from the node's sign-up
// service alone (x-signup, `GET /arrival?invite=<id>`), which kept it with
// the sign-up that made THIS invite and tells it only to the browser that
// began that sign-up (its cookie). An invite an account made for a friend
// has none.
//
// The service checked the destination's shape and wrote it as one query
// value; this page writes it as it is given, after seeing that it is one
// value and nothing more. Home decides what to do with it.

/** An app's account name, `/`, and what one percent-encoded query value is made of. */
const NEXT = /^(?=[a-z0-9-]{1,24}(?:\/|$))[a-z][a-z0-9]*(?:-[a-z0-9]+)*\/[A-Za-z0-9._~/%-]*$/;

/** The destination the sign-up service answered with, if it is one value of a query; or nothing. */
export const writtenNext = (said: unknown): string | undefined => {
    const next = typeof said === "object" && said !== null ? (said as { next?: unknown }).next : undefined;
    return typeof next === "string" && next.length <= 1536 && NEXT.test(next) ? next : undefined;
};

/** The page in Home the account arrives at. */
export const arrivalPath = (inviter: string, id: string, next?: string): string =>
    `/?${new URLSearchParams({ welcome: inviter, invite: id })}${next === undefined ? "" : `&next=${next}`}`;

/**
 * THE VAULT'S WINDOW for this sign-up: the address the person's press opens, where the account's keys are made.
 * `otherWay`: they pressed "Other options", and the vault's page asks for the account's secret key in place of a
 * passkey, at once (`other=1`; Vault passkey/secret-key.ts). The key is typed there and nowhere else: this page
 * has no field for it. Without that press the address is what it always was.
 */
export const vaultWindow = (vault: string, name: string, path: string, back: string, otherWay = false): string =>
    `${vault}/passkey.html?${new URLSearchParams({ do: "invite", account: name, app: "home", path, return: back, ...(otherWay ? { other: "1" } : {}) })}`;

/**
 * WHAT THE PAGE SAYS OF THE WAY THE PERSON CHOSE, where something of it fails or is left to do: a passkey, or
 * (`otherWay`) the account's secret key typed in its place. A person who pressed "Other options" is told nothing of
 * a passkey they never asked for.
 */
export const wayWords = (otherWay: boolean): { noWindow: string; cancelled: string; unsupported: string; signIn: string } =>
    otherWay
        ? {
              noWindow: "Your browser did not open the window where the secret key is typed. Allow pop-ups for this page and press again.",
              cancelled: "The secret key was not given. Press again when you are ready.",
              unsupported: "This browser could not make the account's keys from the secret key. Try a current Safari, Chrome, Edge or Firefox.",
              signIn: 'Your account is made. Sign in with your secret key, under "Other options".',
          }
        : {
              noWindow: "Your browser did not open the window where the passkey is made. Allow pop-ups for this page and press again.",
              cancelled: "The passkey was not made. Press again when you are ready.",
              unsupported: "This browser could not make a passkey. Try a current Safari, Chrome, Edge or Firefox, on a device with a screen lock.",
              signIn: "Your account is made. Sign in with the passkey you just made.",
          };

/** Asks the sign-up service at `origin` what the arrival of invite `id` carries. Nothing, whatever goes wrong. */
export const askNext = async (origin: string, id: string, ask: typeof fetch = fetch): Promise<string | undefined> => {
    if (!/^[0-9a-z]{1,7}$/.test(id)) return undefined;
    try {
        // (With this browser's cookies for the service: the one of the sign-up that made the invite is what it answers to.)
        const reply = await ask(`${origin}/arrival?invite=${id}`, { credentials: "include", cache: "no-store", signal: AbortSignal.timeout(5000) });
        return reply.ok ? writtenNext(await reply.json()) : undefined;
    } catch {
        return undefined;
    }
};
