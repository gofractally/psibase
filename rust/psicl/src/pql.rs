//! GraphQL text to pql, in the host: the one place of this client where a
//! query's text is compiled.
//!
//! A plugin asks its own service in GraphQL text and reads a GraphQL
//! answer (JSON); neither it nor the plugin library knows of pql. A
//! service that publishes a pql schema (`GET /pql-schema`) parses no text:
//! this host compiles the text against that schema, posts the compiled
//! query to the service's `/pql`, and writes the pssz answer as the JSON a
//! GraphQL answer is. A service that publishes none is sent the text at
//! `/graphql`, as it always was.
//!
//! Which of the two a service is, is asked ONCE per service and session
//! ([`Doors`]): a service with a schema costs no failed request, one
//! without costs one `GET` that is answered "not found". The schema is
//! kept, and fetched again only when the service says a query was
//! compiled for other field definitions than it has, or a text does not
//! compile against a schema held from before; then the query is compiled
//! and sent again, once.
//!
//! The compiler, the request's bytes and the reading of the answer are
//! psio's (`psio::graphql`); nothing of pql is written here.

use psio::graphql::service::{self, Published, OTHER_SCHEMA};
use psio::graphql::{Query, Variables};
use psio::pssz::dynamic::json::CustomHandlers;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// How a service takes a query.
#[derive(Clone)]
pub enum Door {
    /// It publishes no pql schema: GraphQL text to its `/graphql`.
    Text,
    /// It publishes this schema: compiled queries to its `/pql`.
    Pql(Arc<Published>),
}

/// What is known of each service's door: shared by every app of a session
/// (the clones of a [`crate::node::Node`] hold one).
#[derive(Clone, Default)]
pub struct Doors(
    Arc<Mutex<HashMap<String, Door>>>,
    Arc<Mutex<HashMap<String, u32>>>,
);

impl Doors {
    pub fn known(&self, service: &str) -> Option<Door> {
        self.0.lock().unwrap().get(service).cloned()
    }
    pub fn set(&self, service: &str, door: Door) {
        self.0.lock().unwrap().insert(service.to_string(), door);
    }
    /// Whether the schema of this hash was seen, fresh from `service`,
    /// not to have some text: a service with a text door beside its pql
    /// one, whose schema lacks fields its own `/graphql` has. While that
    /// schema is the one held, a text it does not have goes to the text
    /// door without the schema being asked for again each time.
    pub fn lacks(&self, service: &str, hash: u32) -> bool {
        self.1.lock().unwrap().get(service) == Some(&hash)
    }
    pub fn set_lacking(&self, service: &str, hash: u32) {
        self.1.lock().unwrap().insert(service.to_string(), hash);
    }
    /// The next query of `service` asks which door it has.
    pub fn forget(&self, service: &str) {
        self.0.lock().unwrap().remove(service);
    }
}

/// What a request posted to a door the plugin library names
/// (`psibase_client_plugin::host::door`) says its body is (its
/// `Content-Type`), wherever it leaves this client: over http to the
/// service's host ([`crate::node::Node`]) and in the query the event
/// socket is asked to make (driver.rs, `subscription`).
///
/// A REQUEST TO `/pql` SAYS `application/x-pql` (`host::PQL`): the one
/// type a pql request has on the wire, and a door that takes pql requests
/// may refuse any other. THIS CLIENT SAYS SO ITSELF, whatever the
/// library's door names for `/pql`; for every other door it says what the
/// library's door names (`None`: it names none).
pub fn posted_as(door: &psibase_client_plugin::host::Door) -> Option<&'static str> {
    match door.path {
        "/pql" => Some(psibase_client_plugin::host::PQL),
        _ => door.content_type,
    }
}

/// The schema a service publishes, from the bytes of its `/pql-schema`;
/// `None`: they are no schema (another file of the service's site, say).
pub fn published(bytes: &[u8]) -> Option<Arc<Published>> {
    Published::from_bytes(bytes).ok().map(Arc::new)
}

/// The text forms of the chain's own leaf types: without them an
/// account's name cannot be written as an argument.
fn handlers() -> &'static CustomHandlers {
    static HANDLERS: OnceLock<CustomHandlers> = OnceLock::new();
    HANDLERS.get_or_init(psibase::schema_handlers)
}

/// A text compiled against a schema: what to post, and how its answer is read.
#[derive(Clone)]
pub struct Compiled {
    pub body: Vec<u8>,
    query: Query,
    published: Arc<Published>,
}

/// What became of a text against a schema.
pub enum Text {
    Compiled(Compiled),
    /// A question about the schema (`__schema`, `__type`): its answer,
    /// from the schema. Nothing is sent.
    Answered(Vec<u8>),
}

/// `text` against `published`; the error is why it does not compile.
pub fn compile(published: &Arc<Published>, text: &str) -> Result<Text, String> {
    if psio::graphql::is_introspection(text) {
        return Ok(Text::Answered(
            psio::graphql::introspect(&published.schema, text, &Variables::new()).into_bytes(),
        ));
    }
    let query = Query::new(
        &published.schema,
        text,
        None,
        &Variables::new(),
        Some(handlers()),
    )
    .map_err(|e| e.to_string())?;
    let body = service::request(&query)?;
    Ok(Text::Compiled(Compiled {
        body,
        query,
        published: published.clone(),
    }))
}

/// What a service answered to a compiled query.
pub enum Answer {
    /// The GraphQL answer: `{"data":…}`, with `"errors"` for the fields
    /// that failed, or `{"errors":[…]}` for a query the service refused.
    /// 64-bit integers are JSON numbers, as a text door writes them.
    Json(Vec<u8>),
    /// The service has other definitions of the fields the query uses.
    OtherSchema,
}

impl Compiled {
    /// Reads the reply to this query's request.
    pub fn answer(&self, reply: &[u8]) -> Result<Answer, String> {
        if reply == [OTHER_SCHEMA] {
            return Ok(Answer::OtherSchema);
        }
        self.query
            .response_json_as(&self.published.schema, Some(handlers()), reply, true)
            .map(|json| Answer::Json(json.into_bytes()))
            .map_err(|e| format!("the service's answer cannot be read: {e}"))
    }

    #[cfg(test)]
    pub fn schema_hash(&self) -> u32 {
        self.published.hash
    }
}

/// `{"errors":[{"message":…}]}`: what a text door answers a query it does
/// not run.
pub fn refused(why: &str) -> Vec<u8> {
    psio::graphql::request_error(why).into_bytes()
}

/// A text that does not compile, as the answer says it.
pub fn not_compiled(why: &str) -> Vec<u8> {
    refused(&format!(
        "the query does not meet the service's schema: {why}"
    ))
}

pub const OTHER_DEFINITIONS: &str = "the service refused the query as compiled for other field definitions than the ones it publishes";

#[cfg(test)]
pub mod tests {
    use super::*;
    use psibase::services::token_types::{Decimal, Precision, Quantity};
    use psio::graphql::Limits;

    /// A small service, to compile against and to answer with.
    #[derive(psio::GraphqlObject)]
    pub struct Thing {
        pub id: u32,
        pub big: u64,
    }
    pub struct Root {
        pub user: Option<String>,
    }
    #[psio::graphql_object]
    impl Root {
        async fn thing(&self, id: u32) -> Thing {
            Thing { id, big: u64::MAX }
        }
        /// Who asks; a refusal for nobody.
        async fn mine(&self) -> Result<String, String> {
            self.user
                .clone()
                .ok_or_else(|| "sign in to read this".to_string())
        }
        /// One of the chain's own leaf types, in and out.
        async fn owner(&self, account: psibase::AccountNumber) -> psibase::AccountNumber {
            account
        }
        /// An amount with its decimal places, out: `quantity` of the
        /// smallest unit at `places` decimal places.
        async fn price(&self, quantity: u64, places: u8) -> Decimal {
            Decimal::new(Quantity::new(quantity), Precision::new(places).unwrap())
        }
        /// And in: the decimal that was given.
        async fn worth(&self, of: Decimal) -> Decimal {
            of
        }
    }
    /// The same service after an upgrade: `thing` takes another argument.
    pub struct Upgraded;
    #[psio::graphql_object]
    impl Upgraded {
        async fn thing(&self, id: u32, more: Option<u32>) -> Thing {
            Thing {
                id: id + more.unwrap_or(0),
                big: 1,
            }
        }
    }

    pub fn schema_of_root() -> Vec<u8> {
        service::published_schema::<Root>().unwrap().0
    }
    pub fn schema_of_upgraded() -> Vec<u8> {
        service::published_schema::<Upgraded>().unwrap().0
    }
    pub fn answer_of_root(user: Option<&str>, body: &[u8]) -> Vec<u8> {
        service::answer(
            &Root {
                user: user.map(str::to_string),
            },
            body,
            &Limits::default(),
        )
    }
    pub fn answer_of_upgraded(body: &[u8]) -> Vec<u8> {
        service::answer(&Upgraded, body, &Limits::default())
    }

    /// TRANSACT'S QUERY SIDE AS FAR AS THIS CLIENT ASKS IT: who bills on
    /// the network (packages/system/Transact, `billingService`: the account
    /// of the service's own row, and none where no row stands). The root is
    /// named as that service names its own, and the field stands where
    /// that service has it: second, after one this client does not ask.
    pub mod transact {
        pub struct Query(pub Option<psibase::AccountNumber>);
        #[psio::graphql_object]
        impl Query {
            async fn snapshot_info(&self) -> u32 {
                0
            }
            async fn billing_service(&self) -> Option<psibase::AccountNumber> {
                self.0
            }
        }
    }
    pub fn schema_of_transact() -> Vec<u8> {
        service::published_schema::<transact::Query>().unwrap().0
    }
    /// What that service answers a request where its row names `bills`.
    pub fn answer_of_transact(bills: Option<&str>, body: &[u8]) -> Vec<u8> {
        let bills = bills.map(|app| psibase::AccountNumber::from_exact(app).unwrap());
        service::answer(&transact::Query(bills), body, &Limits::default())
    }

    fn compiled(schema: &[u8], text: &str) -> Compiled {
        match compile(&published(schema).unwrap(), text).unwrap() {
            Text::Compiled(compiled) => compiled,
            Text::Answered(_) => panic!("a query of the service"),
        }
    }
    fn json(answer: Answer) -> String {
        match answer {
            Answer::Json(json) => String::from_utf8(json).unwrap(),
            Answer::OtherSchema => panic!("an answer"),
        }
    }

    #[test]
    fn text_is_compiled_and_the_answer_is_a_graphql_answer() {
        let schema = schema_of_root();
        let query = compiled(&schema, "{ thing(id: 7) { id big } }");
        // 64-bit integers as numbers, as a text door writes them.
        assert_eq!(
            json(query.answer(&answer_of_root(None, &query.body)).unwrap()),
            r#"{"data":{"thing":{"id":7,"big":18446744073709551615}}}"#
        );
        // Who asks is the service's to know; a refusal is a field error beside the data.
        let mine = compiled(&schema, "{ mine thing(id: 1) { id } }");
        let signed_in = json(
            mine.answer(&answer_of_root(Some("alice"), &mine.body))
                .unwrap(),
        );
        assert_eq!(signed_in, r#"{"data":{"mine":"alice","thing":{"id":1}}}"#);
        let nobody: serde_json::Value = serde_json::from_str(&json(
            mine.answer(&answer_of_root(None, &mine.body)).unwrap(),
        ))
        .unwrap();
        assert_eq!(nobody["errors"][0]["message"], "sign in to read this");
        assert_eq!(nobody["errors"][0]["path"][0], "mine");
    }

    #[test]
    fn what_is_no_schema_and_what_does_not_compile() {
        assert!(published(b"<!doctype html>").is_none());
        assert!(published(b"").is_none());
        let schema = published(&schema_of_root()).unwrap();
        let why = compile(&schema, "{ nothing }").err().unwrap();
        let said: serde_json::Value = serde_json::from_slice(&not_compiled(&why)).unwrap();
        assert!(
            said["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains("nothing"),
            "{said}"
        );
        assert!(said.get("data").is_none());
    }

    #[test]
    fn a_question_about_the_schema_is_answered_from_it() {
        let schema = published(&schema_of_root()).unwrap();
        let Ok(Text::Answered(answer)) = compile(&schema, "{ __schema { queryType { name } } }")
        else {
            panic!("answered here")
        };
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        assert!(answer["data"]["__schema"]["queryType"]["name"].is_string());
    }

    #[test]
    fn an_upgraded_service_says_so() {
        let old = compiled(&schema_of_root(), "{ thing(id: 7) { id } }");
        assert!(matches!(
            old.answer(&answer_of_upgraded(&old.body)).unwrap(),
            Answer::OtherSchema
        ));
        let new = compiled(&schema_of_upgraded(), "{ thing(id: 7) { id } }");
        assert_ne!(old.schema_hash(), new.schema_hash());
        assert_eq!(
            json(new.answer(&answer_of_upgraded(&new.body)).unwrap()),
            r#"{"data":{"thing":{"id":7}}}"#
        );
    }

    #[test]
    fn an_account_is_written_and_read_as_its_name() {
        let query = compiled(&schema_of_root(), r#"{ owner(account: "alice") }"#);
        assert_eq!(
            json(query.answer(&answer_of_root(None, &query.body)).unwrap()),
            r#"{"data":{"owner":"alice"}}"#
        );
    }

    /// WHO BILLS IS ASKED AND READ AS THE CHAIN'S OWN TEST OF THE FIELD HAS
    /// IT (packages/system/Transact's test of `billingService`, which
    /// prints the request it posts to `/pql` and the two answers it gets).
    /// The text this client asks ([`crate::driver::WHO_BILLS_QUERY`]) is
    /// compiled against the schema of a service made here with the field
    /// where transact has it. THE QUERY is the one that test posted, byte
    /// for byte AFTER ITS SIGNATURE (a request's first 8 bytes: what the
    /// publishing service's own code says of the field, which a schema
    /// made here does not have); and this client reads that test's two
    /// answers as what they are: nobody, and the account `biller`. THE
    /// FAULT: another text asked than the chain answers; an answer read as
    /// another type than the chain writes.
    #[test]
    fn who_bills_is_asked_and_read_as_transacts_own_test_printed_it() {
        const REQUEST: [u8; 18] = [
            0x45, 0xb2, 0xce, 0x23, 0x21, 0xd5, 0xdd, 0xb8, 0x70, 0x01, 0x00, 0x00, 0x01, 0x00,
            0x00, 0x00, 0x01, 0x00,
        ];
        const NOBODY: [u8; 6] = [0x00, 0x01, 0x00, 0x00, 0x00, 0x00];
        const BILLER: [u8; 15] = [
            0x00, 0x0a, 0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0xa0, 0x28, 0x38,
            0x5d,
        ];
        let query = compiled(&schema_of_transact(), crate::driver::WHO_BILLS_QUERY);
        let read = |answer: &[u8]| match query.answer(answer) {
            Ok(Answer::Json(json)) => String::from_utf8(json).unwrap(),
            Ok(Answer::OtherSchema) => "other definitions".to_string(),
            Err(why) => why,
        };
        assert_eq!(
            (&query.body[8..], read(&NOBODY), read(&BILLER)),
            (
                &REQUEST[8..],
                r#"{"data":{"billingService":null}}"#.to_string(),
                r#"{"data":{"billingService":"biller"}}"#.to_string()
            )
        );
    }

    /// Amounts out: nothing; nothing at four places; fewer digits than
    /// places; a fraction that ends in zeros; the largest quantity at no
    /// places and at the most.
    const PRICES: &str = concat!(
        "{ a: price(quantity: 0, places: 0) b: price(quantity: 0, places: 4)",
        " c: price(quantity: 5, places: 4) d: price(quantity: 125000, places: 4)",
        " e: price(quantity: 18446744073709551615, places: 0)",
        " f: price(quantity: 18446744073709551615, places: 8) }"
    );
    /// Amounts in, in every spelling the type reads: the digits after the
    /// point are the places; a missing whole part, a trailing point and
    /// leading zeros are read.
    const WORTHS: &str = concat!(
        r#"{ a: worth(of: "12.5000") b: worth(of: "12.5") c: worth(of: "7")"#,
        r#" d: worth(of: ".5") e: worth(of: "5.") f: worth(of: "007") }"#
    );

    /// AN AMOUNT WITH ITS DECIMAL PLACES is its decimal number in the JSON
    /// this host writes from a compiled answer, and is read from the same
    /// text as an argument: the text `Decimal`'s `Display` writes and its
    /// `FromStr` reads. (The browser's host is held to the same requests
    /// and the same JSON by the fixture below.)
    #[test]
    fn a_decimal_is_written_and_read_as_its_decimal_number() {
        let schema = schema_of_root();
        let prices = compiled(&schema, PRICES);
        assert_eq!(
            json(prices.answer(&answer_of_root(None, &prices.body)).unwrap()),
            concat!(
                r#"{"data":{"a":"0","b":"0.0000","c":"0.0005","d":"12.5000","#,
                r#""e":"18446744073709551615","f":"184467440737.09551615"}}"#
            )
        );
        let worths = compiled(&schema, WORTHS);
        assert_eq!(
            json(worths.answer(&answer_of_root(None, &worths.body)).unwrap()),
            r#"{"data":{"a":"12.5000","b":"12.5","c":"7","d":"0.5","e":"5","f":"7"}}"#
        );
        // A ninth place, a sign and one more than a quantity holds are no
        // decimal: the text does not compile.
        let published = published(&schema).unwrap();
        for bad in ["0.123456789", "-1", "18446744073709551616", ""] {
            let text = format!(r#"{{ worth(of: "{bad}") }}"#);
            assert!(compile(&published, &text).is_err(), "{bad:?}");
        }
    }

    /// What the browser's host (packages/user/Supervisor/ui/src/host/pql.ts)
    /// is tested with: this service's schemas, and for each text the
    /// request this host sends and the answer it reads, so that the two
    /// hosts are known to put the same bytes on the wire and read the same
    /// answer. Written again with `PSICL_WRITE_PQL_FIXTURE=1`.
    #[test]
    fn the_browser_hosts_fixture_is_what_this_host_sends_and_reads() {
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let (root, upgraded) = (schema_of_root(), schema_of_upgraded());
        // (text, the user, compiled for, answered by)
        let cases = [
            ("{ thing(id: 7) { id big } mine }", None, "root", "root"),
            ("{ mine }", Some("alice"), "root", "root"),
            (r#"{ owner(account: "alice") }"#, None, "root", "root"),
            ("{ thing(id: 7) { id } }", None, "root", "upgraded"),
            ("{ thing(id: 7) { id } }", None, "upgraded", "upgraded"),
            (
                "{ thing(id: 7, more: 1) { id } }",
                None,
                "upgraded",
                "upgraded",
            ),
            (PRICES, None, "root", "root"),
            (WORTHS, None, "root", "root"),
        ];
        let cases: Vec<serde_json::Value> = cases
            .iter()
            .map(|(text, user, compiled_for, answered_by)| {
                let query = compiled(if *compiled_for == "root" { &root } else { &upgraded }, text);
                let answer = if *answered_by == "root" { answer_of_root(*user, &query.body) } else { answer_of_upgraded(&query.body) };
                let read = match query.answer(&answer).unwrap() {
                    Answer::Json(json) => serde_json::Value::String(String::from_utf8(json).unwrap()),
                    Answer::OtherSchema => serde_json::Value::Null,
                };
                serde_json::json!({ "text": text, "user": user, "compiledFor": compiled_for, "answeredBy": answered_by, "request": hex(&query.body), "answer": hex(&answer), "json": read })
            })
            .collect();
        let fixture = serde_json::to_string_pretty(
            &serde_json::json!({ "root": hex(&root), "upgraded": hex(&upgraded), "cases": cases }),
        )
        .unwrap()
            + "\n";
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/user/Supervisor/ui/src/host/pql-fixture.json"
        );
        if std::env::var_os("PSICL_WRITE_PQL_FIXTURE").is_some() {
            std::fs::write(path, &fixture).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(path).unwrap_or_default(),
            fixture,
            "write it again: PSICL_WRITE_PQL_FIXTURE=1"
        );
    }
}
