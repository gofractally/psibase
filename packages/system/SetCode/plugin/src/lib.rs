#[allow(warnings)]
mod bindings;

use bindings::*;
use exports::setcode::plugin::api::Guest as Api;
use exports::setcode::plugin::authorized::Guest as Authorized;
use host::client::api as Client;
use host::http::api as Server;
use host::types::types::Error;
use psibase::services::setcode::action_structs::{setCode, stageCode};
use transact::plugin::api::add_action_to_transaction;

use crate::trust::*;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "",
        High => "
            - Set service code for accounts
            - Stage service code for accounts
        
        Warning: This grants the caller the ability to publish/update services to your account, which could be used to take control of your account! Make sure you completely trust the caller's legitimacy.
        ",
    }
    functions {
        None => [],
        Low => [],
        High => [set_service_code, stage_service_code],
    }
}

struct SetcodePlugin;

impl Api for SetcodePlugin {
    fn set_service_code(account: String, inflated_size: u32, code: Vec<u8>) {
        assert_authorized(FunctionName::set_service_code).unwrap();

        add_action_to_transaction(
            <setCode as psio::interface::Method>::NAME,
            &psio::to_pssz(&setCode {
                service: account.parse().unwrap(),
                vmType: 0,
                vmVersion: 0,
                inflatedSize: inflated_size,
                code: code.into(),
            }),
        )
        .unwrap();
    }
    fn stage_service_code(account: String, id: u64, inflated_size: u32, code: Vec<u8>) {
        assert_authorized_with_whitelist(FunctionName::stage_service_code, vec!["packages".into()])
            .unwrap();

        add_action_to_transaction(
            <stageCode as psio::interface::Method>::NAME,
            &psio::to_pssz(&stageCode {
                service: account.parse().unwrap(),
                id,
                vmType: 0,
                vmVersion: 0,
                inflatedSize: inflated_size,
                code: code.into(),
            }),
        )
        .unwrap();
    }
}

psibase::plugin_error! {
    pub ErrorType

    // `authorized.graphql` was asked by an app that is not one of its
    // callers (gofractally/psibase#3385). The words are for whoever builds
    // that app; nothing was posted to the service for it.
    NotAQueryCaller => "authorized.graphql is for the Explorer app (the code an account \
                        holds): no other app is answered",
}

/// THE APP `authorized.graphql` ANSWERS, as the host names the app that
/// calls (`host:client/api`, `get-sender`: "the account name of the caller
/// app"), and nothing else in the tree calls it:
///
/// - `explorer`: Explorer's plugin asks for Explorer's own page, for an
///   account's code record.
///
/// A name here must be an account that a package of the chain makes: a
/// name nothing makes is anybody's to register, and the answer would go
/// with the name (tools/basesdk/check-tree.py, caller-unmade).
const QUERY_CALLERS: [&str; 1] = ["explorer"];

/// `authorized.graphql` for the app `sender`, the query posted through
/// `post`: the host's call, or a played host in the tests below.
///
/// THE CALL PASSES ITS CALLER'S OWN TEXT ON, as the signed-in person, and
/// hands back what the service answered. So WHO ASKS is looked at first:
/// an app that is not one of `QUERY_CALLERS` is refused in words
/// (`NotAQueryCaller`) before anything is posted, and with no question put
/// to the person. No trust level opens it: an app that was given trust to
/// set code is not thereby one that reads as the person
/// (gofractally/psibase#3385).
///
/// The text itself is not read here, for a caller or for anyone: what a
/// query may ask is the service's to say.
fn graphql_through(
    sender: &str,
    query: &str,
    post: impl FnOnce(&str) -> Result<String, Error>,
) -> Result<String, Error> {
    if !QUERY_CALLERS.contains(&sender) {
        return Err(ErrorType::NotAQueryCaller.into());
    }
    post(query)
}

impl Authorized for SetcodePlugin {
    fn graphql(query: String) -> Result<String, Error> {
        graphql_through(&Client::get_sender(), &query, |text| {
            Server::post_graphql_get_json(text)
        })
    }
}

bindings::export!(SetcodePlugin with_types_in bindings);

#[cfg(test)]
mod tests {
    use super::*;
    use bindings::host::types::types::PluginId;
    use std::cell::RefCell;

    /// WHAT AN APP THAT IS NOT A CALLER IS ANSWERED: these words and no
    /// others. They are written out here, not taken from what is tested.
    const NOT_A_CALLER: &str =
        "authorized.graphql is for the Explorer app (the code an account holds): no other app \
         is answered";

    /// The kind of that refusal: its number among this plugin's errors.
    fn not_a_caller() -> u32 {
        Error::from(ErrorType::NotAQueryCaller).code
    }

    /// The app the query is for, as the host names the app that calls:
    /// Explorer's plugin asks for Explorer's own page.
    const CALLERS: [&str; 1] = ["explorer"];

    /// Callers the query is not for, as the host names the app that calls:
    /// another app, a name that no package of the chain makes an account of
    /// (`workshop`), the app this plugin lets in elsewhere (`packages`, for
    /// staging code), this plugin's own app (it has no page), the account
    /// page and the dock's, the sign-in page, the host's own plugins,
    /// transact, nobody, and names that only look like a caller's.
    const OTHER_APPS: [&str; 14] = [
        "shop",
        "workshop",
        "packages",
        "setcode",
        "accounts",
        "home",
        "supervisor",
        "host",
        "transact",
        "",
        "workshop2",
        "Workshop",
        "explorer/view",
        " explorer",
    ];

    /// What is asked: a query for the hash of the code an account holds, no
    /// text at all, and text that is no query. None of it is this plugin's
    /// to read.
    const QUERIES: [&str; 3] = [
        r#"{ code(account: "alice") { codeHash } }"#,
        "",
        "{ not a query",
    ];

    /// What the played service answers.
    const ANSWER: &str = r#"{"data":{"code":{"codeHash":"c0de"}}}"#;

    /// The query `query` asked by the app `sender`, the host answering the
    /// service's part as `service` says. With it, every text the host was
    /// given to post.
    fn asked(
        sender: &str,
        query: &str,
        service: Result<&str, &str>,
    ) -> (Result<String, Error>, Vec<String>) {
        let posted = RefCell::new(Vec::new());
        let answer = graphql_through(sender, query, |text| {
            posted.borrow_mut().push(text.to_string());
            match service {
                Ok(answer) => Ok(answer.to_string()),
                Err(message) => Err(Error {
                    code: 7,
                    producer: PluginId {
                        service: "host".to_string(),
                        plugin: "http".to_string(),
                    },
                    message: message.to_string(),
                }),
            }
        });
        (answer, posted.into_inner())
    }

    /// THE FAULT THIS CATCHES: the query answered to any app (it was: the
    /// call had no check of who asks), so that an app the person only has
    /// open has its own text posted to this service as that person and is
    /// handed the answer. Or answered to an app by a NAME that no package of
    /// the chain makes an account of: `workshop` was one, its package is
    /// not in the tree, and anybody may register a name of 8 characters, so
    /// the answer went with the name (gofractally/psibase#3442). And the
    /// other way: a rule that refuses the app the call is for, or that
    /// changes what it asks.
    #[test]
    fn the_query_is_answered_to_explorer_and_to_no_other_app() {
        // All that was wrong, and not the first: an app that was answered,
        // one refused under another kind, by another plugin's name or in
        // other words, one for whom the service was asked anything.
        let mut wrong = Vec::new();
        for app in OTHER_APPS {
            for query in QUERIES {
                let (answer, posted) = asked(app, query, Ok(ANSWER));
                match answer {
                    Ok(_) => wrong.push(format!("{query:?} was ANSWERED to {app:?}")),
                    Err(why) => {
                        let said = (
                            why.code,
                            why.producer.service.as_str(),
                            why.producer.plugin.as_str(),
                            why.message.as_str(),
                        );
                        if said != (not_a_caller(), "setcode", "plugin", NOT_A_CALLER) {
                            wrong.push(format!("{query:?}, to {app:?}, was refused as {said:?}"));
                        }
                    }
                }
                if !posted.is_empty() {
                    wrong.push(format!(
                        "{query:?}, for {app:?}, was posted to the service {} time(s)",
                        posted.len()
                    ));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");

        for app in CALLERS {
            for query in QUERIES {
                let (answer, posted) = asked(app, query, Ok(ANSWER));
                assert_eq!(
                    answer.map_err(|why| why.message),
                    Ok(ANSWER.to_string()),
                    "{query:?}, to {app:?}"
                );
                // Once, and as it was given: the text is the service's to
                // read, whatever it is.
                assert_eq!(posted, [query], "{query:?}, for {app:?}");
            }
        }
    }

    /// THE FAULT THIS CATCHES: a failure of the service, or of the host on
    /// the way to it, said to a caller as anything but itself (as the
    /// refusal of a caller, or as an answer).
    #[test]
    fn what_the_service_refuses_a_caller_is_handed_on_as_it_was_said() {
        for app in CALLERS {
            let (answer, posted) = asked(app, QUERIES[0], Err("the node did not answer"));
            let why = answer.expect_err("the service failed");
            assert_eq!(
                (
                    why.code,
                    why.producer.service.as_str(),
                    why.producer.plugin.as_str(),
                    why.message.as_str()
                ),
                (7, "host", "http", "the node did not answer"),
                "{app:?}"
            );
            assert_eq!(posted, [QUERIES[0]], "{app:?}");
        }
    }
}
