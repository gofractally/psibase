use crate::api::live::{
    BlockPage, ConsensusChanges, EventRootBlocks, Recent, TimeGaps, WholeBlock,
};
use crate::chain;
use crate::service::{self, Range};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, envelope, host, Error, Result};
use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    Blocks(Range),
    Block(u32),
    ConsensusChanges(Option<u32>, Option<u32>),
    TimeGaps(Option<u32>, Option<u32>),
    MerkleEventBlocks(Option<u32>, Option<u32>),
}

type Read = std::result::Result<Rc<dyn Any>, String>;

#[derive(Default)]
pub struct Kept(RefCell<BTreeMap<Need, Read>>);

impl Kept {
    fn failure(&self) -> Option<String> {
        self.0
            .borrow()
            .values()
            .find_map(|read| read.as_ref().err().cloned())
    }
}

#[derive(Default)]
pub struct Root {
    kept: Rc<Kept>,
    needs: RefCell<Vec<Need>>,
}

impl Root {
    fn get<T: Clone + 'static>(&self, need: Need) -> std::result::Result<Option<T>, String> {
        let held = self.kept.0.borrow().get(&need).cloned();
        match held {
            Some(Ok(value)) => Ok(value.downcast_ref::<Option<T>>().cloned().flatten()),
            Some(Err(why)) => Err(why),
            None => {
                self.needs.borrow_mut().push(need);
                Ok(None)
            }
        }
    }
}

#[psio::graphql_object(name = "Query")]
impl Root {
    /// The chain's newest blocks as the plugin holds them, with the
    /// heights at which a block it held was replaced. Answered again at
    /// each new block the node says, for as long as a live query is open:
    /// the block log is then read from the newest block held on, and
    /// nothing is read because time passed. A query that is answered once
    /// says what is held at that moment.
    fn recent(&self) -> Recent {
        chain::recent()
    }

    /// A page of the block log, oldest first: the blocks whose numbers
    /// are above `gt` and below `lt`; the `first` or the `last` of them.
    /// The explorer service cuts a page short by size: `hasPreviousPage`
    /// and `hasNextPage` say where the log goes on. Read when the query
    /// is opened.
    fn blocks(
        &self,
        gt: Option<u32>,
        lt: Option<u32>,
        first: Option<u32>,
        last: Option<u32>,
    ) -> std::result::Result<Option<BlockPage>, String> {
        self.get(Need::Blocks(Range {
            gt,
            lt,
            first,
            last,
            ..Range::default()
        }))
    }

    /// One block with its whole header. Null: the block log does not
    /// hold a block of that number. Read when the query is opened.
    fn block(&self, block_num: u32) -> std::result::Result<Option<WholeBlock>, String> {
        self.get(Need::Block(block_num))
    }

    /// The blocks at which the consensus changed, among at most
    /// `maxBlocks` blocks before `before` (the newest, where it is not
    /// given). Read when the query is opened.
    fn consensus_changes(
        &self,
        before: Option<u32>,
        max_blocks: Option<u32>,
    ) -> std::result::Result<Option<ConsensusChanges>, String> {
        self.get(Need::ConsensusChanges(before, max_blocks))
    }

    /// The blocks that came late, among at most `maxBlocks` blocks before
    /// `before` (the newest, where it is not given). Read when the query
    /// is opened.
    fn time_gaps(
        &self,
        before: Option<u32>,
        max_blocks: Option<u32>,
    ) -> std::result::Result<Option<TimeGaps>, String> {
        self.get(Need::TimeGaps(before, max_blocks))
    }

    /// The blocks in which merkle events were emitted, among at most
    /// `maxBlocks` blocks before `before` (the newest, where it is not
    /// given). Read when the query is opened.
    fn merkle_event_blocks(
        &self,
        before: Option<u32>,
        max_blocks: Option<u32>,
    ) -> std::result::Result<Option<EventRootBlocks>, String> {
        self.get(Need::MerkleEventBlocks(before, max_blocks))
    }
}

fn held<T: 'static>(value: Option<T>) -> Rc<dyn Any> {
    Rc::new(value)
}

async fn read(need: &Need) -> Result<Rc<dyn Any>> {
    Ok(match need {
        Need::Blocks(range) => held(Some(service::blocks(range, 0).await?)),
        Need::Block(number) => held(service::block(*number).await?),
        Need::ConsensusChanges(before, max_blocks) => held(Some(
            service::consensus_changes(*before, *max_blocks).await?,
        )),
        Need::TimeGaps(before, max_blocks) => {
            held(Some(service::time_gaps(*before, *max_blocks).await?))
        }
        Need::MerkleEventBlocks(before, max_blocks) => held(Some(
            service::merkle_event_blocks(*before, *max_blocks).await?,
        )),
    })
}

async fn evaluate(query: &[u8], kept: &Rc<Kept>) -> Vec<u8> {
    loop {
        let root = Root {
            kept: kept.clone(),
            needs: RefCell::default(),
        };
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        let needs = root.needs.take();
        if needs.is_empty() {
            return answer;
        }
        for need in needs {
            if kept.0.borrow().contains_key(&need) {
                continue;
            }
            let read = read(&need).await.map_err(|error| error.text().to_string());
            kept.0.borrow_mut().insert(need, read);
        }
    }
}

fn own_view() -> Result<()> {
    let service = host::service();
    let sender = host::sender();
    if host::origin() == service
        && envelope::is_view(&sender)
        && envelope::app_of(&sender) == service
    {
        Ok(())
    } else {
        Err(Error::new("This is for Explorer's own page."))
    }
}

pub async fn serve(query: Vec<u8>) -> Result<Live> {
    own_view()?;
    let _watching = chain::watch();
    let changed = chain::changed();
    let kept = Rc::new(Kept::default());
    let last: RefCell<Option<Live>> = RefCell::new(None);
    pcp::live::serve(&changed, || async {
        let answer = evaluate(&query, &kept).await;
        let mut item = Live {
            block: chain::block(),
            pending: false,
            followed: chain::followed(),
            answer,
        };
        let mut last = last.borrow_mut();
        if let Some(was) = last.as_ref() {
            if (was.followed, &was.answer) == (item.followed, &item.answer) {
                item.block = was.block;
            }
        }
        *last = Some(item.clone());
        Ok(item)
    })
    .await
}

pub async fn read_once(query: Vec<u8>) -> Result<Vec<u8>> {
    own_view()?;
    let kept = Rc::new(Kept::default());
    let answer = evaluate(&query, &kept).await;
    match kept.failure() {
        Some(why) => Err(Error::new(why)),
        None => Ok(answer),
    }
}
