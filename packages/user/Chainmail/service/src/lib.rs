//! Chainmail Service
//!
//! Provides the Chainmail service, a simple email-like client.

mod event_query_helpers;
mod helpers;
mod tables;

#[psibase::service(tables = "tables::tables")]
mod service {
    use crate::event_query_helpers::serve_rest_api;
    use crate::tables::tables::{InitRow, InitTable, SavedMessage, SavedMessageTable};

    use psibase::services::accounts::Wrapper as AccountsSvc;
    use psibase::services::events::Wrapper as EventsSvc;
    use psibase::services::sites::Wrapper as SitesSvc;
    use psibase::services::transact::Wrapper as TransactSvc;
    use psibase::{
        get_sender, serve_graphql_and_pql, AccountNumber, EventDb, HttpReply, HttpRequest, MethodNumber,
        RawKey, ServiceWrapper, Table, TableQuery, TimePointSec,
    };

    #[action]
    fn init() {
        let table = InitTable::new();
        table.put(&InitRow {}).unwrap();

        SitesSvc::call().enableSpa(true);

        EventsSvc::call().addIndex(
            EventDb::HistoryEvent,
            SERVICE,
            MethodNumber::from("sent"),
            0,
        );
        EventsSvc::call().addIndex(
            EventDb::HistoryEvent,
            SERVICE,
            MethodNumber::from("sent"),
            1,
        );
    }

    /// Send message
    /// by emiting a `sent` event
    #[action]
    fn send(receiver: AccountNumber, subject: String, body: String) {
        assert!(
            AccountsSvc::call().exists(receiver),
            "receiver account {receiver} doesn't exist"
        );
        let datetime = TransactSvc::call().currentBlock().time.floor::<psibase::psio::time::Seconds>();
        Wrapper::emit()
            .history()
            .sent(get_sender(), receiver, subject, body, datetime);
    }

    /// Archive message
    /// by emiting an `archived` event
    #[action]
    fn archive(msg_id: u64) {
        let saved_messages_table = SavedMessageTable::read();
        if let Some(rec) = saved_messages_table.get_index_pk().get(&msg_id) {
            unsave(
                msg_id,
                rec.sender,
                rec.subject,
                rec.body,
                rec.datetime.ticks(),
            );
        }

        Wrapper::emit()
            .history()
            .archive(get_sender().to_string() + &msg_id.to_string());
    }

    /// Save a message
    /// Events can be pruned by nodes. Since Chainmail relies on events to "store" messages,
    /// `save` copies a message into state where it can be stored indefinitely at the user's expense.
    #[action]
    fn save(
        msg_id: u64,
        receiver: AccountNumber,
        sender: AccountNumber,
        subject: String,
        body: String,
        datetime: i64,
    ) {
        assert_eq!(get_sender(), receiver, "only receiver of email can save it");

        let saved_messages_table = SavedMessageTable::new();
        saved_messages_table
            .put(&SavedMessage {
                msg_id,
                receiver,
                sender,
                subject,
                body,
                datetime: TimePointSec::from_ticks(datetime),
            })
            .unwrap();
    }

    /// Unsave a message
    /// `unsave` releases the state storage for a previously saved message
    #[action]
    fn unsave(msg_id: u64, sender: AccountNumber, subject: String, body: String, datetime: i64) {
        let saved_messages_table = SavedMessageTable::new();

        saved_messages_table.remove(&SavedMessage {
            msg_id,
            receiver: get_sender(),
            sender,
            subject,
            body,
            datetime: TimePointSec::from_ticks(datetime),
        });
    }

    #[event(history)]
    pub fn sent(
        sender: AccountNumber,
        receiver: AccountNumber,
        subject: String,
        body: String,
        datetime: TimePointSec,
    ) {
    }
    #[event(history)]
    pub fn archive(msg_id: String) {}

    use async_graphql::connection::Connection;
    struct Query;

    // The two GraphQL layers describe the same types, fields and arguments.
    #[cfg(test)]
    #[test]
    fn pql_agrees_with_graphql() {
        psibase::pql_agrees_with_graphql::<Query>().unwrap();
    }

    #[psio::graphql_object]
    #[async_graphql::Object]
    impl Query {
        async fn get_saved_msgs(
            &self,
            receiver: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, SavedMessage>, async_graphql::Error> {
            let saved_msgs_table = SavedMessageTable::read();
            TableQuery::subindex::<AccountNumber>(
                saved_msgs_table.get_index_by_receiver(),
                &receiver,
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
        }
    }

    /// Serve REST and GraphQL calls
    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        None.or_else(|| serve_graphql_and_pql(&request, Query))
            .or_else(|| serve_rest_api(&request))
    }
}

#[cfg(test)]
mod tests;
