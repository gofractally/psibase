// The Contacts page (../MOCK.md, sections 1 to 4): the list, the empty
// list, adding, changing and removing, saving the list and bringing it in.
// Every action is a method of the client plugin; what is shown is read
// again when the plugin says it changed, never from a command's own return.
import { MoreHorizontal } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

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
    pageOf,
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

/** The one dialog that is open. */
type Open =
    | { kind: "add" }
    | { kind: "change"; contact: Contact }
    | { kind: "save" }
    | { kind: "bring-in" }
    | { kind: "brought-in"; result: Imported }
    | { kind: "apps" };

export const App = ({ plugin }: { plugin: ContactsPlugin }) => {
    const { user, status, rows, prefix, find, more, failure, changes } = useContacts(plugin);
    const { mutate: signIn } = useConnectAccount();
    const [open, setOpen] = useState<Open | null>(null);
    const [apps, setApps] = useState<Granted[]>([]);
    const [fault, setFault] = useState<string | null>(null);
    const close = useCallback(() => setOpen(null), []);

    /** A command of a form: closes it when done, else gives the plugin's sentence. */
    const command = useCallback(
        async (answer: Promise<Outcome>): Promise<string | null> => {
            try {
                const outcome = await answer;
                if (outcome.problem) return outcome.text;
                close();
                return null;
            } catch (error) {
                return why(error);
            }
        },
        [close],
    );

    /** A row was pressed: the form is filled from `contact(account)`. */
    const change = async (account: string) => {
        try {
            const contact = await plugin.call("contact", { account });
            if (contact) setOpen({ kind: "change", contact });
            setFault(null);
        } catch (error) {
            setFault(why(error));
        }
    };

    const showProfiles = async (on: boolean) => {
        try {
            await plugin.call("show_profiles", { on });
        } catch {
            // Profiles has not let Contacts read: `status()` says so, and
            // the plugin's event has the line below the list drawn again.
        }
    };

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

    // The apps that may look up names: read when asked for, and again at
    // each of the plugin's events.
    const showsApps = open?.kind === "apps";
    useEffect(() => {
        if (!showsApps) return;
        let stale = false;
        void plugin
            .call("permissions", { page: pageOf(100) })
            .then((got) => {
                if (!stale) setApps(got.edges.map((edge) => edge.node));
            })
            .catch((error) => {
                if (!stale) setFault(why(error));
            });
        return () => {
            stale = true;
        };
    }, [plugin, showsApps, changes]);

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
                <p className="text-muted-foreground text-sm" data-testid="count">{countLine(status.contacts)}</p>
                <div className="flex items-center gap-2">
                    <Input
                        value={prefix}
                        onChange={(event) => find(event.target.value)}
                        placeholder="Find by nickname…"
                        aria-label="Find by nickname"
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
                <ContactList contacts={rows.contacts} location={window.location} onOpen={(account) => void change(account)} />
                {rows.more && (
                    <p className="text-center">
                        <Button variant="outline" onClick={() => void more()} data-testid="show-more">Show more</Button>
                    </p>
                )}
                <p className="flex flex-wrap items-center justify-between gap-3 text-sm" data-testid="profiles-line">
                    {!status.profiles_on ? (
                        <>
                            Show the name and picture each account gave itself?
                            <Button variant="outline" size="sm" onClick={() => void showProfiles(true)}>Show them</Button>
                        </>
                    ) : !status.profiles_refused ? (
                        <>
                            Names and pictures come from Profiles.
                            <Button variant="outline" size="sm" onClick={() => void showProfiles(false)}>Stop showing them</Button>
                        </>
                    ) : (
                        <>
                            Profiles has not let Contacts read names and pictures yet.
                            <Button variant="outline" size="sm" asChild>
                                <a href={profilesUrl(window.location)}>Go to Profiles</a>
                            </Button>
                        </>
                    )}
                </p>
            </div>
        );
    };

    const said = fault ?? failure;
    return (
        <div className="bg-background text-foreground flex min-h-svh flex-col">
            <header className="flex h-14 shrink-0 items-center gap-3 border-b px-4">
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
            </header>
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
