// Plants faults, one at a time, in what makes the apps' badges, and says which tests each turns red: the count as it
// is written and what a device keeps (badge-core.ts), who is followed and what a person is shown (badges.ts), the bell
// and the list as drawn (alerts-panel.ts), when the list gives way to a notice of Home's own (alerts-page.ts), the
// dummy hooks' apps and chain (hooks-dummy.ts), the system's notifications and their switch (notify-core.ts), the
// switches as drawn (notify-settings.ts); and the live half: the chain's time or not known (chain-time.ts), the way to
// each app's badge (badge-door.ts), the live hooks' part in it (hooks-live.ts), the Carrier's word of who a host runs
// as (carry.ts), what Home's page holds of all of it: whose badges, of which apps, the bell (badges-home.ts), and the
// apps' switches as the account's settings keep them (desk.ts); and the page's own use of it (main.ts, which is read
// by its test, not loaded).
//
//   node src/badges.faults.mjs [badge-core|badges|alerts-panel|alerts-page|hooks-dummy|notify-core|notify-settings|chain-time|badge-door|hooks-live|carry|badges-home|desk|main]      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. Each part and its tests are copied to a scratch folder of this run's own, inside this package and outside
// `src` (so that no other run of the suite meets them); in a copy, what the part and its tests import from beside
// them is named by its whole path, so that only the part itself is the copy. Each fault is put into a copy of its own,
// ONE run of the tests goes over all the copies (four at a time at most), and the folder is removed when the run ends,
// however it ends. The files in `src` are never changed. A fault that leaves every test green is a hole in the tests,
// and a test no fault turns red shows nothing: either is printed and the run fails.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

const OF = "const of = (app: string) => (Number.isSafeInteger(counts[app]) && counts[app] > 0 ? counts[app] : 0);";
const SUM = "item.apps.reduce((sum, app) => sum + of(app), 0)";
const NOW = `if (!(ago >= MINUTE)) return "now";`;
const MARK_OF = `if (typeof kept !== "string" || !/^(-1|0|[1-9][0-9]{0,19})$/.test(kept)) return undefined;\n    const mark = BigInt(kept);`;
const SET_MARKS = "if (shown !== undefined || (seen !== undefined && seen >= 0n)) marks.set(app, { ...(shown !== undefined ? { shown } : {}), ...(seen !== undefined && seen >= 0n ? { seen } : {}) });";
const PUT = "    if (Object.keys(mine).length) ofChain[account] = mine;\n    else delete ofChain[account];";
const FOLLOWS = "switches?.[app] !== false;";
const TURNED = "return on ? others : { ...others, [app]: false };";
const OTHERS = "filter(([name, value]) => name !== app && value === false)";
const TAKEN = ".filter(([app, value]) => isApp(app) && value === false)";
/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const CORE_FAULTS = [
    ["no count is written as 0", "(!Number.isSafeInteger(count) || count <= 0 ?", "(!Number.isSafeInteger(count) || count < 0 ?"],
    ["a count that is no whole number is written", "(!Number.isSafeInteger(count) || count <= 0 ?", "(Number.isNaN(count) || count <= 0 ?"],
    ["999 is written 999+", "count > COUNT_MOST ?", "count >= COUNT_MOST ?"],
    ["a count beyond 999 is written as it is", "count > COUNT_MOST ? `${COUNT_MOST}+` : String(count)", "String(count)"],
    ["the most that is written as it is, is 99", "export const COUNT_MOST = 999;", "export const COUNT_MOST = 99;"],
    ["an app's own count is cut at 99", `typeof item === "string" ? of(item) :`, `typeof item === "string" ? Math.min(99, of(item)) :`],
    ["whatever stands under an app's name is its count", OF, "const of = (app: string) => counts[app] ?? 0;"],
    ["a folder carries the greatest of its apps' counts, not the sum", SUM, "Math.max(0, ...item.apps.map(of))"],
    ["a folder carries how many of its apps have a count", SUM, "item.apps.reduce((sum, app) => sum + (of(app) ? 1 : 0), 0)"],
    ["under a minute is written 0m", NOW, `if (ago < 0) return "now";`],
    ["a time ahead of the chain's is a number below none", NOW, `if (ago >= 0 && ago < MINUTE) return "now";`],
    ["minutes are rounded up", "return `${Math.floor(ago / MINUTE)}m`;", "return `${Math.ceil(ago / MINUTE)}m`;"],
    ["an hour is written 60m", "if (ago < HOUR) return", "if (ago <= HOUR) return"],
    ["hours are rounded to the nearest", "return `${Math.floor(ago / HOUR)}h`;", "return `${Math.round(ago / HOUR)}h`;"],
    ["a day is written 24h", "if (ago < DAY) return", "if (ago <= DAY) return"],
    ["days stop at 99", "return `${Math.floor(ago / DAY)}d`;", "return `${Math.min(99, Math.floor(ago / DAY))}d`;"],
    ["with no mark, no notice counts as not seen", "(seen === undefined ? notices.length :", "(seen === undefined ? 0 :"],
    ["the notice at the mark counts as not seen", "notices.filter((notice) => notice.id > seen).length", "notices.filter((notice) => notice.id >= seen).length"],
    ["ids are compared as a page's numbers", "notices.filter((notice) => notice.id > seen).length", "notices.filter((notice) => Number(notice.id) > Number(seen)).length"],
    ["a mark kept as a number is taken", MARK_OF, `if (!/^(-1|0|[1-9][0-9]{0,19})$/.test(String(kept))) return undefined;\n    const mark = BigInt(kept as string);`],
    ["a mark past 64 bits is taken", "return mark <= U64_MAX ? mark : undefined;", "return mark;"],
    ["a seen mark below every id is kept as one", SET_MARKS, "if (shown !== undefined || seen !== undefined) marks.set(app, { ...(shown !== undefined ? { shown } : {}), ...(seen !== undefined ? { seen } : {}) });"],
    ["marks are read under a name that is no app's", "if (marks.size >= MARKS_MOST || !isApp(app) || !isRecord(kept)) continue;", "if (marks.size >= MARKS_MOST || !isRecord(kept)) continue;"],
    ["more apps than the most are read", "if (marks.size >= MARKS_MOST || !isApp(app) || !isRecord(kept)) continue;", "if (!isApp(app) || !isRecord(kept)) continue;"],
    ["whatever account is asked for, the chain's first is read", "const ofAccount = isRecord(ofChain) ? ofChain[account] : undefined;", "const ofAccount = isRecord(ofChain) ? Object.values(ofChain)[0] : undefined;"],
    ["whatever chain is asked for, the first is read", "const ofChain = parsed(text)[chain];", "const ofChain = Object.values(parsed(text))[0];"],
    ["a text that is no record breaks the reading", "        const kept: unknown = JSON.parse(text ?? \"null\");\n        return isRecord(kept) ? kept : {};\n    } catch {\n        return {};", "        const kept: unknown = JSON.parse(text ?? \"null\");\n        return isRecord(kept) ? kept : {};\n    } catch (error) {\n        throw error;"],
    ["keeping one account's marks drops every other account's of the chain", "const ofChain = isRecord(all[chain]) ? { ...(all[chain] as Record<string, unknown>) } : {};", "const ofChain: Record<string, unknown> = {};"],
    ["keeping one account's marks drops every other chain's", "const all = parsed(text);\n    const ofChain", "const all: Record<string, unknown> = {};\n    void text;\n    const ofChain"],
    ["an app that is among the marks no longer stays kept", PUT, "    if (Object.keys(mine).length) ofChain[account] = { ...(isRecord(ofChain[account]) ? ofChain[account] : {}), ...mine };\n    else delete ofChain[account];"],
    ["an account with no marks left stays as an empty record", PUT, "    ofChain[account] = mine;"],
    ["marks are kept as a page's numbers", "...(seen !== undefined ? { seen: String(seen) } : {}) }]));", "...(seen !== undefined ? { seen: Number(seen) } : {}) }]));"],
    ["how far an app was shown is not kept", "{ ...(shown !== undefined ? { shown: String(shown) } : {}), ...(seen !== undefined ? { seen: String(seen) } : {}) }]));", "{ ...(seen !== undefined ? { seen: String(seen) } : {}) }]));"],
    ["more apps than the most are kept", "[...marks].slice(0, MARKS_MOST).map(", "[...marks].map("],
    ["the most apps kept for is 8", "export const MARKS_MOST = 512;", "export const MARKS_MOST = 8;"],
    ["an app that is not named is not followed", FOLLOWS, "switches?.[app] === true;"],
    ["an app that was switched off is followed all the same", FOLLOWS, "true;"],
    ["a name every object has counts as switched off", FOLLOWS, "!(switches && app in switches && switches[app] !== true);"],
    ["turning an app on keeps an entry for it", TURNED, "return on ? { ...others, [app]: true } : { ...others, [app]: false };"],
    ["turning an app off does not name it", TURNED, "return others;"],
    ["turning an app on leaves it off", OTHERS, "filter(([, value]) => value === false)"],
    ["turning one app's switch drops every other's", `Object.fromEntries(Object.entries(switches ?? {}).${OTHERS});`, "{};"],
    ["an app that is kept as switched on is taken as switched off", TAKEN, ".filter(([app]) => isApp(app))"],
    ["a name that is no app's is taken as a switch", TAKEN, ".filter(([, value]) => value === false)"],
    ["what is kept and is no record breaks the reading", "    isRecord(kept)\n        ? Object.fromEntries(", "    kept !== undefined\n        ? Object.fromEntries("],
    ["more apps than the most are taken as switched off", "                  .slice(0, SWITCHES_MOST)\n", ""],
    ["beyond the most, the first apps are dropped and not the last", ".slice(0, SWITCHES_MOST)", ".slice(-SWITCHES_MOST)"],
];

const DRAWN = `JSON.stringify([picture.count, picture.refused ?? "", picture.notices.map((notice) => [String(notice.id), notice.at, notice.title, notice.text])]);`;
const READ_KEPT = "return number === 0n ? new Map() : marksOf(storage.getItem(MARKS_KEY), chain, String(number), (app) => appNamePattern.test(app));";
const WRITE_KEPT = "if (number !== 0n) storage.setItem(MARKS_KEY, withMarks(storage.getItem(MARKS_KEY), chain, String(number), marks));";
const WHILE_OPEN = "        if (open && picture.notices.length) {\n            for (const notice of picture.notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));\n            if (was.seen === undefined || picture.notices[0].id > was.seen) now.seen = picture.notices[0].id;\n        }";
const LATER = "if (typeof told.data !== \"number\" || Number.isNaN(told.data) || (time !== undefined && told.data <= time)) return;";
const ANOTHER = "                for (const app of [...following.keys()]) unfollow(app);\n                fresh.clear();\n                open = false;\n                account = who;\n                marks = who === null ? new Map() : deps.kept.read(who);";
const STATE = "state: () => ({ user: sameAccount(channel.state().user, as) ? as : channel.state().user })";
const WANTED = "wanted = who === null ? undefined : { as: who, apps: [...apps] };";
const FIRST_TIME = "                sync();\n                return emit();";
const KNOWN = "return account !== null && time !== undefined;";
const UNSEEN = "for (const [app, of] of following) sum += unseenOf(of.picture?.notices ?? [], marks.get(app)?.seen);";
const ROWS = "return mergeNotices(said).map((notice) => ({ app: notice.app, id: String(notice.id), title: notice.title, text: notice.text, ago: agoOf(notice.at, time ?? notice.at), fresh: fresh.has(keyOf(notice.app, notice.id)) }));";
const OPENED_FRESH = "                for (const notice of notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));\n";
const OPENED_SEEN = "marks.set(app, { ...was, seen: notices[0].id });";
const PLACE = "return notice ? placeOf(deps.origin(app), notice.path) : null;";
const ANNOUNCE = "        if (picture.announced.length) deps.announce?.(app, picture.announced);\n";
const BADGES_FAULTS = [
    ["what is new at a step is not handed on to be announced", ANNOUNCE, ""],
    ["every notice an app says is handed on as new", ANNOUNCE, ANNOUNCE.replace("(app, picture.announced)", "(app, picture.notices)")],
    ["a step with nothing new is handed on too", ANNOUNCE, ANNOUNCE.replace("if (picture.announced.length) ", "")],
    ["what is new is handed on under no app's name", ANNOUNCE, ANNOUNCE.replace("(app, picture.announced)", `("", picture.announced)`)],
    ["what is new is handed on the oldest first", ANNOUNCE, ANNOUNCE.replace("(app, picture.announced)", "(app, [...picture.announced].reverse())")],
    ["two spellings of one account are two accounts", "return one !== 0n && one === other;", "return false;"],
    ["what is kept is kept under the account's text, not its number", WRITE_KEPT, WRITE_KEPT.replace("String(number)", "account")],
    ["what is kept is read under the account's text, not its number", READ_KEPT, READ_KEPT.replace("String(number)", "account")],
    ["marks are read for a text that is no account's name", READ_KEPT, READ_KEPT.replace("number === 0n ? new Map() : ", "")],
    ["marks are kept for a text that is no account's name", WRITE_KEPT, WRITE_KEPT.replace("if (number !== 0n) ", "")],
    ["marks are read under a name that is no app's", "(app) => appNamePattern.test(app));", "() => true);"],
    ["a browser that keeps nothing breaks the reading", "            } catch {\n                return new Map();\n            }", "            } catch (error) {\n                throw error;\n            }"],
    ["a browser that keeps nothing breaks the keeping", "            } catch {\n                // (Nothing is kept: the number by the bell comes back when the page is loaded again.)\n            }", "            } catch (error) {\n                throw error;\n            }"],
    ["what is kept is kept for one chain's name whatever the chain", WRITE_KEPT, WRITE_KEPT.replace("chain, String(number)", `"any", String(number)`)],
    ["how far an app was shown is not kept", "        if (picture.mark !== undefined) now.shown = picture.mark;\n", ""],
    ["a mark that moved is not written to the device as it moves", "            marks.set(app, now);\n            keep();", "            marks.set(app, now);"],
    ["what comes while the list is open is not seen", WHILE_OPEN, WHILE_OPEN.replace("            if (was.seen === undefined || picture.notices[0].id > was.seen) now.seen = picture.notices[0].id;\n", "")],
    ["what comes while the list is open is not drawn as new", WHILE_OPEN, WHILE_OPEN.replace("            for (const notice of picture.notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));\n", "")],
    ["what comes while the list is CLOSED is seen as it comes", WHILE_OPEN, WHILE_OPEN.replace("if (open && picture.notices.length) {", "if (picture.notices.length) {")],
    ["nobody is told to draw when an app's value comes", "        if (another) emit();\n    };", "    };"],
    ["whoever draws is told at every value and every block, changed or not", "        if (another) emit();\n    };", "        emit();\n    };"],
    ["a value with the same count is taken to draw the same", DRAWN, "JSON.stringify([picture.count]);"],
    ["a value with the same count and notices' ids is taken to draw the same, whatever its words", DRAWN, DRAWN.replace("[String(notice.id), notice.at, notice.title, notice.text]", "[String(notice.id), notice.at]")],
    ["a notice's text alone is not held to change what is drawn", DRAWN, DRAWN.replace("notice.title, notice.text]", "notice.title]")],
    ["a notice's time alone is not held to change what is drawn", DRAWN, DRAWN.replace("[String(notice.id), notice.at, ", "[String(notice.id), ")],
    ["a value that became refused, or is the form again, is taken to draw the same", DRAWN, DRAWN.replace(`picture.refused ?? "", `, "")],
    ["a notice's place alone has whoever draws told", DRAWN, DRAWN.replace("notice.title, notice.text]", "notice.title, notice.text, notice.path]")],
    ["only the first app handed in is followed", "        for (const app of apps) {\n            if (following.has(app)) continue;", "        for (const app of apps.slice(0, 1)) {\n            if (following.has(app)) continue;"],
    ["an app that is followed no longer is still listened to", "        following.get(app)?.follower?.stop();\n", ""],
    ["an app that is followed no longer keeps its picture", "        following.get(app)?.follower?.stop();\n        following.delete(app);", "        following.get(app)?.follower?.stop();"],
    ["an app that is followed no longer loses what was seen of it", "        following.get(app)?.follower?.stop();\n        following.delete(app);", "        following.get(app)?.follower?.stop();\n        following.delete(app);\n        marks.delete(app);"],
    ["an earlier time of the chain is taken", LATER, `if (typeof told.data !== "number" || Number.isNaN(told.data)) return;`],
    ["a later block does not have the apps' values read again", "            for (const of of [...following.values()]) of.follower?.again();\n", "            void following;\n"],
    ["every call of follow is another account", "const another = who === null || account === null ? who !== account : !sameAccount(who, account);", "const another = true;"],
    ["another account: the followers of the first go on", ANOTHER, ANOTHER.replace("                for (const app of [...following.keys()]) unfollow(app);\n", "")],
    ["another account: the list stays open for it", ANOTHER, ANOTHER.replace("                open = false;\n", "")],
    ["another account: what was drawn as new for the first stays so", ANOTHER, ANOTHER.replace("                fresh.clear();\n", "")],
    ["another account: the marks of the first are used for it", ANOTHER, ANOTHER.replace("                marks = who === null ? new Map() : deps.kept.read(who);", "")],
    ["nobody signed in: the apps are followed all the same", WANTED, `wanted = { as: who ?? "nobody", apps: [...apps] };`],
    ["the apps followed are those handed in first, whatever is handed in later", WANTED, `if (another || wanted === undefined) ${WANTED}`],
    ["the apps are followed before the chain's time is told", "wanted !== undefined && time !== undefined ? wanted", "wanted !== undefined ? wanted"],
    ["the apps are not followed when the time is first told", FIRST_TIME, "                return emit();"],
    ["nobody is told to draw when the time is first told", FIRST_TIME, "                sync();\n                return;"],
    ["a time told as its watch is opened has whoever draws told twice", "                if (opening) return;\n", ""],
    ["the badges can be shown before the chain's time is told", KNOWN, "return account !== null;"],
    ["the badges can be shown with nobody signed in", KNOWN, "return time !== undefined;"],
    ["nobody signed in: the chain's time is still watched", "                timeOff?.();\n                timeOff = undefined;\n", ""],
    ["nobody signed in from the start: the chain's time is watched all the same", "            if (who === null) {\n                timeOff?.();", "            if (who === null && timeOff !== undefined) {\n                timeOff?.();"],
    [
        "nobody signed in from the start: the apps handed in are asked",
        `${WANTED}\n            if (who === null) {`,
        `wanted = { as: who ?? "nobody", apps: [...apps] };\n            if (who === null && timeOff !== undefined) {`,
    ],
    ["an app that is handed in no longer stays followed", "            if (apps.includes(app)) continue;\n            unfollow(app);\n            changed = true;", "            continue;"],
    ["an app that is followed already is followed anew, and asked again", "            if (following.has(app)) continue;\n            changed = true;", "            if (following.has(app)) unfollow(app);\n            changed = true;"],
    ["a channel is held to the account's text as the channel spells it", STATE, "state: () => channel.state()"],
    ["a channel is taken to run as the account, whoever it runs as", STATE, "state: () => ({ user: as })"],
    ["a notice is in time whatever the chain's time", "notAfter: () => time ?? Number.NaN }", "notAfter: () => Number.POSITIVE_INFINITY }"],
    ["the same account and apps again: told to draw all the same", "            if (changed) emit();\n        },", "            emit();\n        },"],
    ["who is followed changed: nobody is told to draw", "            if (changed) emit();\n        },", "        },"],
    ["an app that says no count has a count of none drawn", "of.picture && of.picture.count > 0 ?", "of.picture && of.picture.count >= 0 ?"],
    ["what was seen is not held against what is listed: every notice counts as not seen", UNSEEN, UNSEEN.replace("marks.get(app)?.seen", "undefined")],
    ["what was shown counts as seen", UNSEEN, UNSEEN.replace("marks.get(app)?.seen", "marks.get(app)?.seen ?? marks.get(app)?.shown")],
    ["one mark for every app: the greatest any app has", UNSEEN, "const top = [...marks.values()].reduce((most, mark) => (mark.seen !== undefined && (most === undefined || mark.seen > most) ? mark.seen : most), undefined as bigint | undefined);\n            for (const [, of] of following) sum += unseenOf(of.picture?.notices ?? [], top);"],
    ["the list is app by app, not the newest first", ROWS, ROWS.replace("mergeNotices(said)", "said.flatMap(({ app, notices }) => notices.map((notice) => ({ ...notice, app })))")],
    ["a notice that was seen leaves the list", ROWS, ROWS.replace("mergeNotices(said)", "mergeNotices(said).filter((notice) => !((marks.get(notice.app)?.seen ?? -1n) >= notice.id))")],
    ["how long ago is by the device's clock", ROWS, ROWS.replace("agoOf(notice.at, time ?? notice.at)", "agoOf(notice.at, Date.now() / 1000)")],
    ["a row's title and text are each the other's", ROWS, ROWS.replace("title: notice.title, text: notice.text", "title: notice.text, text: notice.title")],
    ["a row's id is a page's number", ROWS, ROWS.replace("id: String(notice.id)", "id: String(Number(notice.id))")],
    ["no row is ever drawn as new", ROWS, ROWS.replace("fresh: fresh.has(keyOf(notice.app, notice.id))", "fresh: false")],
    ["opening the list sees nothing", `                ${OPENED_SEEN}\n                moved = true;\n`, ""],
    ["opening the list sees up to the OLDEST notice listed", OPENED_SEEN, "marks.set(app, { ...was, seen: notices[notices.length - 1].id });"],
    ["the seen mark is a page's number", OPENED_SEEN, "marks.set(app, { ...was, seen: BigInt(Number(notices[0].id)) });"],
    ["what was seen is not written to the device", "            if (moved) keep();\n            emit();", "            emit();"],
    ["opening the list draws nothing as new", OPENED_FRESH, ""],
    ["nobody is told to draw when the list is opened", "            if (moved) keep();\n            emit();", "            if (moved) keep();"],
    ["a list put away keeps what was drawn as new", "            open = false;\n            fresh.clear();\n            emit();", "            open = false;\n            emit();"],
    ["a list put away still counts as open", "            open = false;\n            fresh.clear();\n            emit();", "            fresh.clear();\n            emit();"],
    ["nobody is told to draw when the list is put away", "            open = false;\n            fresh.clear();\n            emit();", "            open = false;\n            fresh.clear();"],
    ["a list that was not open is put away, and drawn for", "            if (!open) return;\n", ""],
    ["a press opens the notice's path as it is, not inside the app", PLACE, "return notice ? notice.path : null;"],
    ["an app with no address is given one of Home's", PLACE, `return notice ? placeOf(deps.origin(app) || "https://home.example.org", notice.path) : null;`],
    ["a press finds a notice by the start of its id", "notices.find((one) => String(one.id) === id);", "notices.find((one) => String(one.id).startsWith(id));"],
    ["what was refused is said for nobody", "(of.picture?.refused ? [[app, of.picture.refused] as const] : [])", "(of.picture?.refused ? [] : [])"],
    ["whoever stopped drawing is still told", "            return () => void subs.delete(draw);", "            return () => undefined;"],
];

const BELL_COUNT = `        ...(countText(unseen) ? [el("span", { class: "count", "aria-hidden": "true" }, countText(unseen))] : []),`;
const ROW_WORDS = `el("span", { class: "alert-words" }, el("span", { class: "alert-from" }, el("span", { class: "alert-app" }, name(row.app)), el("span", { class: "alert-ago" }, row.ago)), el("b", { class: "alert-title" }, row.title), el("span", { class: "alert-text" }, row.text)),`;
const ROW_MARK = "                  mark(row.app, name(row.app)),\n";
const NONE = `        : [el("p", { class: "alerts-none" }, ALERTS_NONE)]),\n];`;
const HEADING = `    el("h2", { class: "alerts-head" }, ALERTS_HEAD),\n`;
const ASK_ROW = `    ...(ask ? [notifySwitch(el, "ask", ALERTS_ASK)] : []),\n`;
const PANEL_FAULTS = [
    ["the bell has another id", `export const ALERTS_BELL = "alerts";`, `export const ALERTS_BELL = "bell";`],
    ["the bell names another list as its own", `"aria-controls": ALERTS_PANEL }`, `"aria-controls": ALERTS_BELL }`],
    ["with nothing not seen the bell carries a 0", BELL_COUNT, `        el("span", { class: "count", "aria-hidden": "true" }, String(unseen)),`],
    ["with nothing not seen there is no bell", `        el("span", { class: "bell", "aria-hidden": "true" }),`, `        ...(unseen ? [el("span", { class: "bell", "aria-hidden": "true" })] : []),`],
    ["the bell's number is written as it is past 999", BELL_COUNT, BELL_COUNT.replace(`"true" }, countText(unseen))]`, `"true" }, String(unseen))]`)],
    ["the bell's words do not say the number", `"aria-label": bellLabel(unseen),`, `"aria-label": ALERTS_HEAD,`],
    ["the bell's words say 0 new", "? `${ALERTS_HEAD}, ${countText(unseen)} new` : ALERTS_HEAD);", "? `${ALERTS_HEAD}, ${countText(unseen)} new` : `${ALERTS_HEAD}, 0 new`);"],
    ["the drawn number is read out beside the bell's words", BELL_COUNT, BELL_COUNT.replace(`{ class: "count", "aria-hidden": "true" }`, `{ class: "count" }`)],
    ["the bell never says its list is open", `"aria-expanded": String(open),`, `"aria-expanded": "false",`],
    ["the list has no heading", `    el("h2", { class: "alerts-head" }, ALERTS_HEAD),\n`, ""],
    ["the list is headed Notifications", `export const ALERTS_HEAD = "Alerts";`, `export const ALERTS_HEAD = "Notifications";`],
    ["the rows are drawn in the opposite order", "        ? rows.map((row) =>", "        ? [...rows].reverse().map((row) =>"],
    ["a row is not a button", `                  "button",\n                  { class: \`alert`, `                  "div",\n                  { class: \`alert`],
    ["a row has a second thing to press: the app's name is a link", `el("span", { class: "alert-app" }, name(row.app))`, `el("a", { class: "alert-app", href: "#" }, name(row.app))`],
    ["a row names its app by the listed name, not the account", "[ALERT_APP]: row.app,", "[ALERT_APP]: name(row.app),"],
    ["a row's id is a page's number", "[ALERT_ID]: row.id }", "[ALERT_ID]: String(Number(row.id)) }"],
    ["a row is not of the list's own kind", "{ class: `alert${row.fresh ? \" new\" : \"\"}`,", "{ class: row.fresh ? \"new\" : \"\","],
    ["the mark is drawn under the app's account, not its listed name", ROW_MARK, "                  mark(row.app, row.app),\n"],
    ["the app's words stand before the mark", `${ROW_MARK}                  ${ROW_WORDS}`, `                  ${ROW_WORDS}\n${ROW_MARK.replace(/\n$/, "")}`],
    ["the app is named by its account, not as Home lists it", `el("span", { class: "alert-app" }, name(row.app))`, `el("span", { class: "alert-app" }, row.app)`],
    ["how long ago is not said", `el("span", { class: "alert-ago" }, row.ago)`, `el("span", { class: "alert-ago" })`],
    ["the title and the text are each the other's", ROW_WORDS, ROW_WORDS.replace(`el("b", { class: "alert-title" }, row.title), el("span", { class: "alert-text" }, row.text)`, `el("b", { class: "alert-title" }, row.text), el("span", { class: "alert-text" }, row.title)`)],
    ["the app's words stand before Home's name for it", ROW_WORDS, `el("span", { class: "alert-words" }, el("b", { class: "alert-title" }, row.title), el("span", { class: "alert-text" }, row.text), el("span", { class: "alert-from" }, el("span", { class: "alert-app" }, name(row.app)), el("span", { class: "alert-ago" }, row.ago))),`],
    ["what the app writes as markup is taken apart", `el("b", { class: "alert-title" }, row.title)`, `el("b", { class: "alert-title" }, row.title.replace(/<[^>]*>/g, ""))`],
    ["the app's text is put in as markup's parts", `el("span", { class: "alert-text" }, row.text)`, `el("span", { class: "alert-text" }, ...row.text.split(/(<[^>]*>)/).map((part) => (part.startsWith("<") ? el("i", {}, part) : part)))`],
    ["every row is marked as new", "`alert${row.fresh ? \" new\" : \"\"}`", "`alert new`"],
    ["no row is marked as new", "`alert${row.fresh ? \" new\" : \"\"}`", "`alert`"],
    ["with nothing to list nothing is said", NONE, "        : []),\n];"],
    ["No alerts is said under a list that has rows", NONE, `        : []),\n    el("p", { class: "alerts-none" }, ALERTS_NONE),\n];`],
    ["with nothing to list it says Nothing new", `export const ALERTS_NONE = "No alerts";`, `export const ALERTS_NONE = "Nothing new";`],
    ["the switch Notifications stands at the top of the list whether or not the person was asked", ASK_ROW, `    notifySwitch(el, "ask", ALERTS_ASK),\n`],
    ["the switch Notifications is never at the top of the list", ASK_ROW, ""],
    ["the switch Notifications stands over the list's heading", `${HEADING}${ASK_ROW}`, `${ASK_ROW}${HEADING}`],
    ["the switch at the top of the list is drawn on", ASK_ROW, ASK_ROW.replace(`"ask"`, `"on"`)],
    ["the switch at the top of the list is drawn as one that cannot be pressed", ASK_ROW, ASK_ROW.replace(`"ask"`, `"refused"`)],
    ["the switch at the top of the list has the id of the one in Settings", `export const ALERTS_ASK = "alerts-ask";`, `export const ALERTS_ASK = "notify-switch";`],
];

const MORE = "now.some((line) => !before.includes(line));";
const PAGE_FAULTS = [
    ["a notice that left counts as news", MORE, "now.length !== before.length || now.some((line) => !before.includes(line));"],
    ["only one more notice is news, not one that says more", MORE, "now.length > before.length;"],
    ["whatever the notices say is news", MORE, "now.length >= 0;"],
    ["nothing the notices say is news", MORE, "now.length < 0;"],
];

const CALL = "return Object.hasOwn(data.badges, app) ? Promise.resolve(structuredClone(data.badges[app])) : Promise.reject(new Error(`${app} has no method ${method}`));";
const SAY = "            data.badges[app] = value;\n            for (const hear of [...(badgeHeard.get(app) ?? [])]) hear({ badge: structuredClone(value) });";
const DUMMY_FAULTS = [
    ["the sample's time is the device's clock", "export const SAMPLE_TIME = 1_800_000_000;", "export const SAMPLE_TIME = Math.floor(Date.now() / 1000);"],
    ["the chain's time is always the sample's first", `chainTime: watch("chainTime", () => data.chainTime),`, `chainTime: watch("chainTime", () => SAMPLE_TIME),`],
    ["a plugin hands out the sample's own record, not a copy", CALL, CALL.replace("structuredClone(data.badges[app])", "data.badges[app]")],
    ["an app with no badge answers an empty one", CALL, CALL.replace("Promise.reject(new Error(`${app} has no method ${method}`))", "Promise.resolve({ count: 0, notices: [] })")],
    ["an ask is not noted", "                badgeAsked.push({ app, as: data.account });\n", ""],
    ["an ask is noted as the sample's first person's, whoever is signed in", "badgeAsked.push({ app, as: data.account });", `badgeAsked.push({ app, as: "alice1" });`],
    ["a plugin's new value is told to the followers of every app", SAY, SAY.replace("[...(badgeHeard.get(app) ?? [])]", "[...badgeHeard.values()].flatMap((of) => [...of])")],
    ["a plugin's new value is told as the caller's own record", SAY, SAY.replace("structuredClone(value)", "value")],
    ["a plugin's new value is told and not kept", SAY, SAY.replace("            data.badges[app] = value;\n", "")],
    ["a follower that stopped is still told", "                return () => void of.delete(handler);", "                return () => undefined;"],
    ["a channel always runs as the sample's first person", "state: () => ({ user: data.account }),", `state: () => ({ user: "alice1" }),`],
    ["another account: no session is said to be over", "            for (const value of [...open.keys()]) said(value);\n            badgeOver();\n        },\n        fuel:", "            for (const value of [...open.keys()]) said(value);\n        },\n        fuel:"],
    ["whoever stopped hearing of sessions is still told", "                return () => void badgeSessions.delete(handler);", "                return () => undefined;"],
    ["reset keeps what was asked", "            badgeAsked.length = 0;\n", ""],
    ["reset: no session is said to be over", "            // (And the plugins say the sample's badges again: as plugins that were started again.)\n            badgeOver();\n", ""],
    ["the sample has no app whose value is refused", `path: "https://forum.example/t/3"`, `path: "/t/3"`],
    ["the sample has no notice that is held back", "at: SAMPLE_TIME + 10 * MINUTE }] },", "at: SAMPLE_TIME - 10 * MINUTE }] },"],
    ["the sample's id past a page's number is said as a number", `id: "9007199254740993"`, "id: 9007199254740993"],
    ["the sample has no count past what an icon writes", "mail: { count: 1203,", "mail: { count: 203,"],
    ["the sample has no app with nothing waiting", "        ipfs: { count: 0, notices: [] },\n", ""],
    ["the sample has no app with a count and nothing to tell", "vserver: { count: 2, notices: [] },", `vserver: { count: 2, notices: [{ id: 1, title: "a", text: "b", path: "", at: SAMPLE_TIME }] },`],
    ["the sample's wallet tells of one notice", `                { id: 38, title: "5.0000 psi from bob22", text: "Waiting for you to accept", path: "/pending/38", at: SAMPLE_TIME - 3 * DAY - 2 * HOUR },\n`, ""],
];

const STATE_ASK = `if (device.permission !== "granted") return "ask";`;
const KEPT_OFF = `return storage.getItem(NOTIFY_KEY) === "off";`;
const PRESS_ON = `if (state === "on") return kept.turn(false);`;
const PRESS_OFF = `if (state === "off") return kept.turn(true);`;
const ASKED = "const answer = await device.requestPermission();";
const GRANTED = `if (answer === "granted") kept.turn(true);`;
const NOT_KEPT = "        } catch {\n            // (Nothing is kept.)\n        }";
const WILL_NOT_ASK = "    } catch {\n        // (A browser that will not ask: nothing changed.)\n    }";
const ON_ONLY = `notifyState(device, deps.switchedOff()) !== "on"`;
const ONCE = "                if (raised.has(of)) continue;\n                raised.add(of);";
const FORGET = "if (raised.size > RAISED_MOST) raised.delete(raised.values().next().value as string);";
const OPENS = "if (deps.who() === who) deps.open(app, String(notice.id));";
const NOT_RAISED = "                } catch {\n                    // (A browser that raises them only through its service worker: nothing is raised.)\n                }";
const NOTIFY_FAULTS = [
    ["a browser with no such notifications is shown a switch that asks", `if (!device) return "none";`, `if (!device) return "ask";`],
    ["a browser with no such notifications counts as allowed", `if (!device) return "none";`, `if (!device) return "on";`],
    ["refused is shown as never asked", `if (device.permission === "denied") return "refused";`, `if (device.permission === "denied") return "ask";`],
    ["a word no browser says counts as allowed", STATE_ASK, `if (device.permission === "default") return "ask";`],
    ["never asked counts as allowed", STATE_ASK, `if (device.permission === "") return "ask";`],
    ["what the device keeps is not looked at: allowed is on", `return switchedOff ? "off" : "on";`, `return "on";`],
    ["switched off is shown on, and on is shown off", `return switchedOff ? "off" : "on";`, `return switchedOff ? "on" : "off";`],
    ["the device keeps the switch under another name", `export const NOTIFY_KEY = "home.notify.v1";`, `export const NOTIFY_KEY = "home.notify.v2";`],
    ["anything kept under the name counts as switched off", KEPT_OFF, "return storage.getItem(NOTIFY_KEY) !== null;"],
    ["with nothing kept it counts as switched off", KEPT_OFF, `return storage.getItem(NOTIFY_KEY) !== "on";`],
    ["switched off is kept as another word than is read", `else storage.setItem(NOTIFY_KEY, "off");`, `else storage.setItem(NOTIFY_KEY, "no");`],
    ["on again is kept as a word, not as nothing", "if (on) storage.removeItem(NOTIFY_KEY);", `if (on) storage.setItem(NOTIFY_KEY, "on");`],
    ["a browser that keeps nothing counts as switched off", `${KEPT_OFF}\n        } catch {\n            return false;`, `${KEPT_OFF}\n        } catch {\n            return true;`],
    ["turning the switch in a browser that keeps nothing throws", NOT_KEPT, "        } catch (failed) {\n            throw failed;\n        }"],
    ["a press while it is on asks the browser", PRESS_ON, `if (state === "on") return void (await device?.requestPermission());`],
    ["a press while it is on switches nothing", PRESS_ON, `if (state === "on") return;`],
    ["a press while it is off leaves it off", PRESS_OFF, `if (state === "off") return;`],
    ["a press while it is refused asks the browser again", `if (state !== "ask" || !device) return;`, `if (state === "none" || !device) return;`],
    ["the browser is asked after a wait, not in the press's own turn", ASKED, `await Promise.resolve();\n        ${ASKED}`],
    ["allowed now does not clear what was kept before", GRANTED, ""],
    ["whatever the person answers, what was kept is cleared", GRANTED, "kept.turn(true);"],
    ["an answer that is not yes is kept as switched off", GRANTED, `${GRANTED}\n        else kept.turn(false);`],
    ["a question that cannot be asked throws out of the press", WILL_NOT_ASK, "    } catch (failed) {\n        throw failed;\n    }"],
    ["a notification says the notice's text over its title", "[notice.title, notice.text].filter(", "[notice.text, notice.title].filter("],
    ["a notice with one line is given an empty one", `.filter((line) => line !== "").join("\\n")`, `.join("\\n")`],
    ["the notice's two lines are run together", `.join("\\n");`, `.join(" ");`],
    ["raised while the window is in sight too", "            if (!deps.hidden()) return;\n", ""],
    ["raised only while the window is in sight", "if (!deps.hidden()) return;", "if (deps.hidden()) return;"],
    ["the switch kept on this device is not looked at when a notice comes", ON_ONLY, `notifyState(device, false) !== "on"`],
    ["raised where the person was never asked", ON_ONLY, `notifyState(device, deps.switchedOff()) === "refused"`],
    ["raised though the person refused", ON_ONLY, `notifyState(device, deps.switchedOff()) === "ask"`],
    ["raised with nobody signed in", `if (!device || who === "" || `, "if (!device || "],
    ["of several, the newest is raised first", "for (const notice of [...notices].reverse()) {", "for (const notice of notices) {"],
    ["a notification is titled with the app's account, not its listed name", "new device(deps.name(app), {", "new device(app, {"],
    ["a notification is titled with the app's own words", "new device(deps.name(app), {", "new device(notice.title, {"],
    ["a notification says the notice's title alone", "{ body: bodyOf(notice), tag:", "{ body: notice.title, tag:"],
    ["a notification's tag names no app", "tag: `badge ${of}` }", "tag: `badge ${who} ${notice.id}` }"],
    ["a notice handed on again is raised again", ONCE, "                raised.add(of);"],
    ["what was raised is remembered by the notice's id alone", ONCE, ONCE.replaceAll("(of)", "(String(notice.id))")],
    ["what was raised is remembered without the account", ONCE, ONCE.replaceAll("(of)", "(`${app} ${notice.id}`)")],
    ["nothing raised is ever forgotten", FORGET, ""],
    ["past the most, the newest is forgotten and not the oldest", FORGET, "if (raised.size > RAISED_MOST) raised.delete(of);"],
    ["one more is remembered than the most", FORGET, FORGET.replace("raised.size > RAISED_MOST", "raised.size > RAISED_MOST + 1")],
    ["half as many are remembered", "export const RAISED_MOST = 512;", "export const RAISED_MOST = 256;"],
    ["a press opens the notice and leaves the window where it is", "                        deps.focus();\n", ""],
    ["a press brings the window forward and opens nothing", OPENS, ""],
    ["a press opens the notice whoever is signed in now", OPENS, "deps.open(app, String(notice.id));"],
    ["a press names the notice by a page's number", OPENS, OPENS.replace("String(notice.id)", "String(Number(notice.id))")],
    ["a press leaves the notification up", "                        made.close?.();\n", ""],
    ["a notice is opened as it is raised, before any press", "                        made.close?.();\n                    };\n", "                        made.close?.();\n                    };\n                    (made.onclick as () => void)();\n"],
    ["a browser that raises them only another way stops the page", NOT_RAISED, "                } catch (failed) {\n                    throw failed;\n                }"],
];

const DEVICE_ID = `type: "button", id, role: "switch", "aria-checked": String(state === "on"), "data-do": NOTIFY_DO,`;
const DEVICE_SWITCH = "el(\"span\", { class: `switch${state === \"on\" ? \" on\" : \"\"}`, \"aria-hidden\": \"true\" }),";
const DEVICE_NAME = `        el("div", {}, NOTIFY_NAME),\n`;
const DEVICE_BELL = `el("span", { class: "notify-mark", "aria-hidden": "true" }, el("span", { class: "bell" })),`;
const REFUSED_HOW = `...(refused ? { disabled: "", "aria-disabled": "true" } : {})`;
const DEVICE_ROWS = `...(state === "none" ? [] : [el("div", { class: "rule" }), notifySwitch(el, state, NOTIFY_SWITCH)]),`;
const GROUP = `              el("div", { class: "head", id: BADGES_GROUP }, el("span", {}, BADGES_NAME)),\n`;
const IF_APPS = "    ...(apps.length\n        ? [";
const FOLLOWED = "const on = followsBadge(switches, app);";
const APP_ROW = "return el(\"button\", { class: \"item switch-row badge-row\", type: \"button\", role: \"switch\", \"aria-checked\": String(on), \"data-do\": BADGE_DO, \"data-app\": app }, mark, el(\"div\", {}, name), el(\"span\", { class: `switch${on ? \" on\" : \"\"}`, \"aria-hidden\": \"true\" }));";
const SETTINGS_FAULTS = [
    ["the device's switch is pressed by another word", `export const NOTIFY_DO = "notify";`, `export const NOTIFY_DO = "notifications";`],
    ["the device's switch is named Alerts", `export const NOTIFY_NAME = "Notifications";`, `export const NOTIFY_NAME = "Alerts";`],
    ["the device's switch is no button", "        \"button\",\n        { class: `item switch-row notify-row", "        \"div\",\n        { class: `item switch-row notify-row"],
    ["the device's switch is not of the kind a row of Settings is", "{ class: `item switch-row notify-row", "{ class: `switch-row notify-row"],
    ["the device's switch is no switch to who does not see it", DEVICE_ID, DEVICE_ID.replace(` role: "switch",`, "")],
    ["the device's switch has its id of Settings wherever it is drawn", DEVICE_ID, DEVICE_ID.replace(" id, ", " id: NOTIFY_SWITCH, ")],
    ["never asked is said on", DEVICE_ID, DEVICE_ID.replace(`String(state === "on")`, `String(state !== "off")`)],
    ["switched off is drawn on", DEVICE_SWITCH, DEVICE_SWITCH.replace(`state === "on" ?`, `state !== "ask" ?`)],
    ["on is drawn off", DEVICE_SWITCH, DEVICE_SWITCH.replace("`switch${state === \"on\" ? \" on\" : \"\"}`", `"switch"`)],
    ["the drawn switch is read out beside the row's own word", DEVICE_SWITCH, DEVICE_SWITCH.replace(`, "aria-hidden": "true" }`, " }")],
    ["a refused switch can be pressed", REFUSED_HOW, `...(refused ? { "aria-disabled": "true" } : {})`],
    ["a refused switch is not said to be one that cannot be pressed", REFUSED_HOW, `...(refused ? { disabled: "" } : {})`],
    ["a refused switch has the shape of one that is off", "${refused ? \" cant\" : \"\"}", ""],
    ["a switch never asked for is drawn as refused", `const refused = state === "refused";`, `const refused = state !== "on" && state !== "off";`],
    ["a sentence stands by the refused switch", DEVICE_NAME, `        el("div", {}, NOTIFY_NAME, ...(refused ? [el("small", {}, "Blocked in this browser's settings")] : [])),\n`],
    ["the device's switch has a second thing to press: its name is a link", DEVICE_NAME, `        el("div", {}, el("a", { href: "#" }, NOTIFY_NAME)),\n`],
    ["the bell of the device's switch is read out", DEVICE_BELL, DEVICE_BELL.replace(`, "aria-hidden": "true" }`, " }")],
    ["the device's switch has no bell", DEVICE_BELL, `el("span", { class: "notify-mark", "aria-hidden": "true" }),`],
    ["the drawn switch stands before the name", `${DEVICE_NAME}        ${DEVICE_SWITCH}`, `        ${DEVICE_SWITCH}\n${DEVICE_NAME.replace(/\n$/, "")}`],
    ["a browser with no such notifications is shown the device's switch", DEVICE_ROWS, `...[el("div", { class: "rule" }), notifySwitch(el, state === "none" ? "ask" : state, NOTIFY_SWITCH)],`],
    ["the device's switch joins the frame of the rows before it", DEVICE_ROWS, DEVICE_ROWS.replace(`[el("div", { class: "rule" }), notifySwitch(`, "[notifySwitch(")],
    ["the device's switch in Settings has the id of the one in the list of alerts", `export const NOTIFY_SWITCH = "notify-switch";`, `export const NOTIFY_SWITCH = "alerts-ask";`],
    ["the device's switch in Settings is drawn on whatever the state", DEVICE_ROWS, DEVICE_ROWS.replace("notifySwitch(el, state, NOTIFY_SWITCH)", `notifySwitch(el, "on", NOTIFY_SWITCH)`)],
    ["the apps' switches have no name over them", GROUP, ""],
    ["the apps' switches are named Notifications", `export const BADGES_NAME = "Badges and alerts";`, `export const BADGES_NAME = "Notifications";`],
    ["the name over the apps' switches has no id", GROUP, GROUP.replace(`, id: BADGES_GROUP }`, " }")],
    ["the apps' switches are in the order of the alphabet", "...apps.map(({ app, name, mark }) => {", "...[...apps].sort((a, b) => a.name.localeCompare(b.name)).map(({ app, name, mark }) => {"],
    ["with no app the group's name stands alone", IF_APPS, "    ...(apps.length >= 0\n        ? ["],
    ["the apps' switches are gone where the device's is refused", IF_APPS, `    ...(apps.length && state !== "refused"\n        ? [`],
    ["the apps' switches are gone where the browser has no such notifications", IF_APPS, `    ...(apps.length && state !== "none"\n        ? [`],
    ["every app's switch is drawn on", FOLLOWED, "const on = true;"],
    ["an app's switch is off until it is switched on", FOLLOWED, "const on = switches?.[app] === true;"],
    ["an app named as a member every object has is drawn off", FOLLOWED, "const on = !(app in (switches ?? {}));"],
    ["an app's switch is pressed as the device's is", APP_ROW, APP_ROW.replace(`"data-do": BADGE_DO`, `"data-do": NOTIFY_DO`)],
    ["an app's switch names its app by the listed name", APP_ROW, APP_ROW.replace(`"data-app": app }`, `"data-app": name }`)],
    ["an app's switch is no button", APP_ROW, APP_ROW.replace(`el("button", { class: "item`, `el("div", { class: "item`)],
    ["an app's switch is not of the kind a row of Settings is", APP_ROW, APP_ROW.replace(`"item switch-row badge-row"`, `"switch-row badge-row"`)],
    ["an app's switch is no switch to who does not see it", APP_ROW, APP_ROW.replace(` role: "switch",`, "")],
    ["an app is named by its account, not as Home lists it", APP_ROW, APP_ROW.replace(`el("div", {}, name)`, `el("div", {}, app)`)],
    ["an app's switch has no mark", APP_ROW, APP_ROW.replace(` }, mark, el("div"`, ` }, el("div"`)],
    ["an app's switch has a second thing to press: its name is a link", APP_ROW, APP_ROW.replace(`el("div", {}, name)`, `el("div", {}, el("a", { href: "#" }, name))`)],
    ["an app switched off is said on to who does not see it", APP_ROW, APP_ROW.replace(`"aria-checked": String(on)`, `"aria-checked": "true"`)],
    ["an app switched off is drawn on", APP_ROW, APP_ROW.replace("`switch${on ? \" on\" : \"\"}`", `"switch on"`)],
    ["the app's name stands before its mark", APP_ROW, APP_ROW.replace(`mark, el("div", {}, name)`, `el("div", {}, name), mark`)],
];

const SAID = "(typeof said === \"number\" && Number.isInteger(said) && said > 0 && said <= 0xffff_ffff ? said : NOT_KNOWN);";
const TAKEN_TIME = "if (told === NOT_KNOWN || (time !== NOT_KNOWN && told <= time)) return;";
const MAY_ASK = "if (!wanted || !live || asked) return;";
const COMES_LIVE = "            if (!live || another) asked = false;\n";
const ASKS_IT = "deps.ask().then(take, () => undefined);";
const HEARS_IT = "    const heard = (record: unknown) => take(typeof record === \"object\" && record !== null ? (record as { time?: unknown }).time : undefined);\n";
const HEARD_WHILE = "            if (on) unhear ??= deps.hear(heard);\n";
const CLOCK_FAULTS = [
    ["0 counts as a time", SAID, SAID.replace("said > 0", "said >= 0")],
    ["a part of a second counts as a time", SAID, SAID.replace("Number.isInteger(said) && ", "")],
    ["more than 32 bits hold counts as a time", SAID, SAID.replace(" && said <= 0xffff_ffff", "")],
    ["the last second 32 bits hold is no time", SAID, SAID.replace("said <= 0xffff_ffff", "said < 0xffff_ffff")],
    ["a text of digits counts as a time", SAID, "(Number.isInteger(Number(said)) && Number(said) > 0 && Number(said) <= 0xffff_ffff ? Number(said) : NOT_KNOWN);"],
    ["until the plugin says a time, the device's clock is the time", "    let time: ChainTime = NOT_KNOWN;\n", "    let time: ChainTime = Math.floor(Date.now() / 1000);\n"],
    ["the plugin is asked though nobody wants the time", MAY_ASK, "if (!live || asked) return;"],
    ["the plugin is asked before its host says it is live", MAY_ASK, "if (!wanted || asked) return;"],
    ["the plugin is asked at every word of its host", MAY_ASK, "if (!wanted || !live) return;"],
    ["another session of the host, or the host connected again, is not asked", COMES_LIVE, ""],
    ["another session of the host is not asked", COMES_LIVE, "            if (!live) asked = false;\n"],
    ["the host connected again is not asked", COMES_LIVE, "            if (another) asked = false;\n"],
    ["a host that says it is not live counts as live", "            live = isLive;\n", "            live = true;\n"],
    ["the host's word does not have the plugin asked", "            live = isLive;\n            ask();", "            live = isLive;"],
    ["wanted while the host is live already: not asked until the host speaks again", "            wanted = on;\n            ask();", "            wanted = on;"],
    ["once wanted, wanted for good", "            wanted = on;\n", "            wanted ||= on;\n"],
    ["another account: its host is taken for the one before", "        forget() {\n            live = false;\n        },", "        forget() {},"],
    ["the plugin's answer is not taken", ASKS_IT, "deps.ask().then(() => undefined, () => undefined);"],
    ["a question that fails is asked again at once", ASKS_IT, "deps.ask().then(take, () => void ((asked = false), ask()));"],
    ["the plugin's event is not heard", HEARD_WHILE, "            if (on) void deps.hear;\n"],
    ["the event's record is taken for the time itself", HEARS_IT, "    const heard = (record: unknown) => take(record);\n"],
    ["the plugin's event is heard though nobody wants the time", HEARS_IT, `${HEARS_IT}    deps.hear(heard);\n`],
    ["each time it is said to be wanted, the event is heard by one more", HEARD_WHILE, "            if (on) unhear = deps.hear(heard);\n"],
    ["nobody wants the time any more: the event is still heard", "                unhear?.();\n                unhear = undefined;\n", "                unhear = undefined;\n"],
    ["wanted again: the event is not heard again", "                unhear?.();\n                unhear = undefined;\n", "                unhear?.();\n"],
    ["wanted again after a while it was not: the plugin is not asked again", "                asked = false;\n            }\n            wanted = on;\n", "            }\n            wanted = on;\n"],
    ["an earlier time is taken", TAKEN_TIME, "if (told === NOT_KNOWN) return;"],
    ["the same time is told again", TAKEN_TIME, TAKEN_TIME.replace("told <= time", "told < time")],
    ["no time after a time makes it not known again", TAKEN_TIME, "if (told === NOT_KNOWN) return void (time = NOT_KNOWN);\n        if (time !== NOT_KNOWN && told <= time) return;"],
    ["whoever follows the time is not told", "        for (const tell of [...subs]) tell(told);\n", ""],
    ["who stopped following the time is still told", "return () => void subs.delete(tell);", "return () => undefined;"],
];

const OWN_HOST = "            if (app === deps.own) clock.hostSaid(live, another);";
const WATCH_HANDS = "            if (now !== NOT_KNOWN) hand(now);\n";
const RUNS_AS = "            host.user = user;\n";
const OVER = "            if (another) for (const over of [...host.over]) over();\n";
const DOOR_FAULTS = [
    ["while the time is not known, whoever watches is handed the device's clock", WATCH_HANDS, "            hand(now !== NOT_KNOWN ? now : Math.floor(Date.now() / 1000));\n"],
    ["a watch opened once the time is known is not handed it", WATCH_HANDS, ""],
    ["a watch that is opened does not have the plugin asked", "            watching++;\n            clock.want(signedIn);\n", "            watching++;\n"],
    ["a watch that is stopped is still handed the time", "            return () => {\n                stop();\n", "            return () => {\n"],
    ["a watch that is stopped still counts as watching", "                watching--;\n", ""],
    ["the last watch stopped: the time is still wanted", "                watching--;\n                clock.want(signedIn && watching > 0);\n", "                watching--;\n"],
    ["nobody signed in counts as somebody", "            signedIn = who !== null;\n", "            signedIn = true;\n"],
    ["signed out: the time is still wanted", "            signedIn = who !== null;\n            clock.want(signedIn && watching > 0);\n", "            signedIn = who !== null;\n"],
    ["any app's host saying it is live has the dock's plugin asked", OWN_HOST, "            clock.hostSaid(live, another);"],
    ["the dock's own host is not heard", OWN_HOST, "            if (app !== deps.own) clock.hostSaid(live, another);"],
    ["the dock's own host is taken for live whatever it says", OWN_HOST, OWN_HOST.replace("(live, another)", "(true, another)")],
    ["another session of the dock's own host is not said to the clock", OWN_HOST, OWN_HOST.replace("(live, another)", "(live, false)")],
    ["the chain's time is asked of each app's plugin, not the dock's own", "ask: () => deps.ask(deps.own, CHAIN_TIME)", `ask: () => deps.ask("wallet1", CHAIN_TIME)`],
    ["the time's event is not heard", "hear: (handler) => deps.hear(deps.own, CHAIN_TIME_CHANGED, handler)", "hear: () => () => undefined"],
    ["one of two who watch the time stops: it is wanted no longer", "                watching--;\n                clock.want(signedIn && watching > 0);\n", "                watching--;\n                clock.want(false);\n"],
    ["an app's badge is asked of the dock's own plugin", "            call: (method) => deps.ask(app, method),", "            call: (method) => deps.ask(deps.own, method),"],
    ["an app's event is heard on the dock's own channel", "            on: (event, handler) => deps.hear(app, event, handler),", "            on: (event, handler) => deps.hear(deps.own, event, handler),"],
    ["an app that is followed no longer is still heard", "            on: (event, handler) => deps.hear(app, event, handler),", "            on: (event, handler) => (deps.hear(app, event, handler), () => undefined),"],
    ["who a host runs as is not kept", RUNS_AS, ""],
    ["a channel runs as whoever its host was first said to run as", RUNS_AS, "            host.user ||= user;\n"],
    ["another session of an app's host is not told to who follows it", OVER, ""],
    ["every word of an app's host counts as another session", OVER, "            for (const over of [...host.over]) over();\n"],
    ["another session of one app's host is told to who follows any app", OVER, "            if (another) for (const of of hosts.values()) for (const over of [...of.over]) over();\n"],
    ["another account: the channels still run as the one before", "            for (const host of hosts.values()) host.user = \"\";\n", ""],
    ["another account: the dock's host of before is taken for the next", "            clock.forget();\n", ""],
];

const GIVES = "            for (const tell of [...heard.told]) tell(block, record);";
const DOOR_MADE = "const badge = badgeDoor({ own: DOCK, ask, hear: (app, event, tell) => hear(app, event, (_block, record) => tell(record)) });";
const LIVE_FAULTS = [
    ["an event reaches whoever hears it without its record", GIVES, "            for (const tell of [...heard.told]) tell(block, undefined);"],
    ["the block an event is of is handed on as its record", DOOR_MADE, DOOR_MADE.replace("(_block, record) => tell(record)", "(block) => tell(block)")],
    ["the chain's time is asked of another app's plugin than the dock's own", DOOR_MADE, DOOR_MADE.replace("own: DOCK", "own: FUEL_APP")],
    ["the badges' questions are not put through the door", DOOR_MADE, DOOR_MADE.replace("ask, hear", `ask: () => Promise.reject(new Error("not asked")), hear`)],
    ["another account is not said to the badges' channels", "            badge.began(now);\n", ""],
];

const CARRY_SOURCE = readFileSync(path.join(here, "carry.ts"), "utf8");
const RUNS = `                    deps.hostRuns?.(mine.app, userOfState(m.payload) ?? "", !!session && before !== undefined && session !== before, status === "live");\n`;
const ENDS = "                    if (mine.session !== undefined && session !== undefined && session !== mine.session) endAsks(mine, SESSION_ENDED);\n";
/** From where what was asked of the last session is ended, to where who the host runs as is said. */
const ENDS_TO_RUNS = CARRY_SOURCE.slice(CARRY_SOURCE.indexOf(ENDS), CARRY_SOURCE.indexOf(RUNS) + RUNS.length);
const CARRY_FAULTS = [
    ["who a host runs as is said as the dock's own person, not in the state's word", RUNS, RUNS.replace(`userOfState(m.payload) ?? ""`, "runsAs")],
    ["a host's first numbered session is said to be another", RUNS, RUNS.replace("before !== undefined && ", "")],
    ["a host that is starting again is said to be another session", RUNS, RUNS.replace("!!session && ", "")],
    ["the same session said again is said to be another", RUNS, RUNS.replace(" && session !== before", "")],
    ["another session is never said to be another", RUNS, RUNS.replace("!!session && before !== undefined && session !== before", "false")],
    ["who a host runs as is said under the dock's own name, whatever app's channel said it", RUNS, RUNS.replace("mine.app", "DOCK")],
    ["who a host runs as is never said", RUNS, ""],
    ["a host is said to be live whatever it says", RUNS, RUNS.replace(`status === "live"`, "true")],
    ["a host that is not connected for now is said to be live", RUNS, RUNS.replace(`status === "live"`, `status !== "starting"`)],
    ["a host is never said to be live", RUNS, RUNS.replace(`status === "live"`, "false")],
    ["another session is said before what was asked of the last one was ended", ENDS_TO_RUNS, `${RUNS}${ENDS_TO_RUNS.replace(RUNS, "")}`],
];

const PLAN = "known.account === null || known.parted ? { who: null, apps: [] } : { who: known.account, apps: known.listed && known.settled ? followedOf(known.apps, known.switches) : [] };";
const BELL = "bell: (): number | undefined => (keeper.known() ? keeper.unseen() : undefined),";
const RAISED_FOR = `who: () => (as === null ? "" : String(accountNumberFromString(as))),`;
const HOME_FAULTS = [
    ["nobody signed in: the apps handed in are followed all the same", PLAN, PLAN.replace("{ who: null, apps: [] }", "{ who: null, apps: followedOf(known.apps, known.switches) }")],
    ["this device's supervisor is not the account's: its badges are followed all the same", PLAN, PLAN.replace("known.account === null || known.parted ?", "known.account === null ?")],
    ["the apps are asked before the account's settings are the ones to go by", PLAN, PLAN.replace("known.listed && known.settled ?", "known.listed ?")],
    ["the apps this device kept from before are asked before the store has said the account's", PLAN, PLAN.replace("known.listed && known.settled ?", "known.settled ?")],
    ["an app whose switch is off is followed", PLAN, PLAN.replace("followedOf(known.apps, known.switches)", "[...known.apps]")],
    ["the apps are followed in the alphabet's order, not the store's", PLAN, PLAN.replace("followedOf(known.apps, known.switches)", "followedOf(known.apps, known.switches).sort()")],
    ["what the page knows is not said to the keeper", "            keeper.follow(plan.who, plan.apps);\n", ""],
    ["every app handed in is followed, whatever the plan", "            keeper.follow(plan.who, plan.apps);\n", "            keeper.follow(plan.who, known.apps);\n"],
    ["a bell with no number while nothing can be known", BELL, "bell: (): number | undefined => keeper.unseen(),"],
    ["no bell, ever", BELL, "bell: (): number | undefined => undefined,"],
    ["the bell carries how many alerts there are, seen or not", BELL, "bell: (): number | undefined => (keeper.known() ? keeper.rows().length : undefined),"],
    ["no icon has a count", "        counts: () => keeper.counts(),", "        counts: () => ({}),"],
    ["the list has no rows", "        rows: () => keeper.rows(),", "        rows: () => [],"],
    ["opening the list is not seeing", "        opened: () => keeper.opened(),", "        opened: () => undefined,"],
    ["the list put away: its rows are drawn as new the next time", "        closed: () => keeper.closed(),", "        closed: () => undefined,"],
    ["whoever draws is never told", "subscribe: (draw: () => void) => keeper.subscribe(draw),", "subscribe: (_draw: () => void) => () => undefined,"],
    ["who stopped being told is still told", "subscribe: (draw: () => void) => keeper.subscribe(draw),", "subscribe: (draw: () => void) => (keeper.subscribe(draw), () => undefined),"],
    ["a notice's press brings its app forward at its first page, not the notice's place", "        deps.show(app, place);\n", "        deps.show(app, deps.origin(app));\n"],
    ["a notice its app says no longer brings the app forward", "        if (place === null) return false;\n", "        if (place === null) return (deps.show(app, deps.origin(app)), true);\n"],
    ["a press that opened nothing says it opened", "        if (place === null) return false;\n", "        if (place === null) return true;\n"],
    ["a press that opened says it opened nothing", "        deps.show(app, place);\n        return true;", "        deps.show(app, place);\n        return false;"],
    ["an app's own address is not the one handed in", "        origin: deps.origin,", "        origin: () => \"https://elsewhere.example\","],
    ["what was seen is kept under one name for every chain", "kept: keptMarks(deps.storage, deps.chain),", "kept: keptMarks(deps.storage, \"chain\"),"],
    ["what is new is handed to nobody", "        announce: (app, notices) => tells.announce(app, notices),\n", ""],
    ["notifications are raised for nobody", RAISED_FOR, `who: () => "",`],
    ["a notification is raised under the account's name as the page spells it", RAISED_FOR, `who: () => as ?? "",`],
    ["who is followed is not kept for what is raised", "            as = plan.who;\n", ""],
    ["a notification is raised under the app's account, not its listed name", "        name: deps.name,", "        name: (app) => app,"],
    ["a notification's press does not bring the window forward", "        focus: deps.focus,", "        focus: () => undefined,"],
    ["a notification's press opens nothing", "        open: (app, id) => void open(app, id),", "        open: () => undefined,"],
    ["a notification is raised while the window is in sight", "        hidden: deps.hidden,", "        hidden: () => true,"],
    ["the switch kept off on this device is not regarded when a notice comes", "        switchedOff: () => kept.off(),", "        switchedOff: () => false,"],
    ["the switch shows on though it was switched off here", "notifyNow: (): NotifyState => notifyState(deps.device(), kept.off()),", "notifyNow: (): NotifyState => notifyState(deps.device(), false),"],
    ["a press on the switch asks nobody and changes nothing", "notifyPress: () => notifyPress(deps.device(), kept),", "notifyPress: () => Promise.resolve(),"],
    ["the device's clock is taken for the chain's time", "        chainTime: deps.hooks.chainTime,", "        chainTime: (onItem) => (onItem({ pending: false, followed: true, data: Math.floor(Date.now() / 1000) }), () => undefined),"],
    ["every app's badge is asked of one app's plugin", "        channel: deps.hooks.badgeChannel,", "        channel: () => deps.hooks.badgeChannel(\"wallet1\"),"],
    ["what is read of the page says nobody is followed", "reading: () => ({ as, known:", "reading: () => ({ as: null, known:"],
    ["what is read of the page says nothing was refused", "refused: keeper.refused() }),", "refused: {} }),"],
];

const CLEAN_BADGES = "(!value || typeof value !== \"object\" || Array.isArray(value) ? undefined : switchesOf(value, isApp));";
const DESK_FAULTS = [
    ["the switches are not taken from the settings", "    ...(cleanBadges(values.badges) ? { badges: cleanBadges(values.badges) } : {}),\n", ""],
    ["the switches are taken as they are written, on or off, whatever the name", CLEAN_BADGES, CLEAN_BADGES.replace("switchesOf(value, isApp)", "(value as Record<string, boolean>)")],
    ["a name that is no app's is taken among the switches", CLEAN_BADGES, CLEAN_BADGES.replace("switchesOf(value, isApp)", "switchesOf(value, () => true)")],
    ["a list is taken as switches", CLEAN_BADGES, CLEAN_BADGES.replace(" || Array.isArray(value)", "")],
    ["a word is taken as switches", CLEAN_BADGES, CLEAN_BADGES.replace(` || typeof value !== "object"`, "")],
    ["nothing is taken as switches", CLEAN_BADGES, CLEAN_BADGES.replace("!value || ", "")],
    ["a record that switches nothing off is dropped", CLEAN_BADGES, "(!value || typeof value !== \"object\" || Array.isArray(value) || !Object.keys(switchesOf(value, isApp)).length ? undefined : switchesOf(value, isApp));"],
];

const W_SHOW = "        closePanel();\n        endWelcome();\n        tryAgain(app);\n        show(app, `${at.pathname}${at.search}${at.hash}`, true, undefined, \"pressed\");\n";
const W_KNOWN_END = "        settled: !!settings && (rolePath.length > 0 || settingsTried === settings),\n    });\n";
const W_DRAWN = "    // (Whose badges are followed, and of which apps: by what is known now.)\n    followBadges();\n    drawTop();\n    drawPanels();\n";
const W_TRIED = "            settingsTried = mine;\n            followBadges();\n";
const W_UNSEEN = "    const unseen = who ? badgeHome.bell() : undefined;\n";
const W_BELL = "    bellAs(bell, alertsBell(el, unseen ?? 0, panel === \"alerts\"));\n";
const W_SUBSCRIBED = "    if (panel === \"alerts\" && badgeHome.bell() === undefined) closePanel();\n    drawTop();\n    drawPanels();\n    drawLauncher();\n";
const W_POSTED = "whenPosted($(\"bg-notice-root\"), () => {\n    if (panel === \"alerts\") closePanel();\n});\n";
const W_BELL_PRESS = "return panel === \"alerts\" ? closePanel() : openPanel(\"alerts\");";
const W_ROW_PRESS = "    if (alert) return void badgeHome.open(alert.getAttribute(ALERT_APP) ?? \"\", alert.getAttribute(ALERT_ID) ?? \"\");\n";
const W_NOTIFY = "            return void badgeHome.notifyPress().then(() => drawPanels());\n";
const W_TURNED = "            putSettings({ badges: badgeTurned(now, app, !followsBadge(now, app)) });\n            draw();\n";
const W_HOST = "        hostRuns: (app, user, another, live) => hooks.hostRuns(app, user, another, live),\n";
/** The faults in the page's own use of the badges (main.ts): what a careless edit of the page makes. */
const WIRING_FAULTS = [
    ["the holder is handed hooks whose chain's time is never told", "homeBadges({\n    hooks,\n", "homeBadges({\n    hooks: { badgeChannel: hooks.badgeChannel, chainTime: () => () => undefined },\n"],
    ["every chain is one chain to what this device keeps", "    chain: NETWORK,\n", "    chain: \"\",\n"],
    ["an app's address is taken to be the dock's own", "    origin: (app) => originOf(app, here),\n    device:", "    origin: () => location.origin,\n    device:"],
    ["what was seen is kept for as long as the tab is, not on the device", "storage: { getItem: (key) => localStorage.getItem(key), setItem: (key, value) => localStorage.setItem(key, value), removeItem: (key) => localStorage.removeItem(key) },", "storage: { getItem: (key) => sessionStorage.getItem(key), setItem: (key, value) => sessionStorage.setItem(key, value), removeItem: (key) => sessionStorage.removeItem(key) },"],
    ["the browser is taken to have no notifications", "    device: (): Device | undefined => (typeof Notification === \"undefined\" ? undefined : Notification),\n", "    device: (): Device | undefined => undefined,\n"],
    ["a window that has not the keys is taken to be out of sight", "    hidden: () => document.visibilityState === \"hidden\",\n", "    hidden: () => !document.hasFocus(),\n"],
    ["a notification's press does not bring the window forward", "    focus: () => window.focus(),\n", "    focus: () => undefined,\n"],
    ["a notification is raised under the app's account, not what the dock's list calls it", "    name: (app) => appOf(app)?.name ?? app,\n    focus:", "    name: (app) => app,\n    focus:"],
    ["a notice's press leaves the list open over the app", W_SHOW, W_SHOW.replace("        closePanel();\n", "")],
    ["a notice's press opens its app where it was last, not at the notice's place", W_SHOW, W_SHOW.replace("`${at.pathname}${at.search}${at.hash}`", "undefined")],
    ["a notice's press frames the app by a way of its own, past the one rule", W_SHOW, W_SHOW.replace("        show(app, ", "        showVisitor(app, ").replace(", true, undefined, \"pressed\");", ", true);")],
    ["the badges are asked again on a timer", W_KNOWN_END, `${W_KNOWN_END}window.setInterval(() => followBadges(), 60_000);\n`],
    ["an app is named among those followed", "        apps: apps.map((one) => one.app),\n", "        apps: [...apps.map((one) => one.app), FUEL_APP],\n"],
    ["what the page knows is not said when it draws", W_DRAWN, W_DRAWN.replace("    followBadges();\n", "")],
    ["what the page knows is said after the bar and the panels were drawn", W_DRAWN, "    drawTop();\n    drawPanels();\n    followBadges();\n"],
    ["in a role the person's own badges are followed", "        account: who ? inUse(who, rolePath) : null,\n", "        account: who,\n"],
    ["the badges are followed though this device's supervisor is another account's", "        parted: apart !== undefined,\n", "        parted: false,\n"],
    ["the apps this device kept from before are taken for the store's word", "        listed: dockRead,\n", "        listed: true,\n"],
    ["the account's switches are not handed on", "        switches: settings?.get().badges,\n", "        switches: undefined,\n"],
    ["the apps are followed before the account's settings were read", W_KNOWN_END, W_KNOWN_END.replace("!!settings && (rolePath.length > 0 || settingsTried === settings)", "true")],
    ["in a role the settings are waited for, and no file of theirs is ever read", W_KNOWN_END, W_KNOWN_END.replace("(rolePath.length > 0 || settingsTried === settings)", "settingsTried === settings")],
    ["the settings' file was tried, and that is not kept", W_TRIED, "            followBadges();\n"],
    ["the settings' file was tried, and the page does not say what it knows", W_TRIED, "            settingsTried = mine;\n"],
    ["the settings of an account that is gone count as tried for the next", W_TRIED, "            settingsTried = settings;\n            followBadges();\n"],
    ["once the two keepers agree again the settings' file is not read", "        apart = undefined;\n        // (The two had parted when the file was to be read, above: read now.)\n        if (syncedAt === 0) syncSettings();\n", "        apart = undefined;\n"],
    ["the supervisor's word of each host does not reach the hooks", W_HOST, ""],
    ["every host is said to be live, whatever it says", W_HOST, W_HOST.replace("another, live),", "another, true),")],
    ["no icon of the home screen has a count", "        counts: badgeHome.counts(),\n", "        counts: {},\n"],
    ["a bell for nobody", W_UNSEEN, "    const unseen = badgeHome.bell();\n"],
    ["a bell while nothing can be said of any app", "    bell.hidden = unseen === undefined;\n", "    bell.hidden = !who;\n"],
    ["the bell carries how many alerts there are, seen or not", W_BELL, W_BELL.replace("unseen ?? 0", "badgeHome.rows().length")],
    ["the bell never says its list is open", W_BELL, W_BELL.replace("panel === \"alerts\"", "false")],
    ["the list's rows are named by the apps' accounts", "alertsPanel(el, mark, badgeHome.rows(), (app) => appOf(app)?.name ?? app, badgeHome.notifyNow() === \"ask\");", "alertsPanel(el, mark, badgeHome.rows(), (app) => app, badgeHome.notifyNow() === \"ask\");"],
    ["the switch stands at the top of the list whatever the browser says", "alertsPanel(el, mark, badgeHome.rows(), (app) => appOf(app)?.name ?? app, badgeHome.notifyNow() === \"ask\");", "alertsPanel(el, mark, badgeHome.rows(), (app) => appOf(app)?.name ?? app, true);"],
    ["Settings has no switch for notifications or for any app", "            ...notifyRows(el, badgeHome.notifyNow(), apps.map((one) => ({ app: one.app, name: one.name, mark: mark(one.app, one.name) })), settings?.get().badges),\n", ""],
    ["Settings draws every app's switch as on", "settings?.get().badges),\n            synced ?", "undefined),\n            synced ?"],
    ["the home screen is not drawn again when an app says another count", W_SUBSCRIBED, W_SUBSCRIBED.replace("    drawLauncher();\n", "")],
    ["the bar is not drawn again when the number by the bell is another", W_SUBSCRIBED, W_SUBSCRIBED.replace("    drawTop();\n", "")],
    ["the list stays open with no bell", W_SUBSCRIBED, W_SUBSCRIBED.replace("    if (panel === \"alerts\" && badgeHome.bell() === undefined) closePanel();\n", "")],
    ["the list stays over a notice of Home's own that is posted", W_POSTED, ""],
    ["the list stays over a question of Home's own that comes up", "    if (up && panel === \"alerts\") closePanel();\n", ""],
    ["what the holder has cannot be read from the page", "        return badgeHome.reading();\n", "        return {};\n"],
    ["a press on the bell never closes its list", W_BELL_PRESS, "return openPanel(\"alerts\");"],
    ["opening the list is not seeing", "    if (which === \"alerts\" && moved) badgeHome.opened();\n", ""],
    [
        "the list is seen before it is the panel that is open",
        "    panel = which;\n    forgot = false;\n    document.body.dataset.panel = which;\n    // (OPENING THE LIST OF ALERTS IS SEEING: the number by the bell clears, and what it lists is kept as seen.)\n    if (which === \"alerts\" && moved) badgeHome.opened();\n",
        "    forgot = false;\n    if (which === \"alerts\" && moved) badgeHome.opened();\n    panel = which;\n    document.body.dataset.panel = which;\n",
    ],
    ["the list of before is put away once another panel is the one that is open", "    if (panel === \"alerts\" && moved) badgeHome.closed();\n    panel = which;\n", "    panel = which;\n    if (panel === \"alerts\" && moved) badgeHome.closed();\n"],
    ["another panel opened over the list: its rows are drawn as new the next time", "    if (panel === \"alerts\" && moved) badgeHome.closed();\n", ""],
    ["the list closed: its rows are drawn as new the next time", "    if (was === \"alerts\") badgeHome.closed();\n", ""],
    ["a row's press opens whatever notice is first", W_ROW_PRESS, W_ROW_PRESS.replace("alert.getAttribute(ALERT_ID) ?? \"\"", "badgeHome.rows()[0]?.id ?? \"\"")],
    ["a row's press also closes the list where nothing opened", W_ROW_PRESS, "    if (alert) return void (badgeHome.open(alert.getAttribute(ALERT_APP) ?? \"\", alert.getAttribute(ALERT_ID) ?? \"\"), closePanel());\n"],
    ["a press anywhere in the list opens its first notice", "const alert = target.closest<HTMLElement>(`#${ALERTS_PANEL} [${ALERT_APP}]`);", "const alert = document.querySelector<HTMLElement>(`#${ALERTS_PANEL} [${ALERT_APP}]`);"],
    ["the browser is asked a turn after the press", W_NOTIFY, "            return void Promise.resolve().then(() => badgeHome.notifyPress()).then(() => drawPanels());\n"],
    ["the switch is not drawn again when the browser has answered", W_NOTIFY, "            return void badgeHome.notifyPress();\n"],
    ["an app's switch can only be turned off", W_TURNED, W_TURNED.replace("!followsBadge(now, app)", "false")],
    ["an app's switch is written and the app is still followed until something else draws", W_TURNED, W_TURNED.replace("            draw();\n", "")],
    ["an app's switch is turned for a name that is no app's", "        case BADGE_DO: {\n            // THE PERSON TURNS AN APP'S SWITCH \"Badges and alerts\": one of the account's settings. Off: that app is\n            // asked nothing from now, and its count and its alerts are gone (`followBadges`, in `draw`).\n            const app = t.dataset.app;\n            if (!who || !settings || !app || !isApp(app)) return;", "        case BADGE_DO: {\n            const app = t.dataset.app;\n            if (!who || !settings || !app) return;"],
];

/** The parts: the file the faults go into, and its tests. */
const SETS = [
    { name: "badge-core", model: "badge-core.ts", tests: "badge-core.test.ts", faults: CORE_FAULTS },
    { name: "badges", model: "badges.ts", tests: "badges.test.ts", faults: BADGES_FAULTS },
    { name: "alerts-panel", model: "alerts-panel.ts", tests: "alerts-panel.test.ts", faults: PANEL_FAULTS },
    { name: "alerts-page", model: "alerts-page.ts", tests: "alerts-page.test.ts", faults: PAGE_FAULTS },
    { name: "hooks-dummy", model: "hooks-dummy.ts", tests: "hooks-dummy-badges.test.ts", faults: DUMMY_FAULTS },
    { name: "notify-core", model: "notify-core.ts", tests: "notify-core.test.ts", faults: NOTIFY_FAULTS },
    { name: "notify-settings", model: "notify-settings.ts", tests: "notify-settings.test.ts", faults: SETTINGS_FAULTS },
    { name: "chain-time", model: "chain-time.ts", tests: "chain-time.test.ts", faults: CLOCK_FAULTS },
    { name: "badge-door", model: "badge-door.ts", tests: "badge-door.test.ts", faults: DOOR_FAULTS },
    { name: "hooks-live", model: "hooks-live.ts", tests: "hooks-live-badges.test.ts", faults: LIVE_FAULTS },
    { name: "carry", model: "carry.ts", tests: "carry-host-runs.test.ts", faults: CARRY_FAULTS },
    { name: "badges-home", model: "badges-home.ts", tests: "badges-home.test.ts", faults: HOME_FAULTS },
    { name: "desk", model: "desk.ts", tests: "desk-badges.test.ts", faults: DESK_FAULTS },
    { name: "main", model: "main.ts", tests: "badges-wiring.test.ts", faults: WIRING_FAULTS },
];
/** `node src/badges.faults.mjs badges`: one part only. */
const only = process.argv[2];
const sets = SETS.filter((set) => !only || set.name === only);
if (!sets.length) throw new Error(`no such part: ${only} (${SETS.map((set) => set.name).join(", ")})`);

/**
 * A copy's imports: what stands beside the file in `src` (and above it) is named by its whole path, so that the copy
 * loads the tree's own; only the part itself (`./<its name>`) stays the copy beside it.
 */
const moved = (text, model) =>
    text.replace(/(\bfrom\s+|\bimport\s+)"(\.{1,2}\/[^"]+)"/g, (whole, lead, named) => (named === `./${model.replace(/\.ts$/, "")}` ? whole : `${lead}"${path.resolve(here, named)}"`));

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "badges-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

const tag = (set, n) => `${set.name}-${String(n).padStart(3, "0")}`;
let holes = 0;
/** The tests no planted fault has turned red: a test that stays here shows nothing. */
const idle = [];
try {
    for (const set of sets) {
        const source = readFileSync(path.join(here, set.model), "utf8");
        const tests = moved(readFileSync(path.join(here, set.tests), "utf8"), set.model);
        // (Copy 000 is the part as it is: every test must be green there.)
        const copies = [source, ...set.faults.map(([what, as, faulty]) => {
            const times = source.split(as).length - 1;
            if (times !== 1) throw new Error(`"${what}": the text to change is in ${set.model} ${times} times, not once:\n${as}`);
            if (as === faulty) throw new Error(`"${what}": the fault changes nothing`);
            return source.replace(as, () => faulty);
        })];
        copies.forEach((model, n) => {
            const dir = path.join(scratch, "src", tag(set, n));
            mkdirSync(dir, { recursive: true });
            writeFileSync(path.join(dir, set.model), moved(model, set.model));
            writeFileSync(path.join(dir, set.tests), tests);
        });
    }
    const report = path.join(scratch, "report.json");
    const run = spawnSync("yarn", ["vitest", "run", "--root", scratch, "--maxWorkers=4", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, maxBuffer: 64 * 1024 * 1024 });
    if (run.error) throw run.error;
    let results;
    try {
        results = JSON.parse(readFileSync(report, "utf8")).testResults;
    } catch {
        throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
    }
    for (const set of sets) {
        /** The tests of copy `n`, each by its whole name: all of them, and the failed ones. */
        const of = (n) => {
            const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(set, n));
            if (!file) throw new Error(`copy ${tag(set, n)} was not run:\n${run.stderr}`);
            // (A fault that keeps the file from loading turns every test of it red: that is said as such.)
            if (!file.assertionResults.length) return { every: [], failed: ["(the file did not load)"], broken: file.message ?? "" };
            return { every: file.assertionResults.map((test) => test.fullName), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.fullName) };
        };
        const sound = of(0);
        if (sound.broken !== undefined) throw new Error(`${set.tests} does not load before any fault is planted:\n${sound.broken}`);
        if (sound.failed.length) throw new Error(`${set.tests} is red before any fault is planted: ${sound.failed.join("; ")}`);
        console.log(`\n${set.model}  (${set.tests})\nno fault planted: every test green\n`);
        let left = sound.every.slice();
        set.faults.forEach(([what], at) => {
            const { failed, broken } = of(at + 1);
            // (A copy that does not load is not a fault a test saw: the fault is badly made.)
            if (broken !== undefined) throw new Error(`"${what}": the copy with this fault does not load:\n${broken}`);
            if (!failed.length) holes++;
            left = left.filter((name) => !failed.includes(name));
            console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
            for (const name of failed) console.log(`        -> ${name}`);
        });
        idle.push(...left.map((name) => `${set.tests}: ${name}`));
    }
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : "\nevery planted fault turned a test red");
console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
