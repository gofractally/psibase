//! The plugin's read of one invite (src/read.rs), as a plain function: what
//! each thing the host can hand back for the query comes to.

#[path = "../src/read.rs"]
mod read;

use read::{invite_of, NotRead};
use serde::Deserialize;

/// What the plugin asks of an invite before an account is made with it.
#[allow(non_snake_case)]
#[derive(Debug, PartialEq, Deserialize)]
struct Current {
    numAccounts: u16,
}

fn read_of(answer: Result<&str, &str>) -> Result<Option<Current>, NotRead> {
    invite_of(answer.map(str::to_string).map_err(str::to_string))
}

fn not_read(why: &str) -> Result<Option<Current>, NotRead> {
    Err(NotRead(why.to_string()))
}

/// THE FAULT: a read of an invite that FAILED taken for "there is no such
/// invite", or stopping the plugin. The host's http plugin says an answer
/// that is not 2xx as a failure, in words; the plugin unwrapped that (it
/// stopped), and before the host looked at the status it parsed the node's
/// refusal, found no invite in it and went on as if the invite did not
/// exist: "no longer valid or expired", for an invite nobody had read. A
/// failed read is a failure in the words it failed with; "no such invite"
/// is only the service's own answer.
#[test]
fn a_read_of_an_invite_that_failed_is_a_failure_in_its_words_and_never_no_invite() {
    // AN ANSWER THAT IS NOT 2xx, as the host's http plugin says it: the
    // words come back as they are.
    for said in [
        r#"the node answered 404: {"error":"no such endpoint"}"#,
        "the node answered 503: the node is starting",
        "the node answered 401",
        // (A query the service refused, and a request that did not go out.)
        r#"Graphql query error: [{"message":"not authorized"}]"#,
        "Http request error: the node did not answer",
    ] {
        assert_eq!(read_of(Err(said)), not_read(said), "{said}");
    }

    // WHAT IS NOT AN ANSWER TO THE QUERY is not "no invite" either: the
    // node's refusal, which is JSON and was handed on under any status
    // before; an answer with no `inviteById`; text that is no JSON.
    let cannot = |why: &str| {
        not_read(&format!(
            "the answer to the invite's query cannot be read: {why}"
        ))
    };
    assert_eq!(
        read_of(Ok(r#"{"error":"no such endpoint"}"#)),
        cannot("it has no `data`")
    );
    assert_eq!(
        read_of(Ok(r#"{"data":{}}"#)),
        cannot("its `data` has no `inviteById`")
    );
    assert_eq!(
        read_of(Ok(r#"{"data":null}"#)),
        cannot("its `data` has no `inviteById`")
    );
    assert!(matches!(
        read_of(Ok("<html>not found</html>")),
        Err(NotRead(why)) if why.starts_with("the answer to the invite's query cannot be read: ")
    ));
    // An invite that is not the shape asked for.
    assert!(matches!(
        read_of(Ok(r#"{"data":{"inviteById":{"numAccounts":"many"}}}"#)),
        Err(NotRead(why)) if why.starts_with("the answer to the invite's query cannot be read: ")
    ));

    // THE SERVICE'S OWN ANSWER: there is no such invite; and the invite.
    assert_eq!(read_of(Ok(r#"{"data":{"inviteById":null}}"#)), Ok(None));
    assert_eq!(
        read_of(Ok(r#"{"data":{"inviteById":{"numAccounts":3}}}"#)),
        Ok(Some(Current { numAccounts: 3 }))
    );
}
