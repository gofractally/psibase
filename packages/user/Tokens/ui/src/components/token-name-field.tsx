import { Info } from "@/components/info";
import { MAX_TOKEN_NAME_LENGTH } from "@/lib/wallet";

import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** The most characters a token's name has: nothing longer can be typed. */
export const NAME_LENGTH = MAX_TOKEN_NAME_LENGTH;

/**
 * THE NAME OF A NEW TOKEN, as its issuer types it: small letters, digits
 * and hyphens, shown as they will be stored (what is typed in capitals is
 * put in small letters as it is typed; nothing is ever put in capitals).
 *
 * THE PAGE HAS NO RULE OF ITS OWN FOR A NAME. Whether a text is a name
 * is the plugin's to say (`create_named`): the form shows the sentence it
 * refuses one with, exactly as it gives it.
 */
export const TokenNameField = ({
    user,
    value,
    onChange,
}: {
    /** The issuer: the account the page is drawn for. */
    user: string;
    value: string;
    onChange: (typed: string) => void;
}) => (
    <div className="space-y-1.5">
        <Label htmlFor="create-name" className="flex items-center gap-1">
            Name
            <Info about="About a token's name">
                A name of your choosing: up to {NAME_LENGTH} small letters,
                digits and hyphens, starting with a letter. Your token is
                shown as your account and this name, like <b>{user}.gold</b>
                , so two issuers can use the same name without being
                mistaken for each other. A hyphen groups your tokens:{" "}
                <b>{user}.usd-savings</b>, <b>{user}.usd-checking</b>.
            </Info>
        </Label>
        <Input
            id="create-name"
            data-testid="create-name"
            value={value}
            onChange={(e) => onChange(e.target.value.toLowerCase())}
            placeholder="gold"
            maxLength={NAME_LENGTH}
            autoCapitalize="none"
            autoCorrect="off"
            autoComplete="off"
            spellCheck={false}
            className="w-56"
        />
        <p data-testid="create-name-hint" className="text-muted-foreground text-xs">
            This cannot be changed later.
        </p>
    </div>
);
