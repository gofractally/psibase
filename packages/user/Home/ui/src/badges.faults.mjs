// Plants faults, one at a time, in what makes the apps' badges, and says which tests each turns red: the count as it
// is written and what a device keeps (badge-core.ts), who is followed and what a person is shown (badges.ts), the bell
// and the list as drawn (alerts-panel.ts), when the list gives way to a notice of Home's own (alerts-page.ts), and the
// dummy hooks' apps and chain (hooks-dummy.ts).
//
//   node src/badges.faults.mjs [badge-core|badges|alerts-panel|alerts-page|hooks-dummy]      (from packages/user/Home/ui; Node 22, offline)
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
];

const DRAWN = `JSON.stringify([picture.count, picture.refused ?? "", picture.notices.map((notice) => [String(notice.id), notice.at, notice.title, notice.text])]);`;
const READ_KEPT = "return number === 0n ? new Map() : marksOf(storage.getItem(MARKS_KEY), chain, String(number), (app) => appNamePattern.test(app));";
const WRITE_KEPT = "if (number !== 0n) storage.setItem(MARKS_KEY, withMarks(storage.getItem(MARKS_KEY), chain, String(number), marks));";
const WHILE_OPEN = "        if (open && picture.notices.length) {\n            for (const notice of picture.notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));\n            if (was.seen === undefined || picture.notices[0].id > was.seen) now.seen = picture.notices[0].id;\n        }";
const LATER = "if (typeof told.data !== \"number\" || Number.isNaN(told.data) || (time !== undefined && told.data <= time)) return;";
const ANOTHER = "                for (const app of [...following.keys()]) unfollow(app);\n                fresh.clear();\n                open = false;\n                account = who;\n                marks = who === null ? new Map() : deps.kept.read(who);";
const STATE = "state: () => ({ user: sameAccount(channel.state().user, as) ? as : channel.state().user })";
const UNSEEN = "for (const [app, of] of following) sum += unseenOf(of.picture?.notices ?? [], marks.get(app)?.seen);";
const ROWS = "return mergeNotices(said).map((notice) => ({ app: notice.app, id: String(notice.id), title: notice.title, text: notice.text, ago: agoOf(notice.at, time ?? notice.at), fresh: fresh.has(keyOf(notice.app, notice.id)) }));";
const OPENED_FRESH = "                for (const notice of notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));\n";
const OPENED_SEEN = "marks.set(app, { ...was, seen: notices[0].id });";
const PLACE = "return notice ? placeOf(deps.origin(app), notice.path) : null;";
const BADGES_FAULTS = [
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
    ["nobody is told to draw when an app's value comes", "            keep();\n        }\n        if (another) emit();\n    };", "            keep();\n        }\n    };"],
    ["whoever draws is told at every value and every block, changed or not", "            keep();\n        }\n        if (another) emit();\n    };", "            keep();\n        }\n        emit();\n    };"],
    ["a value with the same count is taken to draw the same", DRAWN, "JSON.stringify([picture.count]);"],
    ["a value with the same count and notices' ids is taken to draw the same, whatever its words", DRAWN, DRAWN.replace("[String(notice.id), notice.at, notice.title, notice.text]", "[String(notice.id), notice.at]")],
    ["a notice's text alone is not held to change what is drawn", DRAWN, DRAWN.replace("notice.title, notice.text]", "notice.title]")],
    ["a notice's time alone is not held to change what is drawn", DRAWN, DRAWN.replace("[String(notice.id), notice.at, ", "[String(notice.id), ")],
    ["a value that became refused, or is the form again, is taken to draw the same", DRAWN, DRAWN.replace(`picture.refused ?? "", `, "")],
    ["a notice's place alone has whoever draws told", DRAWN, DRAWN.replace("notice.title, notice.text]", "notice.title, notice.text, notice.path]")],
    ["only the first app handed in is followed", "            for (const app of apps) {\n                if (following.has(app)) continue;", "            for (const app of apps.slice(0, 1)) {\n                if (following.has(app)) continue;"],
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
    ["nobody signed in: the apps are followed all the same", "            const as = account;\n            if (as === null) {", `            const as = account ?? "nobody";\n            if (as === null) {`],
    ["nobody signed in: the chain's time is still watched", "                timeOff?.();\n                timeOff = undefined;\n", ""],
    ["signed out: nobody is told to draw", "                if (changed) emit();\n                return;", "                return;"],
    ["nobody is signed in, again: told to draw all the same", "                if (changed) emit();\n                return;", "                emit();\n                return;"],
    ["an app that is handed in no longer stays followed", "                if (apps.includes(app)) continue;\n                unfollow(app);\n                changed = true;", "                continue;"],
    ["an app that is followed already is followed anew, and asked again", "                if (following.has(app)) continue;\n                changed = true;", "                if (following.has(app)) unfollow(app);\n                changed = true;"],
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

/** The parts: the file the faults go into, and its tests. */
const SETS = [
    { name: "badge-core", model: "badge-core.ts", tests: "badge-core.test.ts", faults: CORE_FAULTS },
    { name: "badges", model: "badges.ts", tests: "badges.test.ts", faults: BADGES_FAULTS },
    { name: "alerts-panel", model: "alerts-panel.ts", tests: "alerts-panel.test.ts", faults: PANEL_FAULTS },
    { name: "alerts-page", model: "alerts-page.ts", tests: "alerts-page.test.ts", faults: PAGE_FAULTS },
    { name: "hooks-dummy", model: "hooks-dummy.ts", tests: "hooks-dummy-badges.test.ts", faults: DUMMY_FAULTS },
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
