// WHETHER THE NODE STILL HONOURS A SESSION, ASKED BY THE SIGN-IN PAGE (main.ts) BEFORE IT SENDS A VISITOR ON WITH ONE.
//
// ONE request under the session's token, and ITS STATUS IS ALL THAT IS READ. The node's gate answers 401 to a
// request whose session it does not take, before any service is asked; every other end says nothing against the
// session. So a 401 is "not honoured", and everything else is "honoured": a good answer, any other status (a network
// without the service has nobody to answer, which is no 401), and a request that did not reach the node at all.
//
// THE REQUEST is the prepared query for the network's name, POSTed to the branding service's `/pql`
// (../branding-name.ts: the request the legacy frame asks with, and one a signed-in browser may make). Its answer is
// not read here.
//
// (A module of its own so that a test can load it: main.ts is the page's entry and runs the page as it is loaded.)
import { NAME_PATH, NAME_TYPE, networkNameRequest } from "../branding-name";
import type { GuestSession } from "../guest-session";
import { siblingOrigin } from "./destination";

/** Whether the node still honours this session. */
export const sessionAccepted = async (session: Pick<GuestSession, "token">): Promise<boolean> => {
    try {
        const res = await fetch(`${siblingOrigin("branding")}${NAME_PATH}`, {
            method: "POST",
            headers: {
                "Content-Type": NAME_TYPE,
                Authorization: `Bearer ${session.token}`,
            },
            body: networkNameRequest() as BodyInit,
        });
        return res.status !== 401;
    } catch {
        return true;
    }
};
