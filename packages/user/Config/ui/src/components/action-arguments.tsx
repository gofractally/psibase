import { useMemo, useState } from "react";

import {
    type PublishedSchema,
    cut,
    readArguments,
} from "@shared/lib/action-arguments";
import { argumentsWords } from "@/lib/staged-arguments";

const Value = ({ value }: { value: string }) => {
    const [all, setAll] = useState(false);
    const short = cut(value);
    return (
        <>
            <span className="break-all">{all ? value : short.text}</span>
            {short.cut && (
                <>
                    {" "}
                    <button
                        type="button"
                        className="text-primary underline"
                        onClick={() => setAll(!all)}
                    >
                        {all ? "Show less" : "Show all"}
                    </button>
                </>
            )}
        </>
    );
};

/**
 * An action's arguments: by name and value where its service's published
 * schema reads them; otherwise how many packed bytes there are, with the
 * reason they are not shown as the title.
 */
export const ActionArguments = ({
    schema,
    method,
    rawData,
}: {
    schema: PublishedSchema;
    method: string;
    rawData: string;
}) => {
    const read = useMemo(
        () => readArguments(schema, method, rawData),
        [schema, method, rawData],
    );
    if (rawData === "") return <>{argumentsWords(rawData)}</>;
    if (schema.state === "loading") return <>Reading the arguments…</>;
    if (!read.shown) return <span title={read.why}>{argumentsWords(rawData)}</span>;
    if (read.arguments.length === 0) return <>None</>;
    return (
        <dl className="space-y-1">
            {read.arguments.map((argument) => (
                <div key={argument.name} data-testid="argument">
                    <dt className="inline font-medium">{argument.name}</dt>{" "}
                    <dd className="inline">
                        <Value value={argument.value} />
                    </dd>
                </div>
            ))}
        </dl>
    );
};
