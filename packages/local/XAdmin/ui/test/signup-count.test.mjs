// "Enough for about N new people" on Create's summary: the sign-up service's own rule, said before there is a chain.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { CHOICE_DEFAULTS, GIFT_MOST, OPENING_DEFAULTS, OPENING_MOST, PRODUCER_STARTS_WITH, signupChoices } from "../src/lib/boot-opening.ts";
import { INVITE_TERMS, invitationsCovered } from "../src/lib/signup-count.ts";

const source = (path) => readFileSync(new URL(`../../../../../${path}`, import.meta.url), "utf8");
const PSI = 10_000n;

// THE RULE AND WHAT THE TWO AMOUNTS ARE MADE OF, read from the services' sources. The amounts themselves are the
// chain's prices at its start and are in no source: the production walk holds them to the running service.
// (The faults: the service's rule changed (another divisor, the cap taken away or made of something else) and the
// page still counting the old way; the sizes an invitation is priced by changed and the page's two amounts left.)
test("the page's rule is the service's, as its source has it; the amounts are made of what the sources still say", () => {
    const signup = source("packages/local/XSignup/src/XSignup.cpp");
    const tell = signup.slice(signup.indexOf("void tellFunds("), signup.indexOf("struct ConfigInput"));
    for (const line of [
        "auto fuel = held.fuel + held.escrow;",
        "auto each = terms->fuel + terms->gift + terms->cost;",
        "auto covers      = (balance + deposit) / each;",
        "if (terms->cost)",
        "covers = std::min(covers, fuel / terms->cost);",
        "info.covers = covers;",
    ])
        assert.ok(tell.includes(line), `x-signup's tellFunds no longer has: ${line}`);
    // (The fuel an invitation gives where the node's setting names none, and what the invite service keeps.)
    assert.match(signup, /config\.fuel \? unitsOf\(\*config\.fuel, terms\.precision\)\s*: std::optional\{to<VirtualServer>\(\)\.std_buffer_cost\(\)\.value\}/);
    assert.match(signup, /terms\.cost = to<Invite>\(\)\.getGiftCost\(\)\.value;/);
    const invite = source("packages/user/Invite/src/Invite.cpp");
    const cost = invite.slice(invite.indexOf("Quantity Invite::getGiftCost()"));
    assert.match(cost, /GIFT_NET_BYTES\s*=\s*1024;/);
    assert.match(cost, /GIFT_CPU_NS\s*=\s*20000000;/);
    assert.match(cost, /GIFT_DISK_BYTES\s*=\s*2048;/);
    assert.match(cost.slice(0, cost.indexOf("return cost;")), /cost \+= cost \/ 2;/);
    const buffer = source("packages/system/VirtualServer/service/src/tables/user_settings.rs");
    assert.match(buffer, /const LARGE_TX_MULTIPLIER: u8 = 10;/);
    assert.match(buffer, /pub const DEFAULT_AUTO_FILL_THRESHOLD_PERCENT: u8 = 20;/);
    assert.match(buffer, /const FACTOR: u64 = 5;/);
    // One invitation on a new chain: the gift and 10.7915 PSI.
    assert.equal(INVITE_TERMS.fuel + INVITE_TERMS.cost, 107_915n);
});

// (The faults: the gift left out of what one invitation takes; a count rounded up; the cap by the account's fuel
// left out, so that a large balance promises people its fuel cannot pay for; the cap not said when it is what limits.)
test("the count for a gift and a balance is the service's: by what is held, and not more than the account's fuel pays for", () => {
    const count = (gift, fund, fuel = 1000n) => invitationsCovered({ held: fund * PSI, fuel: fuel * PSI, gift: gift * PSI, terms: INVITE_TERMS });
    // The default: 100000 / (100 + 10.7915) = 902.5...
    assert.deepEqual(count(100n, 100_000n), { count: 902n, each: 1_107_915n, limitedByFuel: false });
    // The production walk's: 1001100 / 10010.7915 = 100.00...
    assert.deepEqual(count(10_000n, 1_001_100n), { count: 100n, each: 100_107_915n, limitedByFuel: false });
    // One PSI short of a hundred people's worth: 99.
    assert.equal(count(10_000n, 1_001_079n).count, 99n);
    // Too little for one.
    assert.deepEqual(count(10_000n, 5_000n), { count: 0n, each: 100_107_915n, limitedByFuel: false });
    // No gift: 100000 / 10.7915 = 9266, but 1000 of fuel / 0.5415 = 1846.
    assert.deepEqual(count(0n, 100_000n), { count: 1846n, each: 107_915n, limitedByFuel: true });
    // (More fuel, and the balance limits again.)
    assert.deepEqual(count(0n, 100_000n, 10_000n), { count: 9266n, each: 107_915n, limitedByFuel: false });
    // Where the service keeps nothing there is no cap (`if (terms->cost)`).
    assert.equal(invitationsCovered({ held: 100n, fuel: 0n, gift: 0n, terms: { fuel: 10n, cost: 0n } }).count, 10n);
});

// (The faults: the screen's count made with other fuel than the boot gives the account; the limits of the page
// left where Genesis or the invite service changed theirs, so that a boot is sent that the chain must refuse.)
test("the summary counts with the fuel the boot gives the sign-up account, and its limits are the chain's", () => {
    const { choices } = signupChoices({ ...CHOICE_DEFAULTS }, true);
    assert.deepEqual(choices.covers, invitationsCovered({ held: 100_000n * PSI, fuel: OPENING_DEFAULTS.fuel * PSI, gift: 100n * PSI, terms: INVITE_TERMS }));
    assert.equal(choices.covers.count, 902n);
    const genesis = source("packages/user/Genesis/service/src/lib.rs");
    assert.match(genesis, /pub const PSI: u64 = 1_0000;/);
    assert.match(genesis, /pub const MAX_ISSUED: u64 = 1_000_000_000 \* PSI;/);
    assert.match(genesis, /pub const TREASURY: u64 = MAX_ISSUED \/ 2;/);
    assert.equal(PRODUCER_STARTS_WITH, 1_000_000_000n / 2n);
    assert.ok(OPENING_MOST + OPENING_DEFAULTS.fuel < PRODUCER_STARTS_WITH);
    const invite = source("packages/user/Invite/include/services/user/Invite.hpp");
    assert.match(invite, /favorDecimals = 8;/);
    assert.match(invite, /favorMax\s*= 9'000'000'000'000'000ull;/);
    assert.equal(GIFT_MOST, 9_000_000_000_000_000n / 10n ** 8n);
    // (The gift the field starts with is the service's own first setting.)
    assert.match(source("packages/local/XSignup/include/services/local/XSignup.hpp"), new RegExp(`std::string gift = "${CHOICE_DEFAULTS.gift}";`));
});
