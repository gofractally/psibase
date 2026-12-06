import { usePluginFunctionMutation } from "@shared/hooks/plugin-function/use-plugin-function-mutation";
import { usePluginFunctionQuery } from "@shared/hooks/plugin-function/use-plugin-function-query";

import { AuthorizedGraphqlPlugin } from "./authorized-graphql-plugin";
import { Plugin as Config } from "./config";
import { callPluginFunction } from "./lib/call-plugin-function";
import { Plugin as Packages } from "./packages";
import { Plugin as Profiles } from "./profiles";
import { Plugin as Symbol } from "./symbol";
import { Plugin as Tokens2 } from "./tokens2";

const config = new Config("config");
const packages = new Packages("packages");
const tokens2 = new Tokens2("tokens2");
const profiles = new Profiles("profiles");
const symbol = new Symbol("symbol");

const invite = new AuthorizedGraphqlPlugin("invite");
const producers = new AuthorizedGraphqlPlugin("producers");
const evaluation = new AuthorizedGraphqlPlugin("evaluation");
const stagedTx = new AuthorizedGraphqlPlugin("staged-tx");
const sites = new AuthorizedGraphqlPlugin("sites");
const registry = new AuthorizedGraphqlPlugin("registry");
const setcode = new AuthorizedGraphqlPlugin("setcode");
const transact = new AuthorizedGraphqlPlugin("transact");
const vserver = new AuthorizedGraphqlPlugin("vserver");

export {
    config,
    packages,
    tokens2,
    profiles,
    symbol,
    vserver,
    invite,
    producers,
    evaluation,
    stagedTx,
    sites,
    registry,
    setcode,
    transact,
    callPluginFunction,
    usePluginFunctionMutation,
    usePluginFunctionQuery,
};
