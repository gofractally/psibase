// The Contacts page (../MOCK.md, sections 1 to 4): the list, the empty
// list, adding, changing and removing, saving the list and bringing it in.
// What is shown is WATCHED (hooks/use-contacts.ts, lib/plugin.ts): the
// plugin answers again whenever it changes. Every action is a call of the
// client plugin that answers nothing to draw: what became of it is the
// watches' next answer, never a command's own return.
import { accountNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { MoreHorizontal } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { Apps } from "@/components/apps";
import { AddContact, ChangeContact } from "@/components/contact-form";
import { ContactList } from "@/components/contact-list";
import { NoContacts, SignedOut } from "@/components/empty";
import { BringIn, BroughtIn, SaveList } from "@/components/transfer";
import { useContacts } from "@/hooks/use-contacts";
import {
    type Contact,
    type ContactsPlugin,
    type Granted,
    type Imported,
    type Outcome,
} from "@/lib/plugin";
import { saveAs } from "@/lib/save";
import { countLine, profilesUrl, why } from "@/lib/words";
import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";
import { Dialog, DialogContent } from "@shared/shadcn/ui/dialog";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from "@shared/shadcn/ui/dropdown-menu";
import { Input } from "@shared/shadcn/ui/input";

import { FIND, leaveField } from "@/lib/quiet";

/** What the page needs of the dock (common-lib's `dock` is one; main.tsx gives it). None: the page stands alone. */
export type Dock = { readonly framed: boolean; readonly ready: Promise<unknown | null>; open(app: string, path?: string): void };

/** The one dialog that is open. */
type Open =
    | { kind: "add" }
    | { kind: "change"; contact: Contact }
    | { kind: "save" }
    | { kind: "bring-in" }
    | { kind: "brought-in"; result: Imported }
    | { kind: "apps" };

export const App = ({ plugin, dock }: { plugin: ContactsPlugin; dock?: Dock }) => {
    const { user, status, rows, prefix, find, more, failure, notLive } = useContacts(plugin);
    const { mutate: signIn } = useConnectAccount();
    const [open, setOpen] = useState<Open | null>(null);
    const [apps, setApps] = useState<Granted[]>([]);
    const [fault, setFault] = useState<string | null>(null);
    /** At Contacts' own address (not in the dock's frame): known once the dock answered, or did not. Until then, no header. */
    const [standsAlone, setStandsAlone] = useState(!dock);
    useEffect(() => {
        if (!dock || dock.framed) return;
        let gone = false;
        void dock.ready.then((hello) => {
            if (!gone) setStandsAlone(!hello);
        });
        return () => {
            gone = true;
        };
    }, [dock]);
    // (A dialog's field is left before the dialog goes: a list a browser drew under it goes with the focus.)
    const close = useCallback(() => {
        leaveField();
        setOpen(null);
    }, []);

    /**
     * A command of a form: closes THAT form when done, else gives the plugin's sentence. (What the command changed
     * shows by the list's watch, which can be answered before the command's own answer comes: a dialog the person
     * opened meanwhile is not the one to close.)
     */
    const command = useCallback(
        async (answer: Promise<Outcome>): Promise<string | null> => {
            const mine = open;
            try {
                const outcome = await answer;
                if (outcome.problem) return outcome.text;
                leaveField();
                setOpen((now) => (now === mine ? null : now));
                return null;
            } catch (error) {
                return why(error);
            }
        },
        [open],
    );

    /** A row was pressed: the form is filled from the row as the list's watch said it. */
    const change = (account: string) => {
        const contact = rows.contacts.find((row) => row.account === account);
        if (contact) setOpen({ kind: "change", contact });
        setFault(null);
    };

    // AN ADDRESS THAT NAMES A CONTACT, `/?contact=<account>` (another app's "In contacts" link, opened by the dock):
    // that contact's sheet is opened, once the list is the account's, and the address is the list's again. An
    // account that is not a contact opens nothing: the address tells nobody whether it is one.
    // (That one contact is watched until it is said once: the sheet is the person's from then on.)
    const named = useRef(new URLSearchParams(window.location.search).get("contact"));
    useEffect(() => {
        const account = named.current;
        if (!account || !user) return;
        named.current = null;
        window.history.replaceState(null, "", window.location.pathname);
        if (!accountNamePattern.test(account)) return;
        let over = false;
        const stop = plugin.watchContact(account, (item) => {
            if (over) return;
            over = true;
            if (item.data) setOpen({ kind: "change", contact: item.data });
            // (Let go of once this answer is taken: the watch is not ended inside its own answer.)
            queueMicrotask(() => stop());
        });
        return () => {
            over = true;
            stop();
        };
    }, [user, plugin]);

    const showProfiles = async (on: boolean) => {
        try {
            await plugin.call("show_profiles", { on });
        } catch {
            // Profiles has not let Contacts read: the list's watch says so,
            // in the line below the list.
        }
    };

    /** "Go to Profiles": in the dock, the dock opens it (a link would load Profiles inside Contacts' frame). */
    const openProfiles = (event: { preventDefault: () => void }) => {
        if (!dock?.framed) return;
        event.preventDefault();
        dock.open("profiles", "/");
    };

    // PROFILES' QUESTION IS RAISED FROM THIS PAGE, ONCE EACH TIME THE PAGE IS LOADED. The plugin asks Profiles by
    // itself when it answers a list, and what it starts by itself cannot bring Profiles' question in front of
    // the user (a question is shown only on a call a view made: the host's rule). So when the plugin says Profiles
    // has not let Contacts read, the page asks once, as "Show them" does. Whether a question then comes up is
    // Profiles' to decide: a no is kept there and answers at once, and a question that was put off waits a day.
    const raised = useRef(false);
    const refused = !!status && status.contacts > 0 && status.profiles_on && status.profiles_refused;
    useEffect(() => {
        if (!refused || raised.current) return;
        raised.current = true;
        void plugin.call("show_profiles", { on: true }).catch(() => {});
    }, [plugin, refused]);

    const save = async (): Promise<string | null> => {
        try {
            saveAs("contacts.json", await plugin.call("export_list", {}));
            close();
            return null;
        } catch (error) {
            return why(error);
        }
    };

    const bringIn = async (text: string, replace: boolean): Promise<string | null> => {
        try {
            const result = await plugin.call("import_list", { text, replace });
            if (result.problem) return result.text;
            setOpen({ kind: "brought-in", result });
            return null;
        } catch (error) {
            return why(error);
        }
    };

    // The apps that may look up names: watched while they are shown.
    const showsApps = open?.kind === "apps";
    useEffect(() => {
        if (!showsApps) return;
        return plugin.watchPermissions((item) => {
            if (item.data) setApps(item.data);
            if (item.error !== undefined) setFault(item.error);
        });
    }, [plugin, showsApps]);

    const takeBack = async (app: string) => {
        try {
            await plugin.call("revoke", { app });
        } catch (error) {
            setFault(why(error));
        }
    };

    const body = () => {
        if (user === undefined) return null;
        if (user === "") return <SignedOut onSignIn={() => signIn()} />;
        if (!status) return null;
        if (status.contacts === 0)
            return <NoContacts onAdd={() => setOpen({ kind: "add" })} onBringIn={() => setOpen({ kind: "bring-in" })} />;
        return (
            <div className="mx-auto w-full max-w-3xl space-y-4 p-4">
                <p className="text-muted-foreground flex items-center gap-2 text-sm">
                    <span data-testid="count">{countLine(status.contacts)}</span>
                    {notLive && <span className="rounded border px-1.5 py-0.5 text-xs" data-testid="not-live">Not live</span>}
                </p>
                <div className="flex items-center gap-2">
                    <Input
                        value={prefix}
                        onChange={(event) => find(event.target.value)}
                        placeholder={FIND.example}
                        aria-label={FIND.label}
                        autoComplete="off"
                        className="max-w-xs"
                        data-testid="find"
                    />
                    <span className="ml-auto" />
                    <Button onClick={() => setOpen({ kind: "add" })} data-testid="add">Add a contact</Button>
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <Button variant="outline" size="icon" aria-label="More" data-testid="more-menu">
                                <MoreHorizontal />
                            </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end">
                            <DropdownMenuItem onSelect={() => setOpen({ kind: "save" })}>
                                Save my contacts as a file
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={() => setOpen({ kind: "bring-in" })}>
                                Bring in a saved list
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={() => setOpen({ kind: "apps" })}>
                                Apps that may look up names
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>
                </div>
                <ContactList contacts={rows.contacts} onOpen={change} />
                {rows.more && (
                    <p className="text-center">
                        <Button variant="outline" onClick={more} data-testid="show-more">Show more</Button>
                    </p>
                )}
                <p className="flex flex-wrap items-center justify-between gap-3 text-sm" data-testid="profiles-line">
                    {!status.profiles_on ? (
                        <>
                            People are shown by account name only. Show each person's profile (name, picture, a few words)?
                            <Button variant="outline" size="sm" onClick={() => void showProfiles(true)}>Show them</Button>
                        </>
                    ) : !status.profiles_refused ? (
                        <>
                            People are shown as their profiles say, from Profiles.
                            <Button variant="outline" size="sm" onClick={() => void showProfiles(false)}>Stop showing them</Button>
                        </>
                    ) : (
                        <>
                            Profiles has not let Contacts read people's profiles yet.
                            <span className="flex gap-2">
                                <Button variant="outline" size="sm" onClick={() => void showProfiles(true)} data-testid="ask-profiles">Ask again</Button>
                                <Button variant="outline" size="sm" asChild>
                                    <a href={profilesUrl(window.location)} onClick={openProfiles}>Go to Profiles</a>
                                </Button>
                            </span>
                        </>
                    )}
                </p>
            </div>
        );
    };

    const said = fault ?? failure;
    return (
        <div className="bg-background text-foreground flex min-h-svh flex-col">
            {/* NO HEADER IN THE DOCK ("one bar": Supervisor/DOCK-APPS.md, 3). What this strip holds is the app's name,
                the account and its menu, and the dock's bar shows all three. In the dock's frame the strip is NOT
                DRAWN AT ALL (not drawn and hidden): it is made only once the page knows it is at Contacts' own
                address. (`data-dock-hide`, the library's own rule, stays as the second guard.) */}
            {standsAlone && <header data-dock-hide className="flex h-14 shrink-0 items-center gap-3 border-b px-4">
                <h1 className="text-base font-semibold">Contacts</h1>
                <span className="ml-auto" />
                {user ? (
                    <>
                        <span className="text-muted-foreground text-sm" data-testid="whoami">{user}</span>
                        <AccountMenu />
                    </>
                ) : user === "" ? (
                    <Button size="sm" variant="outline" onClick={() => signIn()} data-testid="header-sign-in">
                        Sign in
                    </Button>
                ) : null}
            </header>}
            {said && user && <p role="alert" className="px-4 py-2 text-sm" data-testid="fault">{said}</p>}
            <main className="flex min-h-0 flex-1 flex-col">{body()}</main>

            <Dialog open={open !== null} onOpenChange={(to) => { if (!to) close(); }}>
                <DialogContent aria-describedby={undefined} data-testid="dialog">
                    {open?.kind === "add" && (
                        <AddContact
                            onAdd={(account, nickname, note) => command(plugin.call("add", { account, nickname, note }))}
                            onCancel={close}
                        />
                    )}
                    {open?.kind === "change" && (
                        <ChangeContact
                            contact={open.contact}
                            onSave={(account, nickname, note) => command(plugin.call("edit", { account, nickname, note }))}
                            onRemove={(account) => command(plugin.call("remove", { account }))}
                            onCancel={close}
                        />
                    )}
                    {open?.kind === "save" && <SaveList onSave={save} onCancel={close} />}
                    {open?.kind === "bring-in" && <BringIn onBringIn={bringIn} onCancel={close} />}
                    {open?.kind === "brought-in" && <BroughtIn result={open.result} onDone={close} />}
                    {open?.kind === "apps" && <Apps apps={apps} onTakeBack={(app) => void takeBack(app)} />}
                </DialogContent>
            </Dialog>
        </div>
    );
};
