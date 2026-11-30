#[psibase::service(name = "basicquery")]
#[allow(non_snake_case)]
mod service {
    use psibase::{serve_graphql, serve_simple_ui, HttpReply, HttpRequest, ServiceWrapper};

    #[action]
    fn add(a: i32, b: i32) -> i32 {
        // Wrapper::call() uses and therefore covers the testing of service::Actions
        assert_eq!(mincallrecvr::Wrapper::call().add2(3, 5), 8);

        a + b
    }

    #[event(history)]
    pub fn history_fn1(msg: String) {}

    /// More arguments than a tuple can be packed with (12): an event's
    /// arguments are a record, not a tuple.
    #[event(history)]
    #[allow(clippy::too_many_arguments)]
    pub fn wide(
        a0: u32,
        a1: u32,
        a2: u32,
        a3: u32,
        a4: u32,
        a5: u32,
        a6: u32,
        a7: u32,
        a8: u32,
        a9: u32,
        a10: u32,
        a11: u32,
        a12: u32,
        a13: u32,
        a14: u32,
        a15: String,
    ) {
    }

    /// Arguments named as the generated emitter's own variables once were
    #[event(history)]
    pub fn told(audience: String, args: u32) {}

    #[action]
    fn emitWide() {
        Wrapper::emit().history().wide(
            0,
            1,
            2,
            3,
            4,
            5,
            6,
            7,
            8,
            9,
            10,
            11,
            12,
            13,
            14,
            "fifteen".to_string(),
        );
        Wrapper::emit().history().told("everybody".to_string(), 7);
    }

    struct Query;

    #[async_graphql::Object]
    impl Query {
        async fn query_fn1(&self) -> Option<String> {
            Some(String::from("Return value"))
        }

        /// The `wide` events, read back by name
        async fn wide(
            &self,
        ) -> async_graphql::Result<psibase::EventConnection<event_structs::history::wide>> {
            psibase::EventQuery::new("history.basicquery.wide").query()
        }

        async fn told(
            &self,
        ) -> async_graphql::Result<psibase::EventConnection<event_structs::history::told>> {
            psibase::EventQuery::new("history.basicquery.told").query()
        }
    }

    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        None.or_else(|| serve_graphql(&request, Query))
            .or_else(|| serve_simple_ui::<Wrapper>(&request))
    }
}
