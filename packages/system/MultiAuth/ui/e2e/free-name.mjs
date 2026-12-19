// THE NAMES A WALK DRAWS: `freeName`, which ./walk-lib.mjs hands on to the walks. In a file of its own so that what
// it draws can be checked without a chain (../new/account-page/walk-names.test.ts): ./walk-lib.mjs needs one up.
import { isHashed } from "../../../../user/Tokens/ui/e2e/names.mjs";

const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
/**
 * A free name: four characters or more, with a digit. Eight characters, which a name made by an auth service needs.
 * OF THE READABLE KIND unless the walk is asked otherwise (Tokens ui/e2e/names.mjs; gofractally/psibase#2608): an
 * account's number keeps the name's spelling only where the name's code fits it, and which names fit is a matter of
 * their letters: of this shape about four in ten of "w1…" and "w2…" do not fit and are stored hashed. Names drawn at
 * random are drawn until one is of the kind asked for, so that a run does not differ from the next by the kind of
 * its people's names.
 *
 * TWO SWITCHES, each off unless it is `1`, for the walks of what the pages do for a name that is stored hashed:
 *   HASHED_USER=1     the walk's SECOND person (the name drawn under "w2") is one that is stored hashed;
 *   HASHED_ACCOUNT=1  the walk's shared accounts (the names drawn under "sa", "sb", "sc", "sd") are. Such a name is
 *                     TEN characters, two letters more: of eight under "sa" none at all is stored hashed (and under
 *                     "sc" fewer than one in a hundred), of ten more than half are.
 * Which kind a name is, is the tree's own coder's answer (`isHashed`): the same that says "readable".
 */
const SECOND_PERSON = "w2";
const SHARED_ACCOUNTS = ["sa", "sb", "sc", "sd"];
export const freeName = (prefix, env = process.env) => {
    const account = env.HASHED_ACCOUNT === "1" && SHARED_ACCOUNTS.includes(prefix);
    const hashed = account || (env.HASHED_USER === "1" && prefix === SECOND_PERSON);
    for (let i = 0; i < 10000; i += 1) {
        const name = `${prefix}${letters((account ? 8 : 6) - prefix.length)}${Math.floor(Math.random() * 90) + 10}`;
        if (isHashed(name) === hashed) return name;
    }
    throw new Error(`no ${hashed ? "hashed" : "readable"} name was found under ${prefix} in 10000 tries`);
};
