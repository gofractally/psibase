import { Navigate, useParams } from "react-router-dom";

/**
 * /token/<number>/addresses was a page of its own: every address of a
 * token the account is a party of. That is the token's own screen now
 * (its three groups: yours, held for you, held by you for others;
 * gofractally/psibase#2404), so an address somebody kept leads there.
 * Anything that is not a token's number goes to the wallet's first screen,
 * which says what there is.
 */
export const AddressesPage = () => {
    const { id = "" } = useParams();
    return (
        <Navigate
            to={/^[1-9]\d{0,9}$/.test(id) ? `/token/${id}` : "/"}
            replace
        />
    );
};
