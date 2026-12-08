//! The node's records for a light client (`psinode-native/LIGHT-RECORDS.md`):
//! the databases `blockConfirm`, `producerChange` and `firstBlock`.
//!
//! The node is a follower that is sent scripted blocks. The chain is not
//! executed by services (`ForkDb::new_for_test`; the executor here stores
//! each block in the block log, as execution does) and the producers have
//! no key: a claim that names no service has no signature to verify. So
//! what decides is the consensus code and the light check
//! (`psinode::snapshot::light_verify`) as the node runs them: which blocks
//! become irreversible, when, and which confirms hold a quorum of which
//! producers. That a signature is verified against a key is not tested
//! here.

mod common;

use common::{open, Harness};
use psibase::{
    AccountNumber, BftConsensus, Block, BlockHeader, BlockInfo, CftConsensus, Checksum256, Claim,
    Consensus, ConsensusData, DbId, JointConsensus, PendingConsensus, Producer, ProducerChangeRecord,
    SignedBlock, StateSignature, StatusRow,
};
use psinode_native::db::Database;
use psinode_native::fork_db::{
    build_state_checksum, check_producer_change_shape, consensus_state_hash, light_header_bytes,
    read_light_header, BlockConfirmBytes, ForkDb, TestExecutor,
};
use psinode_native::system_context::SystemContext;
use psinode_net::{BlockConfirm, BlockMessage, Message, ProducerConfirm};
use psinode_storage::OpenMode;
use std::rc::Rc;
use std::time::Duration;

const PEER: psinode_net::PeerId = 0;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn consensus(bft: bool, names: &[&str]) -> Consensus {
    let producers = names
        .iter()
        .map(|name| Producer {
            name: account(name),
            auth: Claim::default(),
            finality: None,
        })
        .collect();
    Consensus {
        data: if bft {
            ConsensusData::BftConsensus(BftConsensus { producers })
        } else {
            ConsensusData::CftConsensus(CftConsensus { producers })
        },
        services: Vec::new(),
        wasmConfig: Default::default(),
        aggregateFinality: None,
    }
}

fn confirm(num: u32, commits: &[&str], next_commits: Option<&[&str]>) -> Vec<u8> {
    let list = |names: &[&str]| -> Vec<ProducerConfirm> {
        let mut list: Vec<ProducerConfirm> = names
            .iter()
            .map(|name| ProducerConfirm {
                producer: account(name),
                signature: Vec::new(),
            })
            .collect();
        list.sort_by_key(|c| c.producer);
        list
    };
    psio::to_pssz(&BlockConfirm {
        blockNum: num,
        commits: list(commits),
        nextCommits: next_commits.map(list),
        aggregate: None,
        nextAggregate: None,
    })
}

/// Stores each block in the block log of its state, as execution does
/// (the node reads the header of a block that is behind its irreversible
/// block from there), with the status row.
fn executor(system_context: Rc<SystemContext>) -> TestExecutor {
    Box::new(move |prev, block| {
        let shared = &system_context.shared_database;
        let db = Database::new(shared.clone(), prev.revision.clone().expect("the block before was executed"));
        let session = db.start_write(shared.create_writer()).map_err(psinode_native::Error::from)?;
        let num = block.block.header.blockNum;
        db.kv_put(DbId::BlockLog, &num, &block.block).map_err(psinode_native::Error::from)?;
        db.kv_put(DbId::BlockProof, &num, &block.signature).map_err(psinode_native::Error::from)?;
        // The status row, as far as the fork database reads it: the head,
        // the chain id, and the consensus the headers imply.
        let before: Option<StatusRow> = db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .map_err(psinode_native::Error::from)?;
        let info = BlockInfo::new(block.block.header.clone());
        let mut status = before.unwrap_or(StatusRow {
            chainId: info.blockId,
            current: BlockHeader::default(),
            head: None,
            consensus: JointConsensus::default(),
        });
        if let (Some(pending), Some(head)) = (&status.consensus.next, &status.head) {
            if pending.blockNum <= head.header.commitNum {
                status.consensus.current = status.consensus.next.take().unwrap().consensus;
            }
        }
        if let Some(new) = &info.header.newConsensus {
            status.consensus.next = Some(PendingConsensus {
                consensus: new.clone(),
                blockNum: num,
            });
        }
        status.head = Some(info);
        db.kv_put(StatusRow::DB, &psibase::status_key(), &status)
            .map_err(psinode_native::Error::from)?;
        let revision = db.get_modified_revision().map_err(psinode_native::Error::from)?;
        drop(session);
        Ok(revision)
    })
}

/// A follower and the blocks it was sent. The headers are a chain's:
/// `consensusState` is what the blocks before imply.
struct Script {
    _dir: tempfile::TempDir,
    harness: Harness,
    previous: Checksum256,
    previous_commit: u32,
    num: u32,
    joint: JointConsensus,
    blocks: Vec<SignedBlock>,
}

struct Next<'a> {
    commit: u32,
    new_consensus: Option<Consensus>,
    aux: Option<Vec<u8>>,
    signature: &'a [u8],
}

fn commit(commit: u32) -> Next<'static> {
    Next {
        commit,
        new_consensus: None,
        aux: None,
        signature: &[],
    }
}

impl Script {
    fn new() -> Script {
        common::record_log();
        let dir = tempfile::tempdir().unwrap();
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        let chain = ForkDb::new_for_test(system_context.clone(), executor(system_context)).unwrap();
        let mut harness = Harness::new(chain);
        harness.connect(PEER).unwrap();
        Script {
            _dir: dir,
            harness,
            previous: Checksum256::default(),
            previous_commit: 0,
            num: 1,
            joint: JointConsensus::default(),
            blocks: Vec::new(),
        }
    }

    fn chain(&mut self) -> &mut ForkDb {
        &mut self.harness.node.chain
    }

    /// Makes the next block of producer `a` and sends it to the node.
    fn block(&mut self, next: Next<'_>) -> SignedBlock {
        if let Some(pending) = &self.joint.next {
            if pending.blockNum <= self.previous_commit {
                self.joint.current = self.joint.next.take().unwrap().consensus;
            }
        }
        self.num += 1;
        if let Some(new) = &next.new_consensus {
            self.joint.next = Some(PendingConsensus {
                consensus: new.clone(),
                blockNum: self.num,
            });
        }
        let block = SignedBlock {
            block: Block {
                header: BlockHeader {
                    previous: self.previous,
                    blockNum: self.num,
                    time: psibase::BlockTime::from_ticks(1_000_000 * i64::from(self.num)),
                    producer: account("a"),
                    term: 0,
                    commitNum: next.commit,
                    consensusState: consensus_state_hash(&self.joint),
                    newConsensus: next.new_consensus,
                    ..Default::default()
                },
                ..Default::default()
            },
            signature: next.signature.to_vec(),
            auxConsensusData: next.aux,
        };
        self.harness
            .recv(
                PEER,
                Message::Block(BlockMessage {
                    block: psio::pssz::Nested::unchecked(psio::to_pssz(&block)),
                }),
            )
            .unwrap();
        assert!(
            self.harness.disconnected.is_empty(),
            "block {}: {:?}",
            self.num,
            self.harness.node.stats.last_peer_error
        );
        let id = psibase::block_id(&block.block.header);
        assert_eq!(*self.harness.node.chain.get_head_state().block_id(), id, "block {} is not the head", self.num);
        self.previous = id;
        self.previous_commit = next.commit;
        self.blocks.push(block.clone());
        block
    }

    fn header(&self, num: u32) -> &BlockHeader {
        &self.blocks[num as usize - 2].block.header
    }

    fn rows(&self, db: DbId) -> Vec<(u32, Vec<u8>)> {
        self.harness.node.chain.light_records(db).unwrap()
    }

    fn keys(&self, db: DbId) -> Vec<u32> {
        self.rows(db).into_iter().map(|(num, _)| num).collect()
    }

    fn change(&self, start: u32) -> ProducerChangeRecord {
        let bytes = self
            .harness
            .node
            .chain
            .light_record(DbId::ProducerChange, start)
            .unwrap()
            .unwrap_or_else(|| panic!("no producer change record {start}"));
        let record: ProducerChangeRecord = psio::from_pssz(&bytes).unwrap();
        check_producer_change_shape(&record).unwrap();
        record
    }

    fn no_errors(&self) {
        let chain = &self.harness.node.chain;
        assert_eq!(chain.light_record_errors, 0, "{:?}", chain.last_light_record_error);
    }
}

/// The mirror of `BlockConfirm` in the fork database, which reads the
/// block number out of the bytes the node holds, is the same encoding.
#[test]
fn the_fork_database_reads_a_block_confirm_as_the_consensus_writes_it() {
    for bytes in [
        confirm(7, &["a", "b", "c"], None),
        confirm(9, &["c", "a"], Some(&["a", "e"])),
        psio::to_pssz(&BlockConfirm {
            blockNum: 11,
            commits: Vec::new(),
            nextCommits: None,
            aggregate: Some(psinode_net::AggregateConfirm {
                signers: vec![7],
                signature: vec![1, 2, 3],
            }),
            nextAggregate: Some(psinode_net::AggregateConfirm {
                signers: vec![3],
                signature: vec![4],
            }),
        }),
    ] {
        let theirs: BlockConfirm = psio::from_pssz(&bytes).unwrap();
        let ours: BlockConfirmBytes = psio::from_pssz(&bytes).unwrap();
        assert_eq!(ours.blockNum, theirs.blockNum);
        assert_eq!(ours.commits.len(), theirs.commits.len());
        assert_eq!(psio::to_pssz(&ours), bytes);
        assert_eq!(psinode_native::fork_db::confirm_block_num(&bytes), Some(theirs.blockNum));
    }
    assert_eq!(psinode_native::fork_db::confirm_block_num(&[1, 2, 3]), None);
}

/// A CFT chain: the first block's header and the record of the first
/// producer change are written when block 2 is irreversible and not
/// before; a later change of the producers has its record when its end
/// block is irreversible, with the end block's signature as the proof.
#[test]
fn a_change_out_of_a_cft_set_is_recorded_when_its_end_is_irreversible() {
    let mut s = Script::new();
    let genesis = s.block(Next {
        new_consensus: Some(consensus(false, &["a"])),
        ..commit(2)
    });
    // Block 2 is the head and not irreversible: nothing is written.
    assert_eq!(s.chain().commit_index(), 1);
    for db in [DbId::FirstBlock, DbId::ProducerChange, DbId::BlockConfirm] {
        assert!(s.rows(db).is_empty(), "{db:?} has rows before block 2 is irreversible");
    }
    s.block(commit(2));
    assert_eq!(s.chain().commit_index(), 2);
    let first = s.rows(DbId::FirstBlock);
    assert_eq!(first, [(2, light_header_bytes(&genesis.block.header))]);
    // Its id is the chain id.
    assert_eq!(read_light_header(&first[0].1).unwrap().blockId, s.chain().chain_id().unwrap());
    // The first change: out of the set with no producers, in one block.
    let record = s.change(2);
    assert_eq!((record.start, record.commit, record.end), (2, 2, 2));
    assert_eq!(record.proofKind, ProducerChangeRecord::END_SIGNATURE);
    assert_eq!(record.proof, Vec::<u8>::new());
    assert_eq!(record.startHeader, first[0].1);
    assert_eq!(s.keys(DbId::ProducerChange), [2]);

    // {a} -> {a, b, c}: starts at 4, block 6 is the first whose commitNum
    // reaches 4.
    s.block(Next {
        new_consensus: Some(consensus(false, &["a", "b", "c"])),
        ..commit(3)
    });
    s.block(commit(3));
    s.block(Next {
        signature: b"signature of block 6",
        ..commit(4)
    });
    s.block(commit(5));
    // Block 6 is not irreversible yet.
    assert_eq!(s.chain().commit_index(), 5);
    assert_eq!(s.keys(DbId::ProducerChange), [2]);
    s.block(commit(6));
    assert_eq!(s.chain().commit_index(), 6);
    assert_eq!(s.keys(DbId::ProducerChange), [2, 4]);
    let record = s.change(4);
    assert_eq!((record.start, record.commit, record.end), (4, 4, 6));
    assert_eq!(record.proofKind, ProducerChangeRecord::END_SIGNATURE);
    assert_eq!(record.proof, b"signature of block 6");
    assert_eq!(record.startHeader, light_header_bytes(s.header(4)));
    assert_eq!(record.commitHeader, record.startHeader);
    assert_eq!(record.endHeader, light_header_bytes(s.header(6)));
    // The headers are their blocks': the ids are the chain's.
    assert_eq!(read_light_header(&record.endHeader).unwrap().blockId, psibase::block_id(s.header(6)));
    assert_eq!(read_light_header(&record.startHeader).unwrap().header.newConsensus, s.header(4).newConsensus);
    // The block after the end is under the new set alone.
    assert_ne!(s.header(7).consensusState, s.header(6).consensusState);
    // No confirms on a CFT chain.
    assert!(s.rows(DbId::BlockConfirm).is_empty());

    // A confirm that is stored for a block that is irreversible already
    // (a single producer signs its commit after it has committed) is
    // written at once; one that is of another block, or for a block that
    // is not this chain's, is not.
    let id4 = psibase::block_id(s.header(4));
    s.chain().set_block_data(&id4, confirm(5, &["a"], None)).unwrap();
    assert!(s.rows(DbId::BlockConfirm).is_empty());
    let mut other = id4;
    other[31] ^= 1;
    s.chain().set_block_data(&other, confirm(4, &["a"], None)).unwrap();
    assert!(s.rows(DbId::BlockConfirm).is_empty());
    let of_the_head = psibase::block_id(s.header(8));
    s.chain().set_block_data(&of_the_head, confirm(8, &["a"], None)).unwrap();
    assert!(s.rows(DbId::BlockConfirm).is_empty(), "the head is not irreversible");
    s.chain().set_block_data(&id4, confirm(4, &["a"], None)).unwrap();
    assert_eq!(s.rows(DbId::BlockConfirm), [(4, confirm(4, &["a"], None))]);
    s.no_errors();
}

/// The BFT chain of the tests below: `{a, b, c, d}` from block 2, each
/// block made irreversible by the confirm the next block carries;
/// `{a, b, c, e}` announced by block 5; block 7 is the first whose
/// commitNum reaches 5 and carries the confirm of block 6 by both sets.
fn bft_chain(retention: Option<Duration>, last: u32) -> Script {
    let mut s = Script::new();
    s.chain().set_confirm_retention(retention);
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    s.block(Next {
        new_consensus: Some(consensus(true, &["a", "b", "c", "d"])),
        ..commit(2)
    });
    s.block(commit(2));
    s.block(Next {
        aux: Some(confirm(3, &old, None)),
        ..commit(3)
    });
    assert_eq!(s.chain().commit_index(), 3);
    s.block(Next {
        aux: Some(confirm(4, &old, None)),
        new_consensus: Some(consensus(true, &["a", "b", "c", "e"])),
        ..commit(4)
    });
    s.block(commit(4));
    // The end of the change: its commitNum is 5 and what it proves
    // irreversible is block 6.
    s.block(Next {
        aux: Some(confirm(6, &old, Some(&new))),
        ..commit(5)
    });
    assert_eq!(s.chain().commit_index(), 6);
    assert!(s.harness.node.chain.light_record(DbId::ProducerChange, 5).unwrap().is_none());
    // Block 7 is still under both sets.
    s.block(Next {
        aux: Some(confirm(7, &old, Some(&new))),
        ..commit(7)
    });
    assert_eq!(s.chain().commit_index(), 7);
    for num in 9..=last {
        s.block(Next {
            aux: Some(confirm(num - 1, &new, None)),
            ..commit(num - 1)
        });
    }
    assert_eq!(s.chain().commit_index(), last - 1);
    s.no_errors();
    s
}

/// A change out of a BFT set: the record holds the `BlockConfirm` the end
/// block carried, of the block that confirm names (not the block the end
/// block's `commitNum` names), and that confirm is in `blockConfirm` too.
#[test]
fn a_change_out_of_a_bft_set_is_recorded_with_the_confirm_its_end_carried() {
    // Kept for good: every confirm the node held is there.
    let s = bft_chain(None, 12);
    assert_eq!(s.keys(DbId::FirstBlock), [2]);
    assert_eq!(s.keys(DbId::ProducerChange), [2, 5]);
    let first = s.change(2);
    assert_eq!((first.start, first.commit, first.end, first.proofKind), (2, 2, 2, ProducerChangeRecord::END_SIGNATURE));

    let record = s.change(5);
    assert_eq!((record.start, record.commit, record.end), (5, 6, 7));
    assert_eq!(record.proofKind, ProducerChangeRecord::BLOCK_CONFIRM);
    assert_eq!(record.proof, confirm(6, &["a", "b", "c"], Some(&["a", "b", "e"])));
    assert_eq!(record.startHeader, light_header_bytes(s.header(5)));
    assert_eq!(record.commitHeader, light_header_bytes(s.header(6)));
    assert_eq!(record.endHeader, light_header_bytes(s.header(7)));
    assert_eq!(s.header(7).commitNum, 5);

    // The confirms: of every block a later block carried the confirm of.
    // (None of 2: its outgoing set has no producers. None of 5: no block
    // carried one.)
    let confirms = s.rows(DbId::BlockConfirm);
    assert_eq!(confirms.iter().map(|(num, _)| *num).collect::<Vec<_>>(), [3, 4, 6, 7, 8, 9, 10, 11]);
    for (num, bytes) in &confirms {
        let decoded: BlockConfirm = psio::from_pssz(bytes).unwrap();
        assert_eq!(decoded.blockNum, *num);
        // A block of the joint period is confirmed by both sets.
        assert_eq!(decoded.nextCommits.is_some(), (5..=7).contains(num), "block {num}");
    }
    assert_eq!(confirms[2].1, record.proof);
    // The default: 30 days.
    assert_eq!(psinode_native::fork_db::DEFAULT_CONFIRM_RETENTION_SECS, 2_592_000);
}

/// Confirms past the retention go, by block time; the confirm a producer
/// change record names stays.
#[test]
fn old_confirms_are_pruned_and_the_confirm_of_a_producer_change_is_kept() {
    // The blocks are a second apart; block 24 is the newest irreversible
    // block; five seconds are kept.
    let s = bft_chain(Some(Duration::from_secs(5)), 25);
    assert_eq!(s.keys(DbId::BlockConfirm), [6, 19, 20, 21, 22, 23, 24]);
    // (3 and 4, and 7 to 18)
    assert_eq!(s.harness.node.chain.confirms_pruned, 2 + 12);
    // The record still has its own copy, and it is the row that was kept.
    let record = s.change(5);
    assert_eq!(record.commit, 6);
    assert_eq!(s.rows(DbId::BlockConfirm)[0].1, record.proof);
    assert_eq!(s.keys(DbId::ProducerChange), [2, 5]);
    assert_eq!(s.keys(DbId::FirstBlock), [2]);

    // Without a retention nothing goes.
    let s = bft_chain(None, 25);
    assert_eq!(s.keys(DbId::BlockConfirm).len(), 22 - 1);
    assert_eq!(s.harness.node.chain.confirms_pruned, 0);
}

/// What a node that joins from a snapshot is sent before the snapshot: the
/// headers of each producer change, as the sender reads them from its
/// block log (the header alone, the signature, and the confirm it holds
/// for the block).
fn headers_for_a_new_node(source: &Script) -> Vec<SignedBlock> {
    [2u32, 5, 6, 7]
        .iter()
        .map(|num| {
            let stored = source.harness.node.chain.get_block_by_num(*num).unwrap().unwrap();
            SignedBlock {
                block: Block {
                    header: stored.block.block.header.clone(),
                    transactions: Vec::new(),
                },
                signature: stored.block.signature.clone(),
                auxConsensusData: stored.block.auxConsensusData.clone(),
            }
        })
        .collect()
}

/// A new node is given `headers` and then a snapshot whose state is of
/// block `head` of `source`'s chain. Returns the node, and how it ended.
fn join(source: &Script, headers: &[SignedBlock], head: u32) -> (tempfile::TempDir, ForkDb, Result<(), String>) {
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let mut chain = ForkDb::new(system_context.clone()).unwrap();
    let result = (|| -> Result<(), String> {
        let mut validator = Box::new(chain.light_validate().map_err(|e| e.to_string())?);
        for header in headers {
            chain
                .push_light_header(&mut validator, header, &mut |c, s, i, b| {
                    psinode::snapshot::light_verify(c, s, i, b)
                })
                .map_err(|e| e.to_string())?;
        }
        // The state: a status row whose head is the snapshot's block.
        let info = BlockInfo::new(source.header(head).clone());
        let status = StatusRow {
            chainId: psibase::block_id(source.header(2)),
            current: BlockHeader::default(),
            head: Some(info.clone()),
            consensus: JointConsensus {
                current: consensus(true, &["a", "b", "c", "e"]),
                next: None,
            },
        };
        let mut loader = chain.start_snapshot(validator, &info.blockId);
        let key = psio::to_key(&psibase::status_key());
        let value = psio::to_pssz(&status);
        chain
            .add_to_snapshot(&mut loader, DbId::Service as u32, Vec::new(), Vec::new(), std::iter::empty())
            .map_err(|e| e.to_string())?;
        chain
            .add_to_snapshot(
                &mut loader,
                DbId::Native as u32,
                Vec::new(),
                Vec::new(),
                [(key.as_slice(), value.as_slice())].into_iter(),
            )
            .map_err(|e| e.to_string())?;
        let hash = build_state_checksum(&system_context, &loader.revision).map_err(|e| e.to_string())?;
        let signatures: Vec<StateSignature> = ["a", "e"]
            .iter()
            .map(|name| StateSignature {
                account: account(name),
                claim: Claim::default(),
                rawData: Vec::new(),
            })
            .collect();
        let applied = chain.apply_snapshot(loader, &hash, &signatures).map_err(|e| e.to_string())?;
        assert_eq!(applied, Some(info.blockId));
        Ok(())
    })();
    (dir, chain, result)
}

fn nothing_recorded(chain: &ForkDb) {
    for db in [DbId::FirstBlock, DbId::ProducerChange, DbId::BlockConfirm] {
        assert!(chain.light_records(db).unwrap().is_empty(), "{db:?}");
    }
    assert_eq!(chain.get_head().blockNum, 1);
}

/// A node that joins from a snapshot has the first block's header and the
/// record of every producer change, made by itself from the headers that
/// came before the snapshot and that its light check accepted.
#[test]
fn a_node_that_joins_from_a_snapshot_has_the_first_block_and_the_producer_changes() {
    let source = bft_chain(None, 12);
    let headers = headers_for_a_new_node(&source);
    // (The sender has block 7 from its block log, with the confirm it
    // holds for block 7 itself: the one block 8 carried.)
    assert_eq!(
        headers[3].auxConsensusData,
        Some(confirm(7, &["a", "b", "c"], Some(&["a", "b", "e"])))
    );
    let (_dir, chain, result) = join(&source, &headers, 10);
    result.unwrap();
    assert_eq!(chain.get_head().blockNum, 10);
    assert_eq!(chain.commit_index(), 10);

    // The first block: the source's, and the chain id's.
    let first = chain.light_records(DbId::FirstBlock).unwrap();
    assert_eq!(first, source.rows(DbId::FirstBlock));
    assert_eq!(read_light_header(&first[0].1).unwrap().blockId, chain.chain_id().unwrap());

    // The producer changes. The first is the source's record byte for
    // byte. The second proves the same change by the confirm the sender
    // held for the end block: of block 7 itself, where the source, which
    // was sent block 7, recorded the confirm block 7 carried, of block 6.
    let changes = chain.light_records(DbId::ProducerChange).unwrap();
    assert_eq!(changes.iter().map(|(num, _)| *num).collect::<Vec<_>>(), [2, 5]);
    assert_eq!(changes[0], source.rows(DbId::ProducerChange)[0]);
    let record: ProducerChangeRecord = psio::from_pssz(&changes[1].1).unwrap();
    check_producer_change_shape(&record).unwrap();
    let theirs = source.change(5);
    assert_eq!((record.start, record.commit, record.end), (5, 7, 7));
    assert_eq!(record.startHeader, theirs.startHeader);
    assert_eq!(record.endHeader, theirs.endHeader);
    assert_eq!(record.commitHeader, record.endHeader);
    assert_eq!(record.proofKind, ProducerChangeRecord::BLOCK_CONFIRM);
    assert_eq!(record.proof, confirm(7, &["a", "b", "c"], Some(&["a", "b", "e"])));
    // The confirm the record rests on is in blockConfirm.
    assert_eq!(chain.light_records(DbId::BlockConfirm).unwrap(), [(7, record.proof.clone())]);

    // With the end block as the source was sent it (the confirm of block
    // 6), the record is the source's, byte for byte.
    let mut as_sent = headers.clone();
    as_sent[3].auxConsensusData = source.blocks[7 - 2].auxConsensusData.clone();
    let (_dir, chain, result) = join(&source, &as_sent, 10);
    result.unwrap();
    assert_eq!(chain.light_records(DbId::ProducerChange).unwrap(), source.rows(DbId::ProducerChange));
    assert_eq!(chain.light_records(DbId::BlockConfirm).unwrap(), [(6, theirs.proof.clone())]);

    // After a restart the records are there.
    drop(chain);
    let (system_context, _shared) = open(_dir.path(), OpenMode::ReadWrite);
    let chain = ForkDb::new(system_context).unwrap();
    assert_eq!(chain.light_records(DbId::ProducerChange).unwrap(), source.rows(DbId::ProducerChange));
    assert_eq!(chain.light_records(DbId::FirstBlock).unwrap(), source.rows(DbId::FirstBlock));
}

/// What came with a snapshot is not taken on anybody's word: a confirm
/// without a quorum, a header that is not its block's, and a first block
/// that is not the chain's are refused, and nothing is recorded.
#[test]
fn a_changed_header_or_confirm_is_refused_and_nothing_is_recorded() {
    let source = bft_chain(None, 12);
    let headers = headers_for_a_new_node(&source);
    let refused = |what: &str, headers: Vec<SignedBlock>, why: &str| {
        let (_dir, chain, result) = join(&source, &headers, 10);
        let error = result.expect_err(what);
        assert!(error.contains(why), "{what}: {error}");
        nothing_recorded(&chain);
    };

    // The confirm of the end block: the new set's quorum is cut to two of
    // four, then the old set's; then it names a block that was not sent.
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(7, &["a", "b", "c"], Some(&["a", "b"])));
    refused("no quorum of the new set", changed, "Not enough confirmations");
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(7, &["a", "b"], Some(&["a", "b", "e"])));
    refused("no quorum of the old set", changed, "Not enough confirmations");
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(7, &["a", "b", "c"], None));
    refused("no commits of the new set", changed, "nextCommits required");
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(7, &["a", "b", "x"], Some(&["a", "b", "e"])));
    refused("a signer that is no producer", changed, "Not a valid producer");
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(4, &["a", "b", "c"], Some(&["a", "b", "e"])));
    refused("a confirm of a block before the change", changed, "Missing committed block");
    let mut changed = headers.clone();
    changed[3].auxConsensusData = None;
    refused("no confirm", changed, "Consensus data missing");

    // A header of the change that names another set than the chain's.
    let mut changed = headers.clone();
    changed[1].block.header.newConsensus = Some(consensus(true, &["a", "b", "c", "x"]));
    refused("another new set", changed, "consensus state does not match");

    // The first block: its header passes the light check (nothing signs
    // it), and it is not the block the chain id names.
    let mut changed = headers.clone();
    changed[0].block.header.time = psibase::BlockTime::from_ticks(1);
    refused("another first block", changed, "not the first block of the chain");

    // A snapshot that comes without the first block leaves a new node
    // without it: refused.
    let (_dir, chain, result) = join(&source, &[], 10);
    assert!(result.is_err());
    nothing_recorded(&chain);
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The worked examples of `LIGHT-RECORDS.md`, byte for byte.
#[test]
fn the_worked_examples_of_the_write_up() {
    // Keys: a block number, four bytes, most significant first.
    assert_eq!(hex(&psio::to_key(&2u32)), "00000002");
    assert_eq!(hex(&psio::to_key(&0x0102_0304u32)), "01020304");
    assert_eq!(DbId::BlockConfirm as u32, 96);
    assert_eq!(DbId::ProducerChange as u32, 97);
    assert_eq!(DbId::FirstBlock as u32, 98);
    assert_eq!(DbId::BlockProof as u32, 4);

    // A BlockConfirm of block 6 by a, b, c of the old set and a, b, e of
    // the new, with signatures of one and two bytes.
    let signed = |names: &[(&str, &[u8])]| -> Vec<ProducerConfirm> {
        names
            .iter()
            .map(|(name, signature)| ProducerConfirm {
                producer: account(name),
                signature: signature.to_vec(),
            })
            .collect()
    };
    let block_confirm = psio::to_pssz(&BlockConfirm {
        blockNum: 6,
        commits: signed(&[("a", &[0xa1]), ("b", &[0xb1])]),
        nextCommits: Some(signed(&[("a", &[0xa2, 0xa3])])),
        aggregate: None,
        nextAggregate: None,
    });
    assert_eq!(
        hex(&block_confirm),
        concat!(
            "0c000000", "06000000", "0c000000", "36000000",
            "08000000", "19000000",
            "0c000000", "005bb9fde21e9804", "0c000000", "a1",
            "0c000000", "00e44b4a93bb0d05", "0c000000", "b1",
            "01", "04000000",
            "0c000000", "005bb9fde21e9804", "0c000000", "a2a3",
        )
    );

    // The header of a first block and its record.
    let header = BlockHeader {
        previous: Checksum256::default(),
        blockNum: 2,
        time: psibase::BlockTime::from_ticks(1_000_000),
        producer: account("a"),
        term: 0,
        commitNum: 2,
        consensusState: [0x11; 32],
        trxMerkleRoot: [0x22; 32],
        eventMerkleRoot: [0x33; 32],
        newConsensus: None,
        authCode: None,
    };
    let header_bytes = light_header_bytes(&header);
    assert_eq!(
        hex(&header_bytes),
        format!(
            "9c000000{}0200000040420f0000000000005bb9fde21e98040000000002000000{}{}{}",
            "00".repeat(32),
            "11".repeat(32),
            "22".repeat(32),
            "33".repeat(32)
        )
    );
    assert_eq!(
        hex(&psibase::sha256(&header_bytes)),
        "aa70636286fe8b16db958648382e05593dd8df5678cf4bca5a503526ae531e66"
    );
    assert_eq!(
        hex(&psibase::block_id(&header)),
        "0000000286fe8b16db958648382e05593dd8df5678cf4bca5a503526ae531e66"
    );
    // A header that announces a consensus has one more place in its fixed
    // part.
    let mut announcing = header.clone();
    announcing.newConsensus = Some(consensus(true, &["a"]));
    assert_eq!(&light_header_bytes(&announcing)[..4], [0xa0, 0, 0, 0]);
    let mut with_code = header.clone();
    with_code.authCode = Some(vec![psibase::BlockHeaderCode {
        vmType: 0,
        vmVersion: 1,
        code: vec![1, 2, 3],
    }]);
    assert_eq!(light_header_bytes(&with_code), header_bytes);
    assert_eq!(psibase::block_id(&with_code), psibase::block_id(&header));
    let mut id = psibase::sha256(&header_bytes);
    id[..4].copy_from_slice(&2u32.to_be_bytes());
    assert_eq!(id, psibase::block_id(&header));

    let record = ProducerChangeRecord {
        start: 5,
        commit: 6,
        end: 7,
        startHeader: vec![0x05; 3],
        commitHeader: vec![0x06; 2],
        endHeader: vec![0x07; 1],
        proofKind: ProducerChangeRecord::BLOCK_CONFIRM,
        proof: vec![0xcc; 4],
    };
    assert_eq!(
        hex(&psio::to_pssz(&record)),
        concat!(
            "1d000000", "05000000", "06000000", "07000000",
            "1d000000", "20000000", "22000000", "01", "23000000",
            "050505", "0606", "07", "cccccccc",
        )
    );
    assert_eq!(psio::from_pssz::<ProducerChangeRecord>(&psio::to_pssz(&record)).unwrap(), record);
    // What a commit is a signature of: the type byte 39, then the message.
    let signed = psinode_net::commit_signed_bytes(&psibase::block_id(&header), account("a"), &Claim::default());
    assert_eq!(signed[0], 0x27);
    assert_eq!(&psibase::BlockSignatureInfo::new(&[0x55; 32]).data[..5], [0x00, 0xce, 0xa8, 0x42, 0x55]);
}
