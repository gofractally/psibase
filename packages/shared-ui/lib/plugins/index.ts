import { usePluginFunctionMutation } from "@shared/hooks/plugin-function/use-plugin-function-mutation";
import { usePluginFunctionQuery } from "@shared/hooks/plugin-function/use-plugin-function-query";

import { AuthorizedGraphqlPlugin } from "./authorized-graphql-plugin";
import { Plugin as Config } from "./config";
import { Plugin as Homepage } from "./homepage";
import { callPluginFunction } from "./lib/call-plugin-function";
import { Plugin as NameMarket } from "./namemarket";
import { Plugin as Packages } from "./packages";
import { Plugin as Profiles } from "./profiles";
import { Plugin as Symbol } from "./symbol";
import { Plugin as TokenSwap } from "./token-swap";
import { Plugin as Tokens } from "./tokens";
import { Plugin as Tokens2 } from "./tokens2";

const config = new Config("config");
const homepage = new Homepage("homepage");
const packages = new Packages("packages");
const nameMarket = new NameMarket("namemarket");
const tokenSwap = new TokenSwap("token-swap");
const tokens = new Tokens("tokens");
const tokens2 = new Tokens2("tokens2");
const profiles = new Profiles("profiles");
const symbol = new Symbol("symbol");

const invite = new AuthorizedGraphqlPlugin("invite");
const producers = new AuthorizedGraphqlPlugin("producers");
const guilds = new AuthorizedGraphqlPlugin("guilds");
const fractals = new AuthorizedGraphqlPlugin("fractals");
const evaluation = new AuthorizedGraphqlPlugin("evaluation");
const stagedTx = new AuthorizedGraphqlPlugin("staged-tx");
const sites = new AuthorizedGraphqlPlugin("sites");
const registry = new AuthorizedGraphqlPlugin("registry");
const setcode = new AuthorizedGraphqlPlugin("setcode");
const transact = new AuthorizedGraphqlPlugin("transact");
const vserver = new AuthorizedGraphqlPlugin("vserver");

export {
    config,
    homepage,
    packages,
    nameMarket,
    tokenSwap,
    tokens,
    tokens2,
    profiles,
    symbol,
    vserver,
    invite,
    producers,
    guilds,
    fractals,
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
