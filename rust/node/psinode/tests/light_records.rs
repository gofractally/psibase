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
    Consensus, ConsensusData, DbId, JointConsensus, PendingConsensus, Producer,
    ProducerChangeFinality, ProducerChangeRecord, SignedBlock, StateChecksum, StateSignature,
    StatusRow,
};
use psinode_native::db::Database;
use psinode_native::fork_db::{
    build_state_checksum, check_producer_change_shape, consensus_state_hash, light_header_bytes,
    read_light_header, BlockConfirmBytes, ForkDb, ForkError, SnapshotLoader, TestExecutor,
};
use psinode_native::system_context::SystemContext;
use psinode_net::{BlockConfirm, BlockMessage, Message, ProducerConfirm};
use psinode_storage::OpenMode;
use std::rc::Rc;
use std::time::Duration;

const PEER: psinode_net::PeerId = 0;

/// A script's producer letter is a role in the order of the account
/// numbers, not the account of that name: see `common::script_account`.
fn account(name: &str) -> AccountNumber {
    common::script_account(name)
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
        let db = Database::new(
            shared.clone(),
            prev.revision
                .clone()
                .expect("the block before was executed"),
        );
        let session = db
            .start_write(shared.create_writer())
            .map_err(psinode_native::Error::from)?;
        let num = block.block.header.blockNum;
        db.put_block(&block.block)
            .map_err(psinode_native::Error::from)?;
        db.kv_put(DbId::BlockProof, &num, &block.signature)
            .map_err(psinode_native::Error::from)?;
        // The status row, as far as the fork database reads it: the head,
        // the chain id, and the consensus the headers imply.
        let before: Option<StatusRow> = db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .map_err(psinode_native::Error::from)?;
        let info = BlockInfo::new(block.block.header.clone());
        let mut status = before.unwrap_or(StatusRow {
            debug: None,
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
        let revision = db
            .get_modified_revision()
            .map_err(psinode_native::Error::from)?;
        drop(session);
        Ok(revision)
    })
}

/// A follower and the blocks it was sent. The headers are a chain's:
/// `consensusState` is what the blocks before imply.
struct Script {
    _dir: tempfile::TempDir,
    shared: psinode_native::db::SharedDatabase,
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
    auth_code: Option<Vec<psibase::BlockHeaderCode>>,
    delta_set: Option<psibase::DeltaSetRef>,
}

fn commit(commit: u32) -> Next<'static> {
    Next {
        commit,
        new_consensus: None,
        aux: None,
        signature: &[],
        auth_code: None,
        delta_set: None,
    }
}

impl Script {
    fn new() -> Script {
        common::record_log();
        let dir = tempfile::tempdir().unwrap();
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        let chain = ForkDb::new_for_test(system_context.clone(), executor(system_context)).unwrap();
        let mut harness = Harness::new(chain);
        harness.connect(PEER).unwrap();
        Script {
            _dir: dir,
            shared,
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
        let num = self.num + 1;
        match self.try_block(next) {
            Ok(block) => block,
            Err(e) => panic!("block {num}: {e}"),
        }
    }

    /// As [`Script::block`]; the error is what the node refused the block
    /// for (the script is then at its end: the peer is disconnected).
    fn try_block(&mut self, next: Next<'_>) -> Result<SignedBlock, String> {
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
                    time: psibase::BlockTime::from_ticks(self.num),
                    producer: account("a"),
                    term: 0,
                    commitNum: next.commit,
                    consensusState: consensus_state_hash(&self.joint),
                    newConsensus: next.new_consensus,
                    authCode: next.auth_code,
                    // Every block but the first names a state delta (this
                    // node has no delta thread: the member is taken as it
                    // is), so the headers the records hold have the member.
                    previousDelta: (self.num > 2).then(|| psibase::StateDeltaRef {
                        id: psibase::sha256(&self.num.to_le_bytes()),
                        size: u64::from(self.num),
                    }),
                    deltaSet: next.delta_set,
                    // Every header has the root of the deployment tree.
                    // The executor here computes none and the states have
                    // no tree: the root of the tree with no leaf.
                    deploymentRoot: Some(psibase::deployments::empty()),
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
        if !self.harness.disconnected.is_empty() {
            return Err(format!("{:?}", self.harness.node.stats.last_peer_error));
        }
        let id = psibase::block_id(&block.block.header);
        if *self.harness.node.chain.get_head_state().block_id() != id {
            return Err(format!("block {} is not the head", self.num));
        }
        self.previous = id;
        self.previous_commit = next.commit;
        self.blocks.push(block.clone());
        Ok(block)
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
        assert_eq!(
            chain.light_record_errors, 0,
            "{:?}",
            chain.last_light_record_error
        );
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
        assert_eq!(
            psinode_native::fork_db::confirm_block_num(&bytes),
            Some(theirs.blockNum)
        );
    }
    assert_eq!(psinode_native::fork_db::confirm_block_num(&[1, 2, 3]), None);
}

/// doc/consensus/header-v2.md, section 4, rule L1: every header the
/// records hold (`firstBlock`, and `startHeader`, `commitHeader`,
/// `endHeader` and `finality.headers` of `producerChange`) is exactly the
/// bytes its block's id is the hash of, and a reader's id for it is the
/// SHA-256 of the bytes as stored with the block number over the first
/// four bytes. Here with headers that carry `previousDelta`, and one
/// (block 4) that the block has with `authCode`.
#[test]
fn the_headers_the_records_hold_are_the_bytes_hashed_and_hash_to_the_blocks_id() {
    let new = ["a", "b", "e"];
    // A CFT chain; block 4 announces a verify service and carries its
    // code in authCode; block 6 ends the change.
    let (x, x_code) = verify_service("verify-x", b"code of x");
    let mut announced = consensus(false, &["a"]);
    announced.services = vec![x];
    let mut cft = Script::new();
    cft.block(Next {
        new_consensus: Some(consensus(false, &["a"])),
        ..commit(2)
    });
    cft.block(commit(2));
    cft.block(Next {
        new_consensus: Some(announced),
        auth_code: Some(vec![x_code]),
        ..commit(3)
    });
    cft.block(commit(3));
    cft.block(commit(4));
    cft.block(commit(5));
    cft.block(commit(6));
    assert_eq!(cft.keys(DbId::ProducerChange), [2, 4]);
    assert!(cft.header(4).authCode.is_some() && cft.header(4).previousDelta.is_some());
    // A BFT chain whose records have the `finality` part, with headers.
    let mut bft = bft_chain_to_the_end(Some(Duration::from_secs(5)));
    bft.block(commit(6));
    bft.block(Next {
        aux: Some(confirm(8, &new, None)),
        ..commit(8)
    });

    let (mut held, mut with_delta, mut with_code) = (0, 0, 0);
    for s in [&cft, &bft] {
        let mut stored: Vec<Vec<u8>> = s
            .rows(DbId::FirstBlock)
            .into_iter()
            .map(|(_, row)| row)
            .collect();
        assert_eq!(stored.len(), 1);
        for start in s.keys(DbId::ProducerChange) {
            let record = s.change(start);
            stored.extend([record.startHeader, record.commitHeader, record.endHeader]);
            stored.extend(record.finality.into_iter().flat_map(|f| f.headers));
        }
        for bytes in stored {
            let num = psibase::packed_header_block_num(&bytes).unwrap();
            let header = s.header(num);
            let id = psibase::block_id(header);
            // Exactly `hashed`: of the header as the block has it ...
            let packed = psio::to_pssz(header);
            assert_eq!(
                &psibase::header_without_auth_code(&packed).unwrap()[..],
                &bytes[..],
                "block {num}"
            );
            // ... and the function leaves the stored bytes as they are.
            assert!(matches!(
                psibase::header_without_auth_code(&bytes).unwrap(),
                std::borrow::Cow::Borrowed(_)
            ));
            // The reader's id: the hash of the bytes as stored.
            let mut read = psibase::sha256(&bytes);
            read[..4].copy_from_slice(&num.to_be_bytes());
            assert_eq!(read, id, "block {num}");
            assert_eq!(
                psibase::packed_header_block_id(&bytes).unwrap(),
                id,
                "block {num}"
            );
            assert_eq!(
                read_light_header(&bytes).unwrap().blockId,
                id,
                "block {num}"
            );
            held += 1;
            with_delta += usize::from(header.previousDelta.is_some());
            with_code += usize::from(header.authCode.is_some());
        }
    }
    assert!(held >= 12, "{held}");
    assert!(with_delta >= 8, "{with_delta}");
    assert!(with_code >= 1, "{with_code}");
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
        assert!(
            s.rows(db).is_empty(),
            "{db:?} has rows before block 2 is irreversible"
        );
    }
    s.block(commit(2));
    assert_eq!(s.chain().commit_index(), 2);
    let first = s.rows(DbId::FirstBlock);
    assert_eq!(first, [(2, light_header_bytes(&genesis.block.header))]);
    // Its id is the chain id.
    assert_eq!(
        read_light_header(&first[0].1).unwrap().blockId,
        s.chain().chain_id().unwrap()
    );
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
    // (The producers of this script have no key, and a claim that names
    // no service has the empty proof, L4 of doc/consensus/header-v2.md:
    // the end block's signature is the empty one. Until that rule the
    // script signed block 6 with some bytes, which every node took. A
    // record with a real signature as its proof is shown on the live
    // chain with keys, `delta_attest_live.py --phases keys`.)
    s.block(commit(4));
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
    assert_eq!(record.proof, Vec::<u8>::new());
    assert_eq!(record.startHeader, light_header_bytes(s.header(4)));
    assert_eq!(record.commitHeader, record.startHeader);
    assert_eq!(record.endHeader, light_header_bytes(s.header(6)));
    // The headers are their blocks': the ids are the chain's.
    assert_eq!(
        read_light_header(&record.endHeader).unwrap().blockId,
        psibase::block_id(s.header(6))
    );
    assert_eq!(
        read_light_header(&record.startHeader)
            .unwrap()
            .header
            .newConsensus,
        s.header(4).newConsensus
    );
    // The block after the end is under the new set alone.
    assert_ne!(s.header(7).consensusState, s.header(6).consensusState);
    // No confirms on a CFT chain.
    assert!(s.rows(DbId::BlockConfirm).is_empty());

    // A confirm that is stored for a block that is irreversible already
    // (a single producer signs its commit after it has committed) is
    // written at once; one that is of another block, or for a block that
    // is not this chain's, is not.
    let id4 = psibase::block_id(s.header(4));
    s.chain()
        .set_block_data(&id4, confirm(5, &["a"], None))
        .unwrap();
    assert!(s.rows(DbId::BlockConfirm).is_empty());
    let mut other = id4;
    other[31] ^= 1;
    s.chain()
        .set_block_data(&other, confirm(4, &["a"], None))
        .unwrap();
    assert!(s.rows(DbId::BlockConfirm).is_empty());
    let of_the_head = psibase::block_id(s.header(8));
    s.chain()
        .set_block_data(&of_the_head, confirm(8, &["a"], None))
        .unwrap();
    assert!(
        s.rows(DbId::BlockConfirm).is_empty(),
        "the head is not irreversible"
    );
    s.chain()
        .set_block_data(&id4, confirm(4, &["a"], None))
        .unwrap();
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
    assert!(s
        .harness
        .node
        .chain
        .light_record(DbId::ProducerChange, 5)
        .unwrap()
        .is_none());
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
    assert_eq!(
        (first.start, first.commit, first.end, first.proofKind),
        (2, 2, 2, ProducerChangeRecord::END_SIGNATURE)
    );

    let record = s.change(5);
    assert_eq!((record.start, record.commit, record.end), (5, 6, 7));
    assert_eq!(record.proofKind, ProducerChangeRecord::BLOCK_CONFIRM);
    assert_eq!(
        record.proof,
        confirm(6, &["a", "b", "c"], Some(&["a", "b", "e"]))
    );
    assert_eq!(record.startHeader, light_header_bytes(s.header(5)));
    assert_eq!(record.commitHeader, light_header_bytes(s.header(6)));
    assert_eq!(record.endHeader, light_header_bytes(s.header(7)));
    assert_eq!(s.header(7).commitNum, 5);

    // The confirms: of every block a later block carried the confirm of.
    // (None of 2: its outgoing set has no producers. None of 5: no block
    // carried one.)
    let confirms = s.rows(DbId::BlockConfirm);
    assert_eq!(
        confirms.iter().map(|(num, _)| *num).collect::<Vec<_>>(),
        [3, 4, 6, 7, 8, 9, 10, 11]
    );
    for (num, bytes) in &confirms {
        let decoded: BlockConfirm = psio::from_pssz(bytes).unwrap();
        assert_eq!(decoded.blockNum, *num);
        // A block of the joint period is confirmed by both sets.
        assert_eq!(
            decoded.nextCommits.is_some(),
            (5..=7).contains(num),
            "block {num}"
        );
    }
    assert_eq!(confirms[2].1, record.proof);
    // The default: 30 days.
    assert_eq!(
        psinode_native::fork_db::DEFAULT_CONFIRM_RETENTION_SECS,
        2_592_000
    );
}

/// Confirms past the retention go, by block time; the confirm a producer
/// change record names stays.
#[test]
fn old_confirms_are_pruned_and_the_confirm_of_a_producer_change_is_kept() {
    // The blocks are a second apart; block 24 is the newest irreversible
    // block; five seconds are kept.
    let s = bft_chain(Some(Duration::from_secs(5)), 25);
    // (3 and 7: what the `finality` parts of the two changes rest on.)
    assert_eq!(
        s.keys(DbId::BlockConfirm),
        [3, 6, 7, 19, 20, 21, 22, 23, 24]
    );
    // (4, and 8 to 18)
    assert_eq!(s.harness.node.chain.confirms_pruned, 1 + 11);
    assert_eq!(s.change(2).finality.unwrap().blockNum, 3);
    assert_eq!(s.change(5).finality.unwrap().blockNum, 7);
    // The record still has its own copy, and it is the row that was kept.
    let record = s.change(5);
    assert_eq!(record.commit, 6);
    assert_eq!(s.rows(DbId::BlockConfirm)[1].1, record.proof);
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
    headers_of(source, &[2, 5, 6, 7])
}

fn headers_of(source: &Script, nums: &[u32]) -> Vec<SignedBlock> {
    nums.iter()
        .map(|num| {
            let stored = source
                .harness
                .node
                .chain
                .get_block_by_num(*num)
                .unwrap()
                .unwrap();
            SignedBlock {
                block: Block::header_only(stored.block.block.header.clone()),
                signature: stored.block.signature.clone(),
                auxConsensusData: stored.block.auxConsensusData.clone(),
            }
        })
        .collect()
}

/// A new node is given `headers` and then a snapshot whose state is of
/// block `head` of `source`'s chain. Returns the node, and how it ended.
fn join(
    source: &Script,
    headers: &[SignedBlock],
    head: u32,
) -> (tempfile::TempDir, ForkDb, Result<(), String>) {
    let (dir, chain, result) = join_with(source, headers, head, &[], None);
    (dir, chain, result.map(|_| ()))
}

/// One more part of a snapshot: the database's number, the part's two
/// bounds, and its rows.
type Part = (u32, Vec<u8>, Vec<u8>, Vec<(Vec<u8>, Vec<u8>)>);

/// What a new node holds when the headers and the parts of a snapshot
/// have come and nothing is applied yet: the loader, and the checksum and
/// the signatures the sender's last message would carry.
struct Received {
    loader: SnapshotLoader,
    hash: StateChecksum,
    signatures: Vec<StateSignature>,
    /// The block the snapshot is of.
    info: BlockInfo,
}

/// `join`, with `parts` after the parts of `service` and `native`, and
/// with `claimed` as the state checksum the producers signed (`None`: the
/// checksum of what was loaded). Returns the checksum that was given to
/// the loader.
fn join_with(
    source: &Script,
    headers: &[SignedBlock],
    head: u32,
    parts: &[Part],
    claimed: Option<&StateChecksum>,
) -> (tempfile::TempDir, ForkDb, Result<StateChecksum, String>) {
    join_with_rows(source, headers, head, &[], parts, claimed)
}

/// `join_with`, with `native` as more rows of the state's `native`
/// database, in the one part that has its status row.
fn join_with_rows(
    source: &Script,
    headers: &[SignedBlock],
    head: u32,
    native: &[(Vec<u8>, Vec<u8>)],
    parts: &[Part],
    claimed: Option<&StateChecksum>,
) -> (tempfile::TempDir, ForkDb, Result<StateChecksum, String>) {
    join_with_state(source, headers, head, in_office(), native, parts, claimed)
}

/// The consensus of the state's status row where a test names none.
fn in_office() -> JointConsensus {
    JointConsensus {
        current: consensus(true, &["a", "b", "c", "e"]),
        next: None,
    }
}

/// `join_with_rows`, with `joint` as the consensus of the state's status
/// row.
fn join_with_state(
    source: &Script,
    headers: &[SignedBlock],
    head: u32,
    joint: JointConsensus,
    native: &[(Vec<u8>, Vec<u8>)],
    parts: &[Part],
    claimed: Option<&StateChecksum>,
) -> (tempfile::TempDir, ForkDb, Result<StateChecksum, String>) {
    let (dir, mut chain, received) =
        receive_with_state(source, headers, head, joint, native, parts, claimed);
    let result = received.and_then(|received| {
        let applied = chain
            .apply_snapshot(received.loader, &received.hash, &received.signatures)
            .map_err(|e| e.to_string())?;
        assert_eq!(applied, Some(received.info.blockId));
        Ok(received.hash)
    });
    (dir, chain, result)
}

/// `join_with` up to where the snapshot is applied, and not that.
fn receive_with(
    source: &Script,
    headers: &[SignedBlock],
    head: u32,
    parts: &[Part],
    claimed: Option<&StateChecksum>,
) -> (tempfile::TempDir, ForkDb, Result<Received, String>) {
    receive_with_state(source, headers, head, in_office(), &[], parts, claimed)
}

/// `join_with_state` up to where the snapshot is applied, and not that.
fn receive_with_state(
    source: &Script,
    headers: &[SignedBlock],
    head: u32,
    joint: JointConsensus,
    native: &[(Vec<u8>, Vec<u8>)],
    parts: &[Part],
    claimed: Option<&StateChecksum>,
) -> (tempfile::TempDir, ForkDb, Result<Received, String>) {
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let chain = ForkDb::new(system_context.clone()).unwrap();
    let result = (|| -> Result<Received, String> {
        let mut validator = Box::new(chain.light_validate().map_err(|e| e.to_string())?);
        for header in headers {
            chain
                .push_light_header(
                    &mut validator,
                    header,
                    &psio::to_pssz(header),
                    &mut |c, s, i, b| psinode::snapshot::light_verify(c, s, i, b),
                )
                .map_err(|e| e.to_string())?;
        }
        // The state: a status row whose head is the snapshot's block.
        let info = BlockInfo::new(source.header(head).clone());
        let status = StatusRow {
            debug: None,
            chainId: psibase::block_id(source.header(2)),
            current: BlockHeader::default(),
            head: Some(info.clone()),
            consensus: joint,
        };
        let mut loader = chain.start_snapshot(validator, &info.blockId);
        let key = psio::to_key(&psibase::status_key());
        let value = psio::to_pssz(&status);
        chain
            .add_to_snapshot(
                &mut loader,
                DbId::Service as u32,
                Vec::new(),
                Vec::new(),
                std::iter::empty(),
            )
            .map_err(|e| e.to_string())?;
        chain
            .add_to_snapshot(
                &mut loader,
                DbId::Native as u32,
                Vec::new(),
                Vec::new(),
                [(key.as_slice(), value.as_slice())].into_iter().chain(
                    native
                        .iter()
                        .map(|(key, value)| (key.as_slice(), value.as_slice())),
                ),
            )
            .map_err(|e| e.to_string())?;
        for (db, low, high, rows) in parts {
            chain
                .add_to_snapshot(
                    &mut loader,
                    *db,
                    low.clone(),
                    high.clone(),
                    rows.iter()
                        .map(|(key, value)| (key.as_slice(), value.as_slice())),
                )
                .map_err(|e| e.to_string())?;
        }
        let hash = match claimed {
            Some(claimed) => claimed.clone(),
            // (What producers sign names the state delta of the block
            // too. The state here is not one a block left, so there is
            // no delta: the name is one the test makes up, and the node
            // takes the signed checksum's word for it.)
            None => build_state_checksum(&system_context, &loader.revision)
                .map_err(|e| e.to_string())?
                .with_head_delta(Some(psibase::StateDeltaRef {
                    id: [0xd1; 32].into(),
                    size: 1,
                })),
        };
        let signatures: Vec<StateSignature> = ["a", "e"]
            .iter()
            .map(|name| StateSignature {
                account: account(name),
                claim: Claim::default(),
                rawData: Vec::new(),
            })
            .collect();
        Ok(Received {
            loader,
            hash,
            signatures,
            info,
        })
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
    assert_eq!(
        read_light_header(&first[0].1).unwrap().blockId,
        chain.chain_id().unwrap()
    );

    // The producer changes. The first is the source's record byte for
    // byte. The second proves the same change by the confirm the sender
    // held for the end block: of block 7 itself, where the source, which
    // was sent block 7, recorded the confirm block 7 carried, of block 6.
    let changes = chain.light_records(DbId::ProducerChange).unwrap();
    assert_eq!(
        changes.iter().map(|(num, _)| *num).collect::<Vec<_>>(),
        [2, 5]
    );
    // (Without the `finality` part: the headers that come with a snapshot
    // end at the change.)
    let without_finality = |rows: Vec<(u32, Vec<u8>)>| -> Vec<(u32, Vec<u8>)> {
        rows.into_iter()
            .map(|(num, bytes)| {
                let mut record: ProducerChangeRecord = psio::from_pssz(&bytes).unwrap();
                record.finality = None;
                (num, psio::to_pssz(&record))
            })
            .collect()
    };
    let source_changes = without_finality(source.rows(DbId::ProducerChange));
    assert_ne!(source_changes, source.rows(DbId::ProducerChange));
    assert_eq!(changes[0], source_changes[0]);
    let record: ProducerChangeRecord = psio::from_pssz(&changes[1].1).unwrap();
    assert_eq!(record.finality, None);
    check_producer_change_shape(&record).unwrap();
    let theirs = source.change(5);
    assert_eq!((record.start, record.commit, record.end), (5, 7, 7));
    assert_eq!(record.startHeader, theirs.startHeader);
    assert_eq!(record.endHeader, theirs.endHeader);
    assert_eq!(record.commitHeader, record.endHeader);
    assert_eq!(record.proofKind, ProducerChangeRecord::BLOCK_CONFIRM);
    assert_eq!(
        record.proof,
        confirm(7, &["a", "b", "c"], Some(&["a", "b", "e"]))
    );
    // The confirm the record rests on is in blockConfirm.
    assert_eq!(
        chain.light_records(DbId::BlockConfirm).unwrap(),
        [(7, record.proof.clone())]
    );

    // With the end block as the source was sent it (the confirm of block
    // 6), the record is the source's, byte for byte.
    let mut as_sent = headers.clone();
    as_sent[3].auxConsensusData = source.blocks[7 - 2].auxConsensusData.clone();
    let (_dir, chain, result) = join(&source, &as_sent, 10);
    result.unwrap();
    assert_eq!(
        chain.light_records(DbId::ProducerChange).unwrap(),
        source_changes
    );
    assert_eq!(
        chain.light_records(DbId::BlockConfirm).unwrap(),
        [(6, theirs.proof.clone())]
    );

    // After a restart the records are there.
    drop(chain);
    let (system_context, _shared) = open(_dir.path(), OpenMode::ReadWrite);
    let chain = ForkDb::new(system_context).unwrap();
    assert_eq!(
        chain.light_records(DbId::ProducerChange).unwrap(),
        source_changes
    );
    assert_eq!(
        chain.light_records(DbId::FirstBlock).unwrap(),
        source.rows(DbId::FirstBlock)
    );
}

/// The rows of one database of the node's head state.
fn head_rows(chain: &ForkDb, db: DbId) -> Vec<(Vec<u8>, Vec<u8>)> {
    let state = chain.get_head_state();
    let database = Database::new(
        chain.system_context().shared_database.clone(),
        state.revision.clone().unwrap(),
    );
    let _session = database.start_read().unwrap();
    let mut rows = Vec::new();
    let mut from = Vec::new();
    while let Some(row) = database.kv_greater_equal_raw(db, &from, 0).unwrap() {
        from.clone_from(&row.key);
        from.push(0);
        rows.push((row.key, row.value));
    }
    rows
}

/// A node that joins from a snapshot through the loader a peer's parts go
/// through (`start_snapshot`, `add_to_snapshot`, `apply_snapshot`) takes
/// the `events` databases of index threads 1 to 3 with it: the parts are
/// written, the checksum the producers signed must be the checksum of
/// `service`, `native` and those rows, and the node's head state holds
/// them, also after a restart. A row that is not what was signed, a row
/// more, a database that was signed and did not come, half a database,
/// and a part of the history index (database 16) or of any other
/// database are refused, and the node is as it was.
///
/// (As everywhere in this file the producers have no key, so what is
/// tested is that the loader computes the checksum over the `events`
/// rows and compares it with the signed one, not a signature.)
#[test]
fn a_snapshot_through_the_loader_brings_the_events_databases() {
    let source = bft_chain(None, 12);
    let headers = headers_for_a_new_node(&source);
    let failed = psibase::FailedIndexEventRow {
        blockNum: 9,
        blockTime: source.header(9).time,
        eventNum: 3,
        service: account("idx"),
        emitter: account("emitter"),
        key: b"key".to_vec(),
        value: Some(b"value".to_vec()),
        gas: 77,
    };
    let rows = |db: DbId| -> Vec<(Vec<u8>, Vec<u8>)> {
        match db {
            DbId::Events1 => vec![(b"a".to_vec(), b"1".to_vec()), (b"b".to_vec(), Vec::new())],
            DbId::Events3 => vec![
                (psio::to_key(&failed.key()), psio::to_pssz(&failed)),
                (vec![0xff, 0x00], vec![7; 300]),
            ],
            _ => Vec::new(),
        }
    };
    let part = |db: DbId| -> Part { (db as u32, Vec::new(), Vec::new(), rows(db)) };
    // `events2` is empty: it has no part
    let parts = vec![part(DbId::Events1), part(DbId::Events3)];

    // Without the parts: the checksum has no member for them
    let (_dir, chain, plain) = join_with(&source, &headers, 10, &[], None);
    let plain = plain.unwrap();
    assert_eq!(plain.eventsRoots, None);
    assert!(head_rows(&chain, DbId::Events1).is_empty());
    drop(chain);

    // With them
    let (dir, chain, signed) = join_with(&source, &headers, 10, &parts, None);
    let signed = signed.unwrap();
    assert_eq!(chain.get_head().blockNum, 10);
    let roots = signed
        .eventsRoots
        .clone()
        .expect("the roots of the events databases");
    assert_ne!(roots.events1, roots.events2);
    assert_ne!(roots.events3, roots.events2);
    assert_eq!(
        (signed.serviceRoot, signed.nativeRoot),
        (plain.serviceRoot, plain.nativeRoot)
    );
    let check = |chain: &ForkDb| {
        for db in [DbId::Events1, DbId::Events2, DbId::Events3] {
            let mut expected = rows(db);
            expected.sort();
            assert_eq!(head_rows(chain, db), expected, "{db:?}");
        }
        let head = chain.get_head_state().revision.clone().unwrap();
        // (The roots are of the state; what names the state delta of the
        // head is what the node holds for its head, here and after a
        // restart.)
        let head_delta = chain
            .head_delta_of(chain.get_head_state().block_id())
            .unwrap();
        assert_eq!(
            build_state_checksum(chain.system_context(), &head)
                .unwrap()
                .with_head_delta(head_delta),
            signed
        );
    };
    check(&chain);
    drop(chain);
    let (system_context, _shared) = open(dir.path(), OpenMode::ReadWrite);
    let chain = ForkDb::new(system_context).unwrap();
    assert_eq!(chain.get_head().blockNum, 10);
    check(&chain);
    drop(chain);

    // What is refused. Each time the node stays at the start
    let refused = |parts: &[Part], claimed: Option<&StateChecksum>, message: &str| {
        let (_dir, chain, result) = join_with(&source, &headers, 10, parts, claimed);
        let error = result.expect_err(message);
        assert!(error.contains(message), "{error} (expected: {message})");
        assert_eq!(chain.get_head().blockNum, 1, "{message}");
        assert!(head_rows(&chain, DbId::Events1).is_empty());
        assert!(head_rows(&chain, DbId::Events3).is_empty());
    };
    // A row whose value is not the signed one
    let mut changed = parts.clone();
    changed[1].3[1].1[0] ^= 1;
    refused(&changed, Some(&signed), "State checksum does not match");
    // A row more than was signed
    let mut more = parts.clone();
    more[0].3.push((b"c".to_vec(), b"3".to_vec()));
    refused(&more, Some(&signed), "State checksum does not match");
    // A row less
    let mut less = parts.clone();
    less[0].3.pop();
    refused(&less, Some(&signed), "State checksum does not match");
    // A database that was signed and did not come
    refused(&parts[..1], Some(&signed), "State checksum does not match");
    refused(&[], Some(&signed), "State checksum does not match");
    // Rows in a database the signed checksum has as empty
    let mut other = parts.clone();
    other.push((
        DbId::Events2 as u32,
        Vec::new(),
        Vec::new(),
        vec![(b"x".to_vec(), b"y".to_vec())],
    ));
    refused(&other, Some(&signed), "State checksum does not match");
    // Rows that were signed by nobody: the plain checksum
    refused(&parts, Some(&plain), "State checksum does not match");
    // Half a database
    let mut half = parts.clone();
    half[0].2 = b"b".to_vec();
    half[0].3.pop();
    refused(&half, None, "Incomplete snapshot");
    // The same part twice
    let mut twice = parts.clone();
    twice.push(part(DbId::Events1));
    refused(&twice, None, "Snapshot parts overlap");
    // The history index, and a database that is not chain state
    for db in [16u32, 20, DbId::Subjective as u32, DbId::BlockLog as u32] {
        let mut wrong = parts.clone();
        wrong.push((
            db,
            Vec::new(),
            Vec::new(),
            vec![(b"x".to_vec(), b"y".to_vec())],
        ));
        refused(&wrong, None, "Wrong database in snapshot");
    }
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
    refused(
        "no quorum of the new set",
        changed,
        "Not enough confirmations",
    );
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(7, &["a", "b"], Some(&["a", "b", "e"])));
    refused(
        "no quorum of the old set",
        changed,
        "Not enough confirmations",
    );
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(7, &["a", "b", "c"], None));
    refused("no commits of the new set", changed, "nextCommits required");
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(7, &["a", "b", "x"], Some(&["a", "b", "e"])));
    refused(
        "a signer that is no producer",
        changed,
        "Not a valid producer",
    );
    let mut changed = headers.clone();
    changed[3].auxConsensusData = Some(confirm(4, &["a", "b", "c"], Some(&["a", "b", "e"])));
    // (a block before the change is also below the header's `commitNum`,
    // and the range is looked at first)
    refused(
        "a confirm of a block before the change",
        changed,
        "blockNum out of range",
    );
    let mut changed = headers.clone();
    changed[3].auxConsensusData = None;
    refused("no confirm", changed, "Consensus data missing");

    // A header without the root of the deployment tree is not a header
    // of any chain, wherever in the run it stands.
    let mut changed = headers.clone();
    changed[1].block.header.deploymentRoot = None;
    refused(
        "a header without the deployment root",
        changed,
        "the header has no deploymentRoot",
    );

    // A header of the change that names another set than the chain's.
    let mut changed = headers.clone();
    changed[1].block.header.newConsensus = Some(consensus(true, &["a", "b", "c", "x"]));
    refused("another new set", changed, "consensus state does not match");

    // The first block: its header passes the light check (nothing signs
    // it), and it is not the block the chain id names.
    let mut changed = headers.clone();
    changed[0].block.header.time = psibase::BlockTime::from_ticks(1);
    refused(
        "another first block",
        changed,
        "not the first block of the chain",
    );

    // A snapshot that comes without the first block leaves a new node
    // without it: refused.
    let (_dir, chain, result) = join(&source, &[], 10);
    assert!(result.is_err());
    nothing_recorded(&chain);
}

#[test]
fn a_snapshot_cannot_invent_a_deployment_root_or_come_without_one() {
    let mut source = bft_chain(None, 12);
    let headers = headers_for_a_new_node(&source);
    // The fixture signs the supplied state's checksum and uses its new
    // header ID. A valid checksum alone cannot establish these invariants:
    // the head names a root the state's tree does not have, or none.
    for (root, why) in [
        (Some([8; 32]), "deployment directory disagrees"),
        (None, "the header has no deploymentRoot"),
    ] {
        source.blocks[10 - 2].block.header.deploymentRoot = root.map(Into::into);
        let (_dir, chain, result) = join(&source, &headers, 10);
        let error = result.unwrap_err();
        assert!(error.contains(why), "{error}");
        nothing_recorded(&chain);
    }
}

/// A SNAPSHOT WHOSE STATE IS NOT THE STATE OF ITS HEAD IS REFUSED FOR
/// THAT, FIRST, AND AS WHAT A PEER SENT. The head of the state that came
/// names a root the state's tree does not have, and the one signature
/// that came with it is of an account that is no producer.
///
/// - The time of the head is what the rows say, whatever else is wrong
///   with them: a snapshot dated ahead is refused as dated ahead.
/// - The snapshot is refused for its head, not for its signature: the
///   node checks no signature and hashes no state for a snapshot that one
///   row refuses.
/// - It is a refusal of what a peer sent: not the store's failure, and
///   nothing a node stops on.
#[test]
fn a_snapshot_whose_state_fails_the_head_check_is_refused_for_that_first() {
    let mut source = bft_chain(None, 12);
    let headers = headers_for_a_new_node(&source);
    let time = source.header(10).time;
    source.blocks[10 - 2].block.header.deploymentRoot = Some([8; 32].into());
    let (_dir, mut chain, received) = receive_with(&source, &headers, 10, &[], None);
    let received = received.unwrap();
    assert_eq!(chain.snapshot_head_time(&received.loader), Some(time));

    let no_producer = [StateSignature {
        account: account("x"),
        claim: Claim::default(),
        rawData: Vec::new(),
    }];
    let result = chain.apply_snapshot(received.loader, &received.hash, &no_producer);
    let Err(ForkError::Other(error)) = result else {
        panic!("the snapshot was taken: {result:?}");
    };
    assert!(
        error.to_string().contains("deployment directory disagrees"),
        "{error}"
    );
    assert!(
        matches!(error, psinode_native::Error::Other(_)),
        "{error:?}"
    );
    assert_eq!(chain.store_failed(), None);
    nothing_recorded(&chain);
}

/// The `finality` part of a producer change record: the first confirm the
/// node holds of a block at or after the end of the change.
#[test]
fn the_first_confirm_at_or_after_the_end_is_added_to_the_record() {
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    // The end block itself (7) is confirmed, by both sets: block 8 carried
    // the confirm. No headers are needed.
    let s = bft_chain(None, 12);
    let record = s.change(5);
    assert_eq!(
        record.finality,
        Some(ProducerChangeFinality {
            blockNum: 7,
            headers: Vec::new(),
            confirm: confirm(7, &old, Some(&new)),
        })
    );
    assert_eq!(s.harness.node.chain.producer_change_finalities_recorded, 2);
    // The chain's first change, out of the set with no producers, ends at
    // block 2, which nobody confirms: the first confirm is of block 3, by
    // the new set alone, and the header of block 3 leads to it.
    let first = s.change(2);
    assert_eq!(
        first.finality,
        Some(ProducerChangeFinality {
            blockNum: 3,
            headers: vec![light_header_bytes(s.header(3))],
            confirm: confirm(3, &old, None),
        })
    );
    // A later confirm changes nothing: the part is written once.
    assert_eq!(s.keys(DbId::ProducerChange), [2, 5]);

    // The end block is never confirmed itself: block 8 carries nothing
    // and block 9 carries the confirm of block 8, by the new set alone.
    let mut s = bft_chain_to_the_end(Some(Duration::from_secs(5)));
    assert_eq!(s.chain().commit_index(), 6);
    assert!(s
        .harness
        .node
        .chain
        .light_record(DbId::ProducerChange, 5)
        .unwrap()
        .is_none());
    s.block(commit(6));
    assert_eq!(s.chain().commit_index(), 6);
    s.block(Next {
        aux: Some(confirm(8, &new, None)),
        ..commit(8)
    });
    assert_eq!(s.chain().commit_index(), 8);
    let record = s.change(5);
    assert_eq!((record.start, record.commit, record.end), (5, 6, 7));
    let finality = record.finality.clone().unwrap();
    assert_eq!(finality.blockNum, 8);
    assert_eq!(finality.headers, [light_header_bytes(s.header(8))]);
    assert_eq!(finality.confirm, confirm(8, &new, None));
    // The header leads from the end block to the confirmed block.
    let end = read_light_header(&record.endHeader).unwrap();
    let confirmed = read_light_header(&finality.headers[0]).unwrap();
    assert_eq!(confirmed.header.previous, end.blockId);
    assert_eq!(confirmed.blockId, psibase::block_id(s.header(8)));
    // The confirm is kept when the others of its age go.
    for num in 10..=25 {
        s.block(Next {
            aux: Some(confirm(num - 1, &new, None)),
            ..commit(num - 1)
        });
    }
    assert_eq!(
        s.keys(DbId::BlockConfirm),
        [3, 6, 8, 19, 20, 21, 22, 23, 24]
    );
    assert_eq!(s.change(5), record);
    s.no_errors();
}

/// The chain of [`bft_chain`] up to block 7, the end of the change.
fn bft_chain_to_the_end(retention: Option<Duration>) -> Script {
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
    s.block(Next {
        aux: Some(confirm(4, &old, None)),
        new_consensus: Some(consensus(true, &["a", "b", "c", "e"])),
        ..commit(4)
    });
    s.block(commit(4));
    s.block(Next {
        aux: Some(confirm(6, &old, Some(&new))),
        ..commit(5)
    });
    s
}

/// A confirm that does not hold a quorum does not become the `finality`
/// part, and a part that is not what it says is refused by the check a
/// reader can make.
#[test]
fn a_confirm_without_a_quorum_is_not_the_finality_of_a_change() {
    let new = ["a", "b", "e"];
    let mut s = bft_chain_to_the_end(None);
    s.block(commit(6));
    s.block(commit(6));
    assert_eq!(s.chain().commit_index(), 6);
    // What the node holds for block 8 is not a quorum's. (The consensus
    // code stores only what it has verified; this is put there.)
    let id8 = psibase::block_id(s.header(8));
    s.chain()
        .set_block_data(&id8, confirm(8, &["a", "b"], None))
        .unwrap();
    // Block 10 carries the confirm of block 9: 7, 8 and 9 are irreversible.
    s.block(Next {
        aux: Some(confirm(9, &new, None)),
        ..commit(9)
    });
    assert_eq!(s.chain().commit_index(), 9);
    let chain = &s.harness.node.chain;
    // The row did not pass the check a stored row is held to when its
    // block becomes irreversible, and was removed before any record was
    // made from it (until that check there was, the record was tried
    // with it and failed: "Not enough confirmations").
    assert_eq!(chain.block_data_removed, 1);
    assert_eq!(chain.get_block_data(&id8).unwrap(), None);
    assert_eq!(chain.light_record(DbId::BlockConfirm, 8).unwrap(), None);
    assert_eq!(
        chain.light_record_errors, 0,
        "{:?}",
        chain.last_light_record_error
    );
    // The record got the next confirm that passed: of block 9.
    let record = s.change(5);
    let finality = record.finality.clone().unwrap();
    assert_eq!(finality.blockNum, 9);
    assert_eq!(
        finality.headers,
        [
            light_header_bytes(s.header(8)),
            light_header_bytes(s.header(9))
        ]
    );
    assert_eq!(finality.confirm, confirm(9, &new, None));

    // The check of the node on a confirm, as it is run before the part
    // is written.
    let state = chain
        .get_state(&psibase::block_id(s.header(9)))
        .cloned()
        .unwrap();
    let verify = |bytes: Vec<u8>| {
        psinode::snapshot::verify_block_confirm(chain, &state, &bytes).map_err(|e| e.to_string())
    };
    verify(confirm(9, &new, None)).unwrap();
    assert!(verify(confirm(9, &["a", "b"], None))
        .unwrap_err()
        .contains("Not enough confirmations"));
    assert!(verify(confirm(9, &["a", "b", "x"], None))
        .unwrap_err()
        .contains("Not a valid producer"));
    assert!(verify(confirm(8, &new, None))
        .unwrap_err()
        .contains("another block"));
    assert!(verify(confirm(9, &new, Some(&new)))
        .unwrap_err()
        .contains("Unexpected nextCommits"));

    // What a reader checks without knowing any producer.
    let refused = |change: &dyn Fn(&mut ProducerChangeFinality), why: &str| {
        let mut changed = record.clone();
        change(changed.finality.as_mut().unwrap());
        let error = check_producer_change_shape(&changed)
            .unwrap_err()
            .to_string();
        assert!(error.contains(why), "{error}");
    };
    refused(&|f| f.headers.swap(0, 1), "not a chain from its end");
    refused(
        &|f| {
            f.headers.remove(0);
        },
        "does not hold the headers",
    );
    refused(&|f| f.blockNum = 8, "does not hold the headers");
    refused(
        &|f| f.confirm = confirm(8, &new, None),
        "is not of its block",
    );
    refused(
        &|f| {
            let mut header = read_light_header(&f.headers[0]).unwrap().header;
            header.time = psibase::BlockTime::from_ticks(1);
            f.headers[0] = light_header_bytes(&header);
        },
        "not a chain from its end",
    );
    refused(&|f| f.blockNum = 6, "does not hold the headers");
}

// ---- A pending change of the producers that is replaced ----
//
// While a change is pending, a change of a verify service's code or of the
// proof wasm configuration announces the consensus again, with the new
// services, and starts the joint period again at that block
// (`block_context.rs`, `update_auth_services`). The two tests below show
// what the node does with such a chain today. They fix nothing.

/// `consensus` with other limits for proofs, which a block could have
/// written: those of a table with no row, with this many execution
/// memories. (A header that changes the limits is held to that:
/// `header_validation::check_announced_limits`. The scripted chains
/// themselves announce none, as the consensus a chain starts with.)
fn with_wasm_config(mut consensus: Consensus, memories: u32) -> Consensus {
    consensus.wasmConfig = psibase::BlockHeaderWasmConfig {
        numExecutionMemories: memories,
        vmOptions: psibase::WasmConfigRow::default().vmOptions,
    };
    consensus
}

/// A verify service a header announces and the code the header carries
/// for it. A header carries code as it is stored, one Brotli stream
/// (doc/consensus/claims.md, section 5): `module` is put in a stream, and
/// the service's hash is the hash of that stream.
fn verify_service(
    name: &str,
    module: &[u8],
) -> (psibase::BlockHeaderAuthAccount, psibase::BlockHeaderCode) {
    let code = psibase::code_not_compressed(module);
    (
        psibase::BlockHeaderAuthAccount {
            codeNum: account(name),
            codeHash: psibase::sha256(&code),
            vmType: 0,
            vmVersion: 0,
        },
        psibase::BlockHeaderCode {
            vmType: 0,
            vmVersion: 0,
            code,
        },
    )
}

/// header-v2.md, L6, for a node that follows the chain block by block: a
/// header that announces a change while one is pending is refused,
/// whatever it announces.
#[test]
fn a_node_that_follows_refuses_a_second_announcement_while_a_change_is_pending() {
    use psinode_native::header_validation::CHANGE_PENDING;
    // The BFT chain of the other tests: block 5 announces {a, b, c, e}.
    // `second`: what block 6 announces.
    let bft = |second: Consensus| -> Result<(), String> {
        let old = ["a", "b", "c"];
        let new = ["a", "b", "e"];
        let mut s = Script::new();
        s.chain().set_confirm_retention(None);
        s.block(Next {
            new_consensus: Some(consensus(true, &["a", "b", "c", "d"])),
            ..commit(2)
        });
        s.block(commit(2));
        s.block(Next {
            aux: Some(confirm(3, &old, None)),
            ..commit(3)
        });
        s.block(Next {
            aux: Some(confirm(4, &old, None)),
            new_consensus: Some(consensus(true, &["a", "b", "c", "e"])),
            ..commit(4)
        });
        s.try_block(Next {
            aux: Some(confirm(5, &old, Some(&new))),
            new_consensus: Some(second),
            ..commit(5)
        })
        .map(|_| ())
    };
    // the same again; other producers; what it changes from
    for second in [
        consensus(true, &["a", "b", "c", "e"]),
        consensus(true, &["a", "b", "c", "f"]),
        consensus(true, &["a", "b", "c", "d"]),
    ] {
        let error = bft(second).expect_err("a second announcement");
        assert!(error.contains(CHANGE_PENDING), "{error}");
    }

    // A CFT chain of one producer; block 4 announces the verify service x
    // and carries its code; block 5, which commits 3, announces again.
    let (x, x_code) = verify_service("verify-x", b"code of x");
    let (y, y_code) = verify_service("verify-y", b"code of y");
    let with_services = |services: &[&psibase::BlockHeaderAuthAccount]| {
        let mut consensus = consensus(false, &["a"]);
        consensus.services = services.iter().map(|s| (*s).clone()).collect();
        consensus.services.sort_by_key(|s| s.codeNum);
        consensus
    };
    let cft = |second: Consensus, code: Vec<psibase::BlockHeaderCode>| -> Result<(), String> {
        let mut s = Script::new();
        s.block(Next {
            new_consensus: Some(consensus(false, &["a"])),
            ..commit(2)
        });
        s.block(commit(2));
        s.block(Next {
            new_consensus: Some(with_services(&[&x])),
            auth_code: Some(vec![x_code.clone()]),
            ..commit(3)
        });
        s.try_block(Next {
            new_consensus: Some(second),
            auth_code: Some(code),
            ..commit(3)
        })
        .map(|_| ())
    };
    for (second, code) in [
        (with_services(&[&x, &y]), vec![y_code.clone()]),
        (
            with_services(&[&x, &y]),
            vec![x_code.clone(), y_code.clone()],
        ),
        (with_wasm_config(with_services(&[&x]), 7), Vec::new()),
        (with_services(&[]), Vec::new()),
    ] {
        let error = cft(second, code).expect_err("a second announcement");
        assert!(error.contains(CHANGE_PENDING), "{error}");
    }
}

/// The same for a node that joins from a snapshot: the headers of a chain
/// whose block 5 changes the producers, with a header inside the change
/// made to announce again.
#[test]
fn a_node_that_joins_refuses_a_second_announcement_while_a_change_is_pending() {
    let source = bft_chain(None, 10);
    let mut headers = headers_for_a_new_node(&source);
    assert_eq!(headers[2].block.header.blockNum, 6);
    headers[2].block.header.newConsensus = headers[1].block.header.newConsensus.clone();
    let (_dir, chain, result) = join(&source, &headers, 9);
    let error = result.expect_err("a second announcement");
    assert!(
        error.contains(psinode_native::header_validation::CHANGE_PENDING),
        "{error}"
    );
    nothing_recorded(&chain);
}

/// Two changes one after the other, as a chain has them when the second
/// waited for the first to end (header-v2.md, L5): the BFT chain of the
/// other tests, whose change of the producers ends with block 7, and then
/// block 10 announces the verify service x and block 11 ends that. A node
/// that joins from a snapshot is given the headers of both and takes
/// them.
#[test]
fn a_joiner_takes_a_change_announced_after_the_end_of_another() {
    let (x, x_code) = verify_service("verify-x", b"code of x");
    let new = ["a", "b", "e"];
    let mut with_x = consensus(true, &["a", "b", "c", "e"]);
    with_x.services = vec![x];
    let mut source = bft_chain(None, 9);
    source.block(Next {
        aux: Some(confirm(9, &new, None)),
        new_consensus: Some(with_x),
        auth_code: Some(vec![x_code]),
        ..commit(9)
    });
    // (under both consensuses, which have the same producers, until the
    // block after the one whose commitNum reaches 10)
    for num in 11..=12 {
        source.block(Next {
            aux: Some(confirm(num - 1, &new, Some(&new))),
            ..commit(num - 1)
        });
    }
    for num in 13..=15 {
        source.block(Next {
            aux: Some(confirm(num - 1, &new, None)),
            ..commit(num - 1)
        });
    }
    source.no_errors();
    assert_eq!(source.keys(DbId::ProducerChange), [2, 5, 10]);
    let record = source.change(10);
    let (_dir, chain, result) = join(
        &source,
        &headers_of(
            &source,
            &[2, 5, 6, 7, record.start, record.commit, record.end],
        ),
        14,
    );
    result.unwrap();
    let changes = chain.light_records(DbId::ProducerChange).unwrap();
    assert_eq!(
        changes.iter().map(|(num, _)| *num).collect::<Vec<_>>(),
        [2, 5, 10]
    );
    let joined: ProducerChangeRecord = psio::from_pssz(&changes[2].1).unwrap();
    assert_eq!((joined.start, joined.end), (record.start, record.end));
    assert_eq!(joined.startHeader, record.startHeader);
    assert_eq!(joined.endHeader, record.endHeader);
}

/// The consensus with each producer's claim under `code`: a key of the
/// code of this hash.
fn keyed(mut consensus: Consensus, code: &psibase::Checksum256) -> Consensus {
    let producers = match &mut consensus.data {
        ConsensusData::BftConsensus(c) => &mut c.producers,
        ConsensusData::CftConsensus(c) => &mut c.producers,
    };
    for producer in producers {
        producer.auth = Claim {
            verifier: *code,
            rawData: producer.name.to_string().into_bytes().into(),
        };
    }
    consensus
}

/// header-v2.md, L5, for a node that follows the chain block by block: a
/// header that changes the producers and the verify services is refused,
/// and one whose claims name code that is no verify service's of it; a
/// header that changes one side is taken.
#[test]
fn a_node_that_follows_takes_a_header_that_changes_one_thing() {
    let (x, x_code) = verify_service("verify-x", b"code of x");
    let (y, y_code) = verify_service("verify-y", b"code of y");
    let with_services = |mut consensus: Consensus,
                         services: &[&psibase::BlockHeaderAuthAccount]| {
        consensus.services = services.iter().map(|s| (*s).clone()).collect();
        consensus.services.sort_by_key(|s| s.codeNum);
        consensus
    };
    // A CFT chain of one producer with the verify service x (announced by
    // block 3, in force from block 5). `change`: what block 5 announces.
    let run =
        |change: Consensus, code: Option<Vec<psibase::BlockHeaderCode>>| -> Result<(), String> {
            let mut s = Script::new();
            // (the first change of a chain sets both sides)
            s.block(Next {
                new_consensus: Some(consensus(false, &["a"])),
                ..commit(2)
            });
            s.block(Next {
                new_consensus: Some(with_services(consensus(false, &["a"]), &[&x])),
                auth_code: Some(vec![x_code.clone()]),
                ..commit(2)
            });
            s.block(commit(3));
            s.try_block(Next {
                new_consensus: Some(change),
                auth_code: code,
                ..commit(4)
            })
            .map(|_| ())
        };
    let one = || consensus(false, &["a"]);
    let three = || consensus(false, &["a", "b", "c"]);
    // the verify services alone
    run(with_services(one(), &[&x, &y]), Some(vec![y_code.clone()])).unwrap();
    run(
        with_wasm_config(with_services(one(), &[&x]), 7),
        Some(Vec::new()),
    )
    .unwrap();
    // the producers alone, with claims under the service that is there
    run(with_services(three(), &[&x]), None).unwrap();
    run(keyed(with_services(three(), &[&x]), &x.codeHash), None).unwrap();
    // both
    let error = run(
        with_services(three(), &[&x, &y]),
        Some(vec![y_code.clone()]),
    )
    .expect_err("both");
    assert!(
        error.contains(psinode_native::header_validation::CHANGES_BOTH),
        "{error}"
    );
    let error = run(
        keyed(with_services(one(), &[&x, &y]), &y.codeHash),
        Some(vec![y_code.clone()]),
    )
    .expect_err("both");
    assert!(
        error.contains(psinode_native::header_validation::CHANGES_BOTH),
        "{error}"
    );
    // the producers, with claims under code that is not there
    let error =
        run(keyed(with_services(three(), &[&x]), &y.codeHash), None).expect_err("a claim under y");
    assert!(
        error.contains(psinode_native::header_validation::CLAIM_WITHOUT_SERVICE),
        "{error}"
    );
}

/// The same for a node that joins from a snapshot (the light validator):
/// the headers of a chain whose block 5 changes the producers, with that
/// header as the chain has it, and changed to announce more.
#[test]
fn a_node_that_joins_takes_a_header_that_changes_one_thing() {
    let source = bft_chain(None, 10);
    let (_dir, _chain, result) = join(&source, &headers_for_a_new_node(&source), 9);
    result.unwrap();
    let changed = |change: &dyn Fn(&mut Consensus)| {
        let mut headers = headers_for_a_new_node(&source);
        change(
            headers[1]
                .block
                .header
                .newConsensus
                .as_mut()
                .expect("block 5 announces"),
        );
        let (_dir, chain, result) = join(&source, &headers, 9);
        let error = result.expect_err("the header is not the chain's");
        nothing_recorded(&chain);
        error
    };
    let error = changed(&|consensus| consensus.wasmConfig.numExecutionMemories = 7);
    assert!(
        error.contains(psinode_native::header_validation::CHANGES_BOTH),
        "{error}"
    );
    // (claims under code the consensus does not list)
    let error = changed(&|consensus| *consensus = keyed(consensus.clone(), &[7; 32].into()));
    assert!(
        error.contains(psinode_native::header_validation::CLAIM_WITHOUT_SERVICE),
        "{error}"
    );
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The worked examples of `LIGHT-RECORDS.md`, byte for byte.
#[test]
fn the_worked_examples_of_the_write_up() {
    // The write-up's `a` and `b` are the accounts of those names (their
    // numbers are its bytes), not the roles of a script.
    let named = |name: &str| -> AccountNumber { name.parse().unwrap() };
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
                producer: named(name),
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
            "0c000000",
            "06000000",
            "0c000000",
            "36000000",
            "08000000",
            "19000000",
            "0c000000",
            "0000000000000003",
            "0c000000",
            "a1",
            "0c000000",
            "000000000000c059",
            "0c000000",
            "b1",
            "01",
            "04000000",
            "0c000000",
            "0000000000000003",
            "0c000000",
            "a2a3",
        )
    );

    // The header of a first block and its record. (A first block has no
    // `previousDelta`; like every block it has the root of the deployment
    // tree, which is the header's last member, so the fixed part has the
    // places of all five optional members.)
    let header = BlockHeader {
        previous: Checksum256::default(),
        blockNum: 2,
        time: psibase::BlockTime::from_ticks(1),
        producer: named("a"),
        term: 0,
        commitNum: 2,
        consensusState: [0x11; 32].into(),
        trxHash: [0x22; 32].into(),
        eventMerkleRoot: [0x33; 32].into(),
        newConsensus: None,
        authCode: None,
        previousDelta: None,
        deltaSet: None,
        deploymentRoot: Some([0x44; 32].into()),
    };
    let header_bytes = light_header_bytes(&header);
    assert_eq!(
        hex(&header_bytes),
        format!(
            "ac000000{}020000000100000000000000000000030000000002000000{}{}{}{}{}{}",
            "00".repeat(32),
            "11".repeat(32),
            "22".repeat(32),
            "33".repeat(32),
            // the places: newConsensus, authCode, previousDelta, deltaSet,
            // deploymentRoot
            "ac000000ac000000ad000000ad000000ad000000",
            // the one byte of an absent authCode that is not at the end
            "00",
            "44".repeat(32)
        )
    );
    assert_eq!(
        hex(&psibase::sha256(&header_bytes)[..]),
        "d2fd9259951cb87d6ea6487b345c829fd82abc1a0782655b0458a17c47ae5e98"
    );
    assert_eq!(
        hex(&psibase::block_id(&header)[..]),
        "00000002951cb87d6ea6487b345c829fd82abc1a0782655b0458a17c47ae5e98"
    );
    // A header that announces a consensus has the same fixed part: the
    // place of `newConsensus` is there in every header.
    let mut announcing = header.clone();
    announcing.newConsensus = Some(consensus(true, &["a"]));
    assert_eq!(&light_header_bytes(&announcing)[..4], [0xac, 0, 0, 0]);
    let mut with_code = header.clone();
    with_code.authCode = Some(vec![psibase::BlockHeaderCode {
        vmType: 0,
        vmVersion: 1,
        code: vec![1, 2, 3],
    }]);
    assert_eq!(light_header_bytes(&with_code), header_bytes);
    // (the sizes the write-up gives)
    assert_eq!(header_bytes.len(), 209);
    assert_eq!(psibase::block_id(&with_code), psibase::block_id(&header));
    let mut id = psibase::sha256(&header_bytes);
    id[..4].copy_from_slice(&2u32.to_be_bytes());
    assert_eq!(id, psibase::block_id(&header));

    // The combined header (doc/consensus/header-v2.md): a record's header
    // keeps `previousDelta`, and is the bytes the id is the hash of, for
    // every case of doc/consensus/vectors/block-header-v2.json.
    let vectors: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../doc/consensus/vectors/block-header-v2.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let unhex = |text: &str| -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    };
    // The cases with the root of the deployment tree are headers a record
    // can hold. The seven without it are the codec's cases and no
    // record's: the bytes a record would hold are the bytes hashed, as the
    // file says, and a header without the root is refused where a
    // record's header is read, so no id is read from one here. (That the
    // id of each of the seven is the file's is held where the codec is,
    // psinode-net `tests/block_header_v2.rs`,
    // `headers_and_their_ids_are_as_the_vectors_say`.)
    //
    // Each of the seven WITH a root put on is a header a record can hold,
    // and is read back from a record's bytes member for member, with the
    // id of the header it was made from: `previousDelta` is kept in the
    // four that have one, `newConsensus` in the three that have one, and
    // `authCode`, which no record holds, is absent.
    let mut with_delta = 0;
    let mut without_root = 0;
    let mut delta_kept = 0;
    let mut consensus_kept = 0;
    for case in vectors["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let header: BlockHeader =
            psio::from_pssz(&unhex(case["header"].as_str().unwrap())).unwrap();
        assert_eq!(header.deploymentRoot, None, "{name}");
        let held = light_header_bytes(&header);
        assert_eq!(hex(&held), case["hashed"].as_str().unwrap(), "{name}");
        let refusal = psinode_native::fork_db::read_light_header(&held)
            .expect_err("a header without the root was read as a record's");
        assert!(
            refusal
                .to_string()
                .contains("the header has no deploymentRoot"),
            "{name}: {refusal}"
        );
        without_root += 1;

        let mut rooted = header.clone();
        rooted.deploymentRoot = Some([0x44; 32].into());
        let read =
            psinode_native::fork_db::read_light_header(&light_header_bytes(&rooted)).unwrap();
        assert_eq!(read.blockId, psibase::block_id(&rooted), "{name}");
        assert_ne!(read.blockId, psibase::block_id(&header), "{name}");
        let mut without_code = rooted.clone();
        without_code.authCode = None;
        assert_eq!(read.header, without_code, "{name}");
        delta_kept += usize::from(read.header.previousDelta.is_some());
        consensus_kept += usize::from(read.header.newConsensus.is_some());
    }
    assert_eq!(without_root, 7);
    assert_eq!((delta_kept, consensus_kept), (4, 3));
    let mut with_root = 0;
    for case in vectors["deploymentCases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let header: BlockHeader =
            psio::from_pssz(&unhex(case["header"].as_str().unwrap())).unwrap();
        let held = light_header_bytes(&header);
        assert_eq!(hex(&held), case["hashed"].as_str().unwrap(), "{name}");
        let read = psinode_native::fork_db::read_light_header(&held).unwrap();
        assert_eq!(
            hex(&read.blockId[..]),
            case["id"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(read.header.previousDelta, header.previousDelta, "{name}");
        assert_eq!(read.header.deltaSet, header.deltaSet, "{name}");
        assert_eq!(read.header.deploymentRoot, header.deploymentRoot, "{name}");
        with_root += usize::from(read.header.deploymentRoot.is_some());
        with_delta += usize::from(read.header.previousDelta.is_some());
    }
    assert_eq!(with_delta, 2);
    assert_eq!(with_root, 4);

    let record = ProducerChangeRecord {
        start: 5,
        commit: 6,
        end: 7,
        startHeader: vec![0x05; 3],
        commitHeader: vec![0x06; 2],
        endHeader: vec![0x07; 1],
        proofKind: ProducerChangeRecord::BLOCK_CONFIRM,
        proof: vec![0xcc; 4],
        finality: None,
    };
    assert_eq!(
        hex(&psio::to_pssz(&record)),
        concat!(
            "1d000000", "05000000", "06000000", "07000000", "1d000000", "20000000", "22000000",
            "01", "23000000", "050505", "0606", "07", "cccccccc",
        )
    );
    assert_eq!(
        psio::from_pssz::<ProducerChangeRecord>(&psio::to_pssz(&record)).unwrap(),
        record
    );
    // The same record with the optional `finality` part.
    let with_finality = ProducerChangeRecord {
        finality: Some(ProducerChangeFinality {
            blockNum: 9,
            headers: vec![vec![0x08; 2], vec![0x09; 1]],
            confirm: vec![0xdd; 3],
        }),
        ..record.clone()
    };
    // The fixed part is four bytes longer (the offset of the new part),
    // so the four offsets before it are each four more than without it.
    assert_eq!(
        hex(&psio::to_pssz(&with_finality)),
        concat!(
            "21000000", "05000000", "06000000", "07000000", "21000000", "24000000", "26000000",
            "01", "27000000", "2b000000", "050505", "0606", "07", "cccccccc",
            // ProducerChangeFinality
            "0c000000", "09000000", "0c000000", "17000000",
            // headers: two offsets from the start of the list, the bytes
            "08000000", "0a000000", "0808", "09", "dddddd",
        )
    );
    assert_eq!(
        psio::from_pssz::<ProducerChangeRecord>(&psio::to_pssz(&with_finality)).unwrap(),
        with_finality
    );
    // What a commit is a signature of: the type byte 39, then the message.
    let signed = psinode_net::commit_signed_bytes(
        &psibase::block_id(&header),
        named("a"),
        &Claim::default(),
    );
    assert_eq!(signed[0], 0x27);
    assert_eq!(
        &psibase::BlockSignatureInfo::new(&[0x55; 32].into()).data[..5],
        [0x00, 0xce, 0xa8, 0x42, 0x55]
    );
}

// ---- the proof of an attested delta set (delta-set-attestation.md, L1 and section 10) ----

fn reveal_record(s: &Script, num: u32) -> psibase::DeltaRevealRecord {
    let bytes = s
        .harness
        .node
        .chain
        .light_record(DbId::DeltaReveal, num)
        .unwrap()
        .expect("the record of the revealing block");
    psio::from_pssz(&bytes).unwrap()
}

fn a_set(through: u32) -> psibase::DeltaSetRef {
    psibase::DeltaSetRef {
        through,
        id: psibase::sha256(&through.to_be_bytes()),
    }
}

/// `bft_chain` to block 12 (the producers are a, b, c, e from block 8),
/// then: block 13 reveals the set at 9 and block 14 carries its confirm;
/// block 16 reveals the set at 13, no block carries a confirm of it, and
/// block 18 carries the confirm of 17.
fn attested_bft_chain() -> Script {
    let new = ["a", "b", "e"];
    let mut s = bft_chain(None, 12);
    s.block(Next {
        aux: Some(confirm(12, &new, None)),
        delta_set: Some(a_set(9)),
        ..commit(12)
    });
    s.block(Next {
        aux: Some(confirm(13, &new, None)),
        ..commit(13)
    });
    s.block(Next {
        aux: Some(confirm(14, &new, None)),
        ..commit(14)
    });
    s.block(Next {
        aux: Some(confirm(15, &new, None)),
        delta_set: Some(a_set(13)),
        ..commit(15)
    });
    // (17 carries nothing: 16 becomes irreversible with 17, by 18)
    s.block(commit(15));
    s.block(Next {
        aux: Some(confirm(17, &new, None)),
        ..commit(17)
    });
    assert_eq!(s.chain().commit_index(), 17);
    s.no_errors();
    s
}

/// A new node, with no state.
fn empty_node() -> (tempfile::TempDir, ForkDb) {
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let chain = ForkDb::new(system_context).unwrap();
    (dir, chain)
}

fn checked(
    genesis: &Checksum256,
    proof: &psibase::DeltaSetProof,
) -> Result<psinode::delta_proof::Attested, String> {
    let (_dir, chain) = empty_node();
    psinode::delta_proof::verify(&chain, genesis, proof)
}

/// L1: a revealing block has a record; the record gets the proof of the
/// first irreversible block at or after it that the node holds a confirm
/// of, with the headers in between; no retention removes it.
#[test]
fn a_revealing_block_is_recorded_with_its_proof_of_finality() {
    let s = attested_bft_chain();
    assert_eq!(s.keys(DbId::DeltaReveal), [13, 16]);
    let first = reveal_record(&s, 13);
    assert_eq!(
        (first.reveal, first.through, first.id),
        (13, 9, a_set(9).id)
    );
    assert_eq!(first.proofKind, psibase::DeltaRevealRecord::BLOCK_CONFIRM);
    assert_eq!(first.headers, [light_header_bytes(s.header(13))]);
    assert_eq!(first.proof, confirm(13, &["a", "b", "e"], None));
    // No block carried a confirm of 16: the proof is the confirm of 17.
    let second = reveal_record(&s, 16);
    assert_eq!((second.reveal, second.through), (16, 13));
    assert_eq!(
        second.headers,
        [
            light_header_bytes(s.header(16)),
            light_header_bytes(s.header(17))
        ]
    );
    assert_eq!(second.proof, confirm(17, &["a", "b", "e"], None));
    assert_eq!(s.harness.node.chain.delta_reveals_recorded, 2);

    // With a retention of five seconds (blocks are a second apart) the
    // confirms go and the records stay whole.
    let mut s = bft_chain(Some(Duration::from_secs(5)), 12);
    let new = ["a", "b", "e"];
    s.block(Next {
        aux: Some(confirm(12, &new, None)),
        delta_set: Some(a_set(9)),
        ..commit(12)
    });
    for num in 14..=40 {
        s.block(Next {
            aux: Some(confirm(num - 1, &new, None)),
            ..commit(num - 1)
        });
    }
    assert!(!s.keys(DbId::BlockConfirm).contains(&13));
    assert_eq!(reveal_record(&s, 13).proof, confirm(13, &new, None));
    s.no_errors();
}

/// A reveal inside a change of the producers gets no proof (a joiner is
/// given another reveal), and a reveal with no confirm yet has none.
#[test]
fn a_reveal_inside_a_change_of_the_producers_has_no_proof() {
    let old = ["a", "b", "c"];
    let mut s = Script::new();
    s.block(Next {
        new_consensus: Some(consensus(true, &["a", "b", "c", "d"])),
        ..commit(2)
    });
    s.block(commit(2));
    s.block(Next {
        aux: Some(confirm(3, &old, None)),
        ..commit(3)
    });
    // Block 5 starts a change and reveals.
    s.block(Next {
        aux: Some(confirm(4, &old, None)),
        new_consensus: Some(consensus(true, &["a", "b", "c", "e"])),
        delta_set: Some(a_set(3)),
        ..commit(4)
    });
    s.block(commit(4));
    s.block(Next {
        aux: Some(confirm(6, &old, Some(&["a", "b", "e"]))),
        ..commit(5)
    });
    s.block(Next {
        aux: Some(confirm(7, &old, Some(&["a", "b", "e"]))),
        ..commit(7)
    });
    for num in 9..=12 {
        s.block(Next {
            aux: Some(confirm(num - 1, &["a", "b", "e"], None)),
            ..commit(num - 1)
        });
    }
    let record = reveal_record(&s, 5);
    assert_eq!(
        (record.proofKind, record.headers.len()),
        (psibase::DeltaRevealRecord::NONE, 0)
    );
    // So this node has nothing to give a joiner.
    assert_eq!(psinode::delta_proof::build(&s.shared).unwrap(), None);
    s.no_errors();
}

/// Steps 1 and 2 of a join by an attested set: the proof a node makes is
/// accepted by a node that knows the id of the chain's first block and
/// nothing else, and refused when any part of it is not the chain's.
#[test]
fn the_proof_of_an_attested_set_from_the_chains_first_block() {
    let s = attested_bft_chain();
    let genesis = psibase::block_id(s.header(2));
    let proof = psinode::delta_proof::build(&s.shared)
        .unwrap()
        .expect("a proof");
    // The newest reveal that has a proof, and the headers of both
    // changes of the producers: 2, and 5, 6, 7.
    assert_eq!(proof.reveal, reveal_record(&s, 16));
    let nums: Vec<u32> = proof
        .changes
        .iter()
        .map(|bytes| {
            psio::from_pssz::<SignedBlock>(bytes)
                .unwrap()
                .block
                .header
                .blockNum
        })
        .collect();
    assert_eq!(nums, [2, 5, 6, 7]);

    let found = checked(&genesis, &proof).unwrap();
    assert_eq!(found.reveal, 16);
    assert_eq!(found.reveal_id, psibase::block_id(s.header(16)));
    assert_eq!(found.set, a_set(13));
    assert_eq!((found.proven, found.changes), (17, 2));

    // An older reveal is as true (it costs a longer tail).
    let older = psibase::DeltaSetProof {
        changes: proof.changes.clone(),
        reveal: reveal_record(&s, 13),
    };
    assert_eq!(checked(&genesis, &older).unwrap().set, a_set(9));

    let refused = |proof: &psibase::DeltaSetProof, genesis: &Checksum256, why: &str| {
        let e = checked(genesis, proof).expect_err(why);
        assert!(e.contains(why), "{e}: expected {why}");
    };
    // Another chain.
    refused(
        &proof,
        &psibase::sha256(b"another chain"),
        "not at the chain's first block",
    );
    // A change of the producers left out: the revealing block is not
    // under the producers the headers lead to.
    let mut short = proof.clone();
    short.changes.truncate(1);
    refused(
        &short,
        &genesis,
        "a change of the producers is missing or under way",
    );
    // The headers stop inside the change.
    let mut inside = proof.clone();
    inside.changes.truncate(2);
    refused(&inside, &genesis, "end inside a change of the producers");
    // The change's end without its confirm.
    let mut unproven = proof.clone();
    let mut end: SignedBlock = psio::from_pssz(&unproven.changes[3]).unwrap();
    end.auxConsensusData = None;
    unproven.changes[3] = psio::to_pssz(&end);
    refused(&unproven, &genesis, "Consensus data missing");
    // The change's end with a confirm of the old producers alone.
    end.auxConsensusData = Some(confirm(6, &["a", "b", "c"], None));
    unproven.changes[3] = psio::to_pssz(&end);
    refused(&unproven, &genesis, "nextCommits required");
    // A confirm of the revealing chain by too few, by the producers
    // before the change, by one named twice, of another block.
    for (wrong, why) in [
        (confirm(17, &["a", "b"], None), "Not enough confirmations"),
        (confirm(17, &["a", "b", "d"], None), "Not a valid producer"),
        (
            confirm(17, &["a", "a", "b"], None),
            "Confirmations must be ordered",
        ),
        (confirm(16, &["a", "b", "e"], None), "of another block"),
    ] {
        let mut bad = proof.clone();
        bad.reveal.proof = wrong;
        refused(&bad, &genesis, why);
    }
    // No proof at all, or the kind of another consensus.
    let mut bad = proof.clone();
    bad.reveal.proofKind = psibase::DeltaRevealRecord::END_SIGNATURE;
    refused(&bad, &genesis, "not of the kind");
    // A header of the reveal without the root of the deployment tree,
    // the first across the gap from the last producer change included.
    for index in 0..proof.reveal.headers.len() {
        let mut bad = proof.clone();
        let mut header = read_light_header(&bad.reveal.headers[index])
            .unwrap()
            .header;
        header.deploymentRoot = None;
        bad.reveal.headers[index] = light_header_bytes(&header);
        refused(&bad, &genesis, "the header has no deploymentRoot");
    }
    // Another set than the header names.
    let mut bad = proof.clone();
    bad.reveal.id = psibase::sha256(b"another set");
    refused(&bad, &genesis, "does not name the delta set");
    let mut bad = proof.clone();
    bad.reveal.through = 12;
    refused(&bad, &genesis, "does not name the delta set");
    // A header that reveals nothing.
    let mut bad = proof.clone();
    bad.reveal.reveal = 17;
    bad.reveal.headers.remove(0);
    refused(&bad, &genesis, "does not name the delta set");
    // Headers that are not a chain.
    let mut bad = proof.clone();
    bad.reveal.headers[1] = light_header_bytes(s.header(15));
    refused(&bad, &genesis, "does not build on");
    // A revealing block from before the last change (its producers are
    // not the ones the headers lead to).
    let mut bad = proof.clone();
    let mut early = s.header(4).clone();
    early.authCode = None;
    early.deltaSet = Some(a_set(2));
    bad.reveal = psibase::DeltaRevealRecord {
        reveal: 4,
        through: 2,
        id: a_set(2).id,
        headers: vec![light_header_bytes(&early)],
        proofKind: psibase::DeltaRevealRecord::BLOCK_CONFIRM,
        proof: confirm(4, &["a", "b", "c"], None),
    };
    refused(&bad, &genesis, "not after the last change of the producers");
    // A database with a state is not checked from the first block.
    assert!(
        psinode::delta_proof::verify(&s.harness.node.chain, &genesis, &proof)
            .unwrap_err()
            .contains("the database has a state")
    );
    // A proof that is refused after its headers were taken leaves no row
    // in the node's own database; one that holds leaves what its headers
    // gave (the changes of the producers, the consensus data of their
    // blocks).
    let own = |chain: &ForkDb| {
        let mut rows = 0;
        chain
            .system_context()
            .shared_database
            .kv_scan_subjective(
                chain.writer(),
                psibase::DbId::NativeSubjective,
                &[],
                |_, _| rows += 1,
            )
            .unwrap();
        rows
    };
    let (_dir, chain) = empty_node();
    let mut bad = proof.clone();
    bad.reveal.through = 12;
    assert!(psinode::delta_proof::verify(&chain, &genesis, &bad).is_err());
    assert_eq!(
        own(&chain),
        0,
        "a refused proof left rows in the node's own database"
    );
    psinode::delta_proof::verify(&chain, &genesis, &proof).unwrap();
    assert!(own(&chain) > 0);
}

/// Under CFT the proof is the signature of a block whose header commits
/// the revealing block.
#[test]
fn the_proof_of_an_attested_set_under_cft() {
    let mut s = Script::new();
    s.block(Next {
        new_consensus: Some(consensus(false, &["a"])),
        ..commit(2)
    });
    for num in 3..=5 {
        s.block(commit(num - 1));
    }
    s.block(Next {
        delta_set: Some(a_set(3)),
        ..commit(5)
    });
    // Block 7 does not commit 6; block 8 does; block 9 makes 8 irreversible.
    s.block(commit(5));
    s.block(commit(7));
    assert_eq!(
        reveal_record(&s, 6).proofKind,
        psibase::DeltaRevealRecord::NONE
    );
    s.block(commit(8));
    let record = reveal_record(&s, 6);
    assert_eq!(record.proofKind, psibase::DeltaRevealRecord::END_SIGNATURE);
    assert_eq!(
        record.headers,
        [6, 7, 8].map(|num| light_header_bytes(s.header(num)))
    );
    s.no_errors();

    let genesis = psibase::block_id(s.header(2));
    let proof = psinode::delta_proof::build(&s.shared)
        .unwrap()
        .expect("a proof");
    let found = checked(&genesis, &proof).unwrap();
    assert_eq!(
        (found.reveal, found.proven, found.set.clone()),
        (6, 8, a_set(3))
    );
    // Without the header that commits it.
    let mut bad = proof.clone();
    bad.reveal.headers.pop();
    assert!(checked(&genesis, &bad)
        .unwrap_err()
        .contains("does not commit the revealing block"));
    // The kind of the other consensus.
    let mut bad = proof.clone();
    bad.reveal.proofKind = psibase::DeltaRevealRecord::BLOCK_CONFIRM;
    assert!(checked(&genesis, &bad)
        .unwrap_err()
        .contains("not of the kind"));
}

/// A node that joined by a proof keeps the headers it was given. It has
/// nothing to give the next joiner until it has a record of its own
/// whose set it has the blocks after (it cannot give the tail of the set
/// it took itself); then it gives that record on the headers it was
/// given, and the next joiner accepts it.
#[test]
fn a_node_that_joined_gives_the_headers_it_was_given() {
    let s = attested_bft_chain();
    let genesis = psibase::block_id(s.header(2));
    let proof = psinode::delta_proof::build(&s.shared)
        .unwrap()
        .expect("a proof");

    // A node with no state: it checks the proof and keeps it.
    let dir = tempfile::tempdir().unwrap();
    let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
    assert!(psinode::delta_proof::build(&shared).unwrap().is_none());
    let chain = ForkDb::new(system_context).unwrap();
    psinode::delta_proof::verify(&chain, &genesis, &proof).unwrap();
    psinode::delta_proof::keep(&shared, &proof).unwrap();
    // It has the record, and no block after the set's checkpoint.
    assert!(shared
        .kv_get_subjective(
            &shared.create_writer(),
            DbId::DeltaReveal,
            &psio::to_key(&16u32)
        )
        .unwrap()
        .is_some());
    assert!(psinode::delta_proof::build(&shared).unwrap().is_none());

    // A node that has the later blocks and records but not the records
    // of the changes of the producers (as one that joined, later): with
    // the headers it was given it gives its own record.
    let later = attested_bft_chain();
    let writer = later.shared.create_writer();
    for start in [2u32, 5] {
        later
            .shared
            .kv_remove_subjective(&writer, DbId::ProducerChange, &psio::to_key(&start))
            .unwrap();
    }
    assert!(psinode::delta_proof::build(&later.shared)
        .unwrap_err()
        .contains("no record of the chain's first producers"));
    let mut given = proof.clone();
    given.reveal = reveal_record(&s, 13);
    psinode::delta_proof::keep(&later.shared, &given).unwrap();
    let passed_on = psinode::delta_proof::build(&later.shared)
        .unwrap()
        .expect("a proof");
    assert_eq!(passed_on.changes, proof.changes);
    assert_eq!(passed_on.reveal, reveal_record(&later, 16));
    assert_eq!(checked(&genesis, &passed_on).unwrap().set, a_set(13));
}

/// A joiner keeps one proof, the one it was given last: what it kept
/// before, of a newer set too, is gone with its headers.
#[test]
fn a_joiner_keeps_the_proof_it_was_given_last() {
    let s = attested_bft_chain();
    let newer = psinode::delta_proof::build(&s.shared)
        .unwrap()
        .expect("a proof");
    let mut older = newer.clone();
    older.reveal = reveal_record(&s, 13);
    older
        .changes
        .truncate(older.changes.len().saturating_sub(1));
    assert!(older.reveal.reveal < newer.reveal.reveal);
    assert_ne!(older.changes, newer.changes);
    let dir = tempfile::tempdir().unwrap();
    let (_system_context, shared) = open(dir.path(), OpenMode::CreateNew);
    let keep = psinode::delta_proof::keep_alone;
    keep(&shared, &newer).unwrap();
    assert_eq!(
        psinode::delta_proof::kept(&shared).unwrap(),
        Some(newer.clone())
    );
    keep(&shared, &older).unwrap();
    assert_eq!(psinode::delta_proof::kept(&shared).unwrap(), Some(older));
}

/// A reveal inside a change of the producers: the chain attests the set
/// as any other (that is the state's, not the record's), but no proof
/// is kept for that revealing block. A joiner is given the reveal before
/// it (an older attested set, a longer tail) until a reveal after the
/// change is proven; then that one, with the change's headers.
#[test]
fn a_joiner_is_given_the_reveal_before_a_change_until_one_after_it_is_proven() {
    let p1 = ["a", "b", "e"];
    let p2 = ["a", "b", "f"];
    let mut s = attested_bft_chain();
    let genesis = psibase::block_id(s.header(2));
    // Block 19 starts a change and reveals the set at 17.
    s.block(Next {
        aux: Some(confirm(18, &p1, None)),
        new_consensus: Some(consensus(true, &["a", "b", "c", "f"])),
        delta_set: Some(a_set(17)),
        ..commit(18)
    });
    s.block(commit(18));
    s.block(Next {
        aux: Some(confirm(20, &p1, Some(&p2))),
        ..commit(19)
    });
    s.block(Next {
        aux: Some(confirm(21, &p1, Some(&p2))),
        ..commit(21)
    });
    for num in 23..=24 {
        s.block(Next {
            aux: Some(confirm(num - 1, &p2, None)),
            ..commit(num - 1)
        });
    }
    s.no_errors();
    assert_eq!(s.keys(DbId::ProducerChange), [2, 5, 19]);
    assert_eq!(
        reveal_record(&s, 19).proofKind,
        psibase::DeltaRevealRecord::NONE
    );
    // The joiner gets the reveal of block 16 (the set at 13), with the
    // headers of the two changes before it, and accepts it.
    let proof = psinode::delta_proof::build(&s.shared)
        .unwrap()
        .expect("a proof");
    assert_eq!(
        (
            proof.reveal.reveal,
            proof.reveal.through,
            proof.changes.len()
        ),
        (16, 13, 4)
    );
    let found = checked(&genesis, &proof).unwrap();
    assert_eq!(
        (found.reveal, found.set.clone(), found.changes),
        (16, a_set(13), 2)
    );

    // A reveal after the change, and its confirm.
    s.block(Next {
        aux: Some(confirm(24, &p2, None)),
        delta_set: Some(a_set(21)),
        ..commit(24)
    });
    s.block(Next {
        aux: Some(confirm(25, &p2, None)),
        ..commit(25)
    });
    s.no_errors();
    let proof = psinode::delta_proof::build(&s.shared)
        .unwrap()
        .expect("a proof");
    assert_eq!((proof.reveal.reveal, proof.reveal.through), (25, 21));
    let found = checked(&genesis, &proof).unwrap();
    assert_eq!(
        (found.reveal, found.set.clone(), found.changes),
        (25, a_set(21), 3)
    );
    // The record of block 19 never gets one.
    assert_eq!(
        reveal_record(&s, 19).proofKind,
        psibase::DeltaRevealRecord::NONE
    );
}

/// The chain of the other tests up to block 6, where the change of the
/// producers that block 5 announced is still pending (block 6 commits
/// block 4).
fn bft_chain_with_a_change_pending() -> Script {
    let mut s = Script::new();
    let old = ["a", "b", "c"];
    s.block(Next {
        new_consensus: Some(consensus(true, &["a", "b", "c", "d"])),
        ..commit(2)
    });
    s.block(commit(2));
    s.block(Next {
        aux: Some(confirm(3, &old, None)),
        ..commit(3)
    });
    s.block(Next {
        aux: Some(confirm(4, &old, None)),
        new_consensus: Some(consensus(true, &["a", "b", "c", "e"])),
        ..commit(4)
    });
    s.block(commit(4));
    assert_eq!(s.chain().commit_index(), 4);
    s.no_errors();
    s
}

/// A node joins from a snapshot of block 6 of that chain, given
/// `headers`. Returns the node and how it ended.
fn join_inside_a_change(
    source: &Script,
    headers: &[SignedBlock],
) -> (tempfile::TempDir, ForkDb, Result<(), String>) {
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let mut chain = ForkDb::new(system_context.clone()).unwrap();
    let result = (|| -> Result<(), String> {
        let mut validator = Box::new(chain.light_validate().map_err(|e| e.to_string())?);
        for header in headers {
            chain
                .push_light_header(
                    &mut validator,
                    header,
                    &psio::to_pssz(header),
                    &mut |c, s, i, b| psinode::snapshot::light_verify(c, s, i, b),
                )
                .map_err(|e| e.to_string())?;
        }
        let info = BlockInfo::new(source.header(6).clone());
        let status = StatusRow {
            debug: None,
            chainId: psibase::block_id(source.header(2)),
            current: BlockHeader::default(),
            head: Some(info.clone()),
            consensus: JointConsensus {
                current: consensus(true, &["a", "b", "c", "d"]),
                next: Some(PendingConsensus {
                    consensus: consensus(true, &["a", "b", "c", "e"]),
                    blockNum: 5,
                }),
            },
        };
        let mut loader = chain.start_snapshot(validator, &info.blockId);
        let key = psio::to_key(&psibase::status_key());
        let value = psio::to_pssz(&status);
        chain
            .add_to_snapshot(
                &mut loader,
                DbId::Service as u32,
                Vec::new(),
                Vec::new(),
                std::iter::empty(),
            )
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
        let hash = build_state_checksum(&system_context, &loader.revision)
            .map_err(|e| e.to_string())?
            .with_head_delta(Some(psibase::StateDeltaRef {
                id: [0xd1; 32].into(),
                size: 1,
            }));
        let signatures: Vec<StateSignature> = ["a", "b"]
            .iter()
            .map(|name| StateSignature {
                account: account(name),
                claim: Claim::default(),
                rawData: Vec::new(),
            })
            .collect();
        let applied = chain
            .apply_snapshot(loader, &hash, &signatures)
            .map_err(|e| e.to_string())?;
        assert_eq!(applied, Some(info.blockId));
        Ok(())
    })();
    (dir, chain, result)
}

/// A snapshot taken while a change of the producers is pending comes with
/// every header from the one that announces the change to the snapshot's
/// block, each with the consensus data its sender holds of it. The node
/// that joins keeps the data that is a `BlockConfirm` of one of those
/// blocks by the producers before and the producers after, and no other:
/// it needs the confirm of the snapshot's block, which is the block its
/// own next block commits, for that block to carry (a block that ends
/// the change without it is refused by every node: "Missing
/// irreversibility proof"). gofractally/psibase#2502.
#[test]
fn a_joiner_inside_a_change_keeps_the_confirm_its_next_block_needs() {
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    let source = bft_chain_with_a_change_pending();
    let id = |num: u32| psibase::block_id(source.header(num));
    let headers = |aux5: Option<Vec<u8>>, aux6: Option<Vec<u8>>| {
        let mut headers = headers_of(&source, &[2, 5, 6]);
        headers[0].auxConsensusData = None;
        headers[1].auxConsensusData = aux5;
        headers[2].auxConsensusData = aux6;
        headers
    };
    // What a producer that counted the commits of block 6 holds of it.
    let of_6 = confirm(6, &old, Some(&new));
    let (_dir, chain, result) = join_inside_a_change(
        &source,
        &headers(Some(confirm(5, &old, Some(&new))), Some(of_6.clone())),
    );
    result.unwrap();
    assert_eq!(chain.commit_index(), 6);
    // The data of the block the joiner's next block commits:
    assert_eq!(
        chain.get_block_data(&id(6)).unwrap(),
        Some(of_6.clone()),
        "the confirm of the snapshot's block"
    );
    assert!(chain.get_block_data(&id(5)).unwrap().is_some());
    // The next block of the chain, as the joiner makes it (it commits
    // block 6, which ends the change, and carries the data of block 6):
    // a node of the chain takes it with the data and not without.
    let carried = chain.get_block_data(&id(6)).unwrap();
    let mut with = bft_chain_with_a_change_pending();
    with.block(Next {
        aux: carried,
        ..commit(6)
    });
    let mut without = bft_chain_with_a_change_pending();
    let refused = without
        .try_block(commit(6))
        .expect_err("a block that ends the change without its proof");
    assert!(
        refused.contains("Missing irreversibility proof"),
        "{refused}"
    );

    // Data that is no confirm of a pending block by both sets is not kept
    // (and does not refuse the transfer): bytes that are no BlockConfirm,
    // a confirm without a quorum of the producers before, one without the
    // producers after, one of a block that is not pending.
    for (what, aux) in [
        ("bytes", vec![1u8; 64]),
        ("no quorum before", confirm(6, &["a", "b"], Some(&new))),
        ("no producers after", confirm(6, &old, None)),
        ("no quorum after", confirm(6, &old, Some(&["a", "e"]))),
        (
            "of a block that is not pending",
            confirm(4, &old, Some(&new)),
        ),
    ] {
        let (_dir, chain, result) = join_inside_a_change(&source, &headers(None, Some(aux)));
        result.unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(chain.get_block_data(&id(6)).unwrap(), None, "{what}: kept");
    }
    // The range: the data of a header names a block from the header's
    // `commitNum` to the header itself, as the data of a block that
    // arrives is held to. Block 7 commits block 6 and ends the change; a
    // confirm of block 5 by both sets (a pending block, truly confirmed)
    // is not data of block 7, and the end of a change that fails its
    // check refuses the transfer.
    {
        let mut ended = bft_chain_with_a_change_pending();
        ended.block(Next {
            aux: Some(of_6.clone()),
            ..commit(6)
        });
        let mut given = headers_of(&ended, &[2, 5, 6, 7]);
        given[0].auxConsensusData = None;
        assert_eq!(given[3].auxConsensusData, Some(of_6.clone()));
        given[3].auxConsensusData = Some(confirm(5, &old, Some(&new)));
        let (_dir, _chain, result) = join_inside_a_change(&source, &given);
        assert_eq!(result.err().as_deref(), Some("blockNum out of range"));
    }
    // The data of a header outside a change (block 2 announces the first
    // producers; the change it starts has no end among these headers
    // either, and its data is held to the same check).
    let mut outside = headers(None, Some(of_6));
    outside[0].auxConsensusData = Some(vec![7; 32]);
    let (_dir, chain, result) = join_inside_a_change(&source, &outside);
    result.unwrap();
    assert_eq!(chain.get_block_data(&id(2)).unwrap(), None);
}

/// A snapshot file of block 6 of the chain with a change pending, made
/// without `--blocks`: the state (a status row), the headers of blocks 2,
/// 5 and 6, the block data rows given, the checksum and two signatures.
fn file_inside_a_change(source: &Script, data: &[(u32, Vec<u8>)]) -> Vec<u8> {
    file_inside_a_change_with_rows(source, data, &[])
}

/// The same with more rows in the state's `native` database: `more`, in
/// the order of their keys, each after the status row's.
fn file_inside_a_change_with_rows(
    source: &Script,
    data: &[(u32, Vec<u8>)],
    more: &[(Vec<u8>, Vec<u8>)],
) -> Vec<u8> {
    file_of_a_state_and_store(
        headers_inside_a_change(source),
        consensus_inside_a_change(),
        data,
        more,
        &StoreRows::default(),
    )
}

/// The same with rows of the file store: in the state's `service`
/// database, and in the file's rows of the write-only database.
fn file_inside_a_change_with_store(source: &Script, store: &StoreRows) -> Vec<u8> {
    file_of_a_state_and_store(
        headers_inside_a_change(source),
        consensus_inside_a_change(),
        &[],
        &[],
        store,
    )
}

fn consensus_inside_a_change() -> JointConsensus {
    JointConsensus {
        current: consensus(true, &["a", "b", "c", "d"]),
        next: Some(PendingConsensus {
            consensus: consensus(true, &["a", "b", "c", "e"]),
            blockNum: 5,
        }),
    }
}

fn headers_inside_a_change(source: &Script) -> [&BlockHeader; 3] {
    [source.header(2), source.header(5), source.header(6)]
}

/// What a file made by hand holds beside the rest of its state.
#[derive(Default, Clone)]
struct StoreRows {
    /// Rows of the state's `service` database, in the order of their
    /// keys.
    service: Vec<(Vec<u8>, Vec<u8>)>,
    /// The file's rows of the write-only database (1), in the order
    /// given.
    write_only: Vec<(Vec<u8>, Vec<u8>)>,
    /// Those rows come after the rows of `native`, not before them.
    after_native: bool,
}

/// A snapshot file of the block of the last of `headers` (those of
/// blocks 2, 5 and 6 of a chain), with `joint` as the consensus of its
/// state's status row; `data` and `more` as above.
fn file_of_a_state(
    headers: [&BlockHeader; 3],
    joint: JointConsensus,
    data: &[(u32, Vec<u8>)],
    more: &[(Vec<u8>, Vec<u8>)],
) -> Vec<u8> {
    file_of_a_state_and_store(headers, joint, data, more, &StoreRows::default())
}

/// The same with `store`'s rows: those of `service` first, as the first
/// rows of the file, and those of the write-only database after them
/// (or after the rows of `native`, when `store` says so).
fn file_of_a_state_and_store(
    headers: [&BlockHeader; 3],
    joint: JointConsensus,
    data: &[(u32, Vec<u8>)],
    more: &[(Vec<u8>, Vec<u8>)],
    store: &StoreRows,
) -> Vec<u8> {
    let header = |num: u32| -> &BlockHeader {
        headers
            .iter()
            .find(|header| header.blockNum == num)
            .unwrap_or_else(|| panic!("no header of block {num}"))
    };
    let info = BlockInfo::new(header(6).clone());
    let status = StatusRow {
        debug: None,
        chainId: psibase::block_id(header(2)),
        current: BlockHeader::default(),
        head: Some(info),
        consensus: joint,
    };
    let mut rows: Vec<(u32, Vec<u8>, Vec<u8>)> = Vec::new();
    let mut service = psibase::KvMerkle::new();
    for (key, value) in &store.service {
        service.push(key, value).unwrap();
        rows.push((DbId::Service as u32, key.clone(), value.clone()));
    }
    let write_only = || {
        store
            .write_only
            .iter()
            .map(|(key, value)| (DbId::WriteOnly as u32, key.clone(), value.clone()))
    };
    if !store.after_native {
        rows.extend(write_only());
    }
    let (key, value) = (psio::to_key(&psibase::status_key()), psio::to_pssz(&status));
    let mut native = psibase::KvMerkle::new();
    native.push(&key, &value).unwrap();
    rows.push((DbId::Native as u32, key, value));
    for (key, value) in more {
        native.push(key, value).unwrap();
        rows.push((DbId::Native as u32, key.clone(), value.clone()));
    }
    if store.after_native {
        rows.extend(write_only());
    }
    for num in [2u32, 5, 6] {
        rows.push((
            DbId::BlockLog as u32,
            psio::to_key(&num),
            psio::to_pssz(&Block::header_only(header(num).clone())),
        ));
    }
    for (num, aux) in data {
        let id = psibase::block_id(header(*num));
        let row = psibase::BlockDataRow {
            blockId: id,
            auxConsensusData: Some(aux.clone()),
        };
        rows.push((
            DbId::NativeSubjective as u32,
            psio::to_key(&psibase::block_data_key(&id)),
            psio::to_pssz(&row),
        ));
    }
    let empty = || psibase::KvMerkle::new().root();
    // (what the producers sign names the state delta of the head too:
    // a name the test makes up, as `join_with` does)
    // (the rows of the write-only database are under no root)
    let checksum = StateChecksum::with_events(
        service.root(),
        native.root(),
        [empty(), empty(), empty()],
        [0; 3],
    )
    .with_head_delta(Some(psibase::StateDeltaRef {
        id: [0xd1; 32].into(),
        size: 1,
    }));
    let footer = psibase::snapshot::SNAPSHOT_FOOTER_ID;
    rows.push((
        footer,
        vec![0, StateChecksum::TABLE as u8, 0],
        psio::to_pssz(&checksum),
    ));
    for name in ["a", "b"] {
        let signature = StateSignature {
            account: account(name),
            claim: Claim::default(),
            rawData: Vec::new(),
        };
        let mut key = vec![0, StateSignature::TABLE as u8, 0];
        key.extend_from_slice(&account(name).value.to_be_bytes());
        rows.push((footer, key, psio::to_pssz(&signature)));
    }
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&psibase::snapshot::SnapshotHeader::MAGIC.to_le_bytes());
    bytes.extend_from_slice(&psibase::snapshot::SnapshotHeader::VERSION.to_le_bytes());
    for (db, key, value) in rows {
        bytes.extend_from_slice(&db.to_le_bytes());
        bytes.extend_from_slice(&(key.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&key);
        bytes.extend_from_slice(&(value.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&value);
    }
    bytes
}

/// The same through the loader of a snapshot file: of the block data
/// rows a file gives, those of a pending change that are a confirm of one
/// of its blocks by both sets of producers are kept (the row of the
/// snapshot's block with them), and no other; a row that is not kept
/// does not refuse the file.
#[test]
fn a_file_made_inside_a_change_gives_the_confirms_that_hold_and_no_other_data() {
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    let source = bft_chain_with_a_change_pending();
    let id = |num: u32| psibase::block_id(source.header(num));
    let load = |data: &[(u32, Vec<u8>)]| {
        let dir = tempfile::tempdir().unwrap();
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        let mut notes = Vec::new();
        psinode::load_snapshot::load_snapshot(
            &system_context,
            &file_inside_a_change(&source, data),
            &mut notes,
        )
        .unwrap_or_else(|e| panic!("{}: {notes:?}", e.0));
        (dir, ForkDb::new(system_context).unwrap())
    };
    let of_5 = confirm(5, &old, Some(&new));
    let of_6 = confirm(6, &old, Some(&new));
    let (_dir, chain) = load(&[(5, of_5.clone()), (6, of_6.clone())]);
    assert_eq!(chain.get_head().blockNum, 6);
    assert_eq!(
        chain.get_block_data(&id(6)).unwrap(),
        Some(of_6.clone()),
        "the confirm of the snapshot's block"
    );
    assert_eq!(chain.get_block_data(&id(5)).unwrap(), Some(of_5));
    drop(chain);
    for (what, num, aux) in [
        ("bytes", 6, vec![1u8; 64]),
        ("no quorum before", 6, confirm(6, &["a", "b"], Some(&new))),
        ("no producers after", 6, confirm(6, &old, None)),
        (
            "of a block that is not pending",
            6,
            confirm(4, &old, Some(&new)),
        ),
        (
            "bytes, at the block that announces the change",
            5,
            vec![1u8; 64],
        ),
        ("the data of a block outside a change", 2, of_6.clone()),
    ] {
        let (_dir, chain) = load(&[(num, aux)]);
        assert_eq!(
            chain.get_block_data(&id(num)).unwrap(),
            None,
            "{what}: kept"
        );
    }
}

/// The state of the two tests below, made with the file store's own
/// format (`psibase::files_format::stored_chunk`): four chunks of the
/// store. One a transaction can read (its bytes are a row of `service`),
/// and three in the replicated tier, whose bytes are rows of the
/// write-only database: a page, a client plugin that three accounts hold,
/// and a chunk nothing holds any more (its count is 0: it has its rows
/// until the store releases it, on every node alike).
struct StoreState {
    objective: Vec<u8>,
    page: Vec<u8>,
    plugin: Vec<u8>,
    let_go: Vec<u8>,
}

impl StoreState {
    const STORE: u64 = psibase::services::ipfs::SERVICE.value;

    fn new() -> Self {
        StoreState {
            objective: b"bytes a transaction can read".to_vec(),
            page: psibase::files_format::pattern(70_000),
            plugin: b"a client plugin".to_vec(),
            let_go: b"held by nothing, not yet released".to_vec(),
        }
    }

    /// The key of a chunk's bytes.
    fn data_key(bytes: &[u8]) -> Vec<u8> {
        use psibase::files_format::{sha256, stored_chunk};
        stored_chunk::data_key(Self::STORE, &sha256(bytes))
    }

    /// The id a refusal names a chunk by.
    fn id(bytes: &[u8]) -> String {
        use psibase::files_format::{sha256, Cid};
        Cid::raw(sha256(bytes)).to_string()
    }

    /// A chunk's small row, with the size given.
    fn small_row(bytes: &[u8], size: usize, refs: u32, tier: u8) -> (Vec<u8>, Vec<u8>) {
        use psibase::files_format::{sha256, stored_chunk};
        let hash = sha256(bytes);
        (
            stored_chunk::row_key(Self::STORE, &hash),
            psio::to_pssz(&stored_chunk::Row {
                hash,
                size: size as u32,
                refs,
                tier,
            }),
        )
    }

    /// The whole file's rows: the state's `service` rows, and the bytes
    /// of the three replicated chunks, each in the order of the keys.
    fn rows(&self) -> StoreRows {
        use psibase::files_format::{OBJECTIVE, REPLICATED};
        let row = |bytes: &[u8], refs, tier| Self::small_row(bytes, bytes.len(), refs, tier);
        let mut service = vec![
            row(&self.objective, 1, OBJECTIVE),
            (Self::data_key(&self.objective), self.objective.clone()),
            row(&self.page, 1, REPLICATED),
            row(&self.plugin, 3, REPLICATED),
            row(&self.let_go, 0, REPLICATED),
        ];
        service.sort();
        let mut write_only: Vec<(Vec<u8>, Vec<u8>)> = [&self.page, &self.plugin, &self.let_go]
            .into_iter()
            .map(|bytes| (Self::data_key(bytes), bytes.clone()))
            .collect();
        write_only.sort();
        StoreRows {
            service,
            write_only,
            after_native: false,
        }
    }
}

/// The rows of `service`, of the write-only database and of `native` at
/// the head of a node's database.
fn state_rows(system_context: &Rc<SystemContext>) -> [Vec<(Vec<u8>, Vec<u8>)>; 3] {
    let shared = &system_context.shared_database;
    let database = Database::new(shared.clone(), shared.get_head());
    let _session = database.start_read().unwrap();
    [DbId::Service, DbId::WriteOnly, DbId::Native].map(|db| {
        let mut rows = Vec::new();
        let mut from = Vec::new();
        while let Some(row) = database.kv_greater_equal_raw(db, &from, 0).unwrap() {
            from.clone_from(&row.key);
            from.push(0);
            rows.push((row.key, row.value));
        }
        rows
    })
}

/// A file with `store`'s rows, loaded into `system_context`'s database:
/// the rows the load leaves in the write-only database, or what the file
/// is refused with. A file that is taken leaves the file's `service`
/// rows; a file that is refused leaves the database as it was.
fn load_with_store(
    system_context: &Rc<SystemContext>,
    source: &Script,
    store: &StoreRows,
) -> Result<Vec<(Vec<u8>, Vec<u8>)>, String> {
    let before = state_rows(system_context);
    let mut notes = Vec::new();
    let result = psinode::load_snapshot::load_snapshot(
        system_context,
        &file_inside_a_change_with_store(source, store),
        &mut notes,
    );
    let [service, write_only, _native] = state_rows(system_context);
    match result {
        Ok(loaded) => {
            assert_eq!(service, store.service);
            assert_eq!(
                loaded
                    .rows
                    .get(&(DbId::WriteOnly as u32))
                    .copied()
                    .unwrap_or(0),
                write_only.len() as u64,
                "the rows the load says it wrote"
            );
            assert_eq!(
                loaded.write_only_bytes,
                write_only.iter().map(|row| row.1.len() as u64).sum::<u64>()
            );
            Ok(write_only)
        }
        Err(refused) => {
            assert!(
                state_rows(system_context) == before,
                "something of a refused file is kept: {}",
                refused.0
            );
            Err(refused.0)
        }
    }
}

/// The same into a new database.
fn load_new_with_store(
    source: &Script,
    store: &StoreRows,
) -> Result<Vec<(Vec<u8>, Vec<u8>)>, String> {
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    load_with_store(&system_context, source, store)
}

/// A SNAPSHOT FILE CARRIES THE BYTES OF THE FILE STORE'S REPLICATED
/// CHUNKS (gofractally/psibase#3522). The pages of every app are files of
/// that tier: the state names each chunk in a small row of `service`,
/// under the checksum the producers sign, and the chunk's bytes are a
/// row of the write-only database (1), which that checksum does not
/// cover. A file holds those rows between its rows of `service` and
/// those of `native`, and a load puts them into the node's database:
/// every one the state names, whatever its count, and nothing else. A
/// chain started from the file can then serve what its state names.
///
/// The file is the one of the tests above (the state of block 6 of a
/// chain, signed by two of its producers, who have no key) with rows of
/// the store added to its state.
#[test]
fn a_file_gives_the_bytes_of_the_replicated_chunks_its_state_names() {
    use psibase::files_format::OBJECTIVE;
    let source = bft_chain_with_a_change_pending();
    let state = StoreState::new();
    let whole = state.rows();
    assert_eq!(whole.write_only.len(), 3);
    assert_eq!(
        load_new_with_store(&source, &whole),
        Ok(whole.write_only.clone()),
        "the write-only database after the load is the file's rows of it"
    );
    // A state that names no chunk in that tier (the store keeps one chunk,
    // which a transaction can read): its file has no such row, and the
    // node's write-only database has none.
    let mut service = vec![
        StoreState::small_row(&state.objective, state.objective.len(), 1, OBJECTIVE),
        (
            StoreState::data_key(&state.objective),
            state.objective.clone(),
        ),
    ];
    service.sort();
    let none = StoreRows {
        service,
        write_only: Vec::new(),
        after_native: false,
    };
    assert_eq!(load_new_with_store(&source, &none), Ok(Vec::new()));
    // Over a database that holds a state already: the write-only database
    // is the new file's rows of it and no row of before.
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    assert_eq!(
        load_with_store(&system_context, &source, &whole),
        Ok(whole.write_only.clone())
    );
    assert_eq!(
        load_with_store(&system_context, &source, &none),
        Ok(Vec::new())
    );
}

/// A FILE WITH ROWS OF THE WRITE-ONLY DATABASE, LOADED AND MADE AGAIN, IS
/// THE SAME FILE (gofractally/psibase#3522): the node that was started
/// from a file makes, of the state the file gave it, the file it was
/// given, the bytes of the three replicated chunks among them, where they
/// were. So a chain can be handed on from file to file and loses no page.
///
/// The file is the one of the test above. It needs no capture: the two
/// tests of `tests/create_snapshot.rs` and `tests/snapshot.rs` that load
/// a file and make it again read files of a capture, and say so when
/// there is none.
#[test]
fn a_file_with_rows_of_the_write_only_database_is_loaded_and_made_again_the_same_file() {
    let source = bft_chain_with_a_change_pending();
    let whole = StoreState::new().rows();
    let file = file_inside_a_change_with_store(&source, &whole);
    let dir = tempfile::tempdir().unwrap();
    let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
    assert_eq!(
        load_with_store(&system_context, &source, &whole),
        Ok(whole.write_only.clone())
    );
    drop(system_context);
    let mut again = Vec::new();
    let made = psinode::create_snapshot::create_snapshot(
        &shared,
        psinode::create_snapshot::Options::default(),
        &mut again,
    )
    .unwrap_or_else(|failed| panic!("no file was made of the loaded state: {}", failed.0));
    assert_eq!(made.rows.get(&(DbId::WriteOnly as u32)), Some(&3));
    assert_eq!(
        made.write_only_bytes,
        whole
            .write_only
            .iter()
            .map(|row| row.1.len() as u64)
            .sum::<u64>()
    );
    // Where the two differ first, if they do: a file is megabytes of rows.
    let first = again
        .iter()
        .zip(&file)
        .position(|(ours, theirs)| ours != theirs)
        .unwrap_or(again.len().min(file.len()));
    assert!(
        again == file,
        "the file made again is not the file loaded: {} bytes against {}, the first difference at byte {first}",
        again.len(),
        file.len()
    );
}

/// THE ROWS OF THE WRITE-ONLY DATABASE IN A FILE ARE HELD TO THE FILE'S
/// OWN STATE (gofractally/psibase#3522). Nothing signs those rows; what
/// holds them true is the state, which is signed: a row is taken only as
/// the bytes of a chunk the state names in the replicated tier, of the
/// length the state gives and with the hash that names them, and every
/// such chunk must come, once. A file that fails in any of it is refused
/// whole, in words that say what (a key, or the chunk's id), and the
/// database is as it was. There is no file without those rows for a
/// state that names such chunks: the file of an older program is refused
/// like any other that leaves them out.
#[test]
fn a_file_that_does_not_give_exactly_the_bytes_its_state_names_is_refused_whole() {
    use psibase::files_format::{sha256, stored_chunk, REPLICATED};
    use psinode_native::fork_db::{NOT_A_CHUNK_ROW, NOT_A_NAMED_CHUNK};
    let source = bft_chain_with_a_change_pending();
    let state = StoreState::new();
    let whole = state.rows();
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02X}")).collect() };
    // What a load into a new database says of the whole file with one
    // change made to it.
    let changed = |change: &dyn Fn(&mut StoreRows)| -> Result<Vec<(Vec<u8>, Vec<u8>)>, String> {
        let mut rows = whole.clone();
        change(&mut rows);
        load_new_with_store(&source, &rows)
    };
    let at = |bytes: &[u8]| -> usize {
        let key = StoreState::data_key(bytes);
        whole
            .write_only
            .iter()
            .position(|row| row.0 == key)
            .unwrap()
    };
    let left_out = |count: usize, first: &[u8]| -> Result<Vec<(Vec<u8>, Vec<u8>)>, String> {
        Err(format!(
            "the snapshot leaves out the bytes of {count} of the chunks its state names; the first is {}",
            StoreState::id(first)
        ))
    };
    let not_named = |key: &[u8]| -> Result<Vec<(Vec<u8>, Vec<u8>)>, String> {
        Err(format!("{NOT_A_NAMED_CHUNK}{}", hex(key)))
    };
    let not_its_bytes = |bytes: &[u8], words: &str| -> Result<Vec<(Vec<u8>, Vec<u8>)>, String> {
        Err(format!(
            "the snapshot's bytes for chunk {} are not that chunk's: {words}",
            StoreState::id(bytes)
        ))
    };
    // The chunk whose bytes come first, in the order of the keys.
    let first = [&state.page, &state.plugin, &state.let_go]
        .into_iter()
        .min_by_key(|bytes| StoreState::data_key(bytes))
        .unwrap();

    // NO ROW OF THEM AT ALL: the file an older program made of this
    // state.
    assert_eq!(changed(&|rows| rows.write_only.clear()), left_out(3, first));
    // ONE LEFT OUT, each in turn: the one nothing holds any more too.
    for bytes in [&state.page, &state.plugin, &state.let_go] {
        assert_eq!(
            changed(&|rows| {
                rows.write_only.remove(at(bytes));
            }),
            left_out(1, bytes)
        );
    }
    // BYTES THAT ARE NOT THE CHUNK'S: a byte changed; a byte more, a byte
    // less (the length the state gives is asked first).
    assert_eq!(
        changed(&|rows| rows.write_only[at(&state.page)].1[69_999] ^= 1),
        not_its_bytes(&state.page, stored_chunk::WRONG_HASH)
    );
    assert_eq!(
        changed(&|rows| rows.write_only[at(&state.page)].1.push(0)),
        not_its_bytes(
            &state.page,
            "the state says it has 70000 bytes and these are 70001"
        )
    );
    assert_eq!(
        changed(&|rows| {
            rows.write_only[at(&state.plugin)].1.pop();
        }),
        not_its_bytes(
            &state.plugin,
            "the state says it has 15 bytes and these are 14"
        )
    );
    // The bytes of one chunk under the key of another.
    assert_eq!(
        changed(&|rows| rows.write_only[at(&state.plugin)].1 = state.let_go.clone()),
        not_its_bytes(
            &state.plugin,
            "the state says it has 15 bytes and these are 33"
        )
    );
    // A state whose row gives another size than the chunk's bytes have.
    assert_eq!(
        changed(&|rows| {
            let (key, row) = StoreState::small_row(&state.plugin, 16, 3, REPLICATED);
            let at = rows.service.iter().position(|row| row.0 == key).unwrap();
            rows.service[at].1 = row;
        }),
        not_its_bytes(
            &state.plugin,
            "the state says it has 16 bytes and these are 15"
        )
    );
    // A ROW THE STATE DOES NOT NAME, beside the three it names: bytes
    // that have the hash of their key and that the store never kept; the
    // bytes of the chunk a transaction can read; a row under another
    // service's key; a row under another number of the store; a key a
    // byte short, a byte long; a node's own row.
    let never = b"never stored".to_vec();
    let another_service = stored_chunk::data_key(StoreState::STORE + 1, &sha256(&state.page));
    let mut another_number = psio::to_key(&(StoreState::STORE, 101u16));
    another_number.extend_from_slice(&sha256(&state.page));
    let short = StoreState::data_key(&state.page)[..41].to_vec();
    let long = [&StoreState::data_key(&never)[..], &[0]].concat();
    for (what, key, value) in [
        (
            "bytes the store never kept",
            StoreState::data_key(&never),
            &never,
        ),
        (
            "the bytes of a chunk a transaction can read",
            StoreState::data_key(&state.objective),
            &state.objective,
        ),
        ("another service's key", another_service, &state.page),
        ("another number of the store", another_number, &state.page),
        ("a key one byte short", short, &state.page),
        ("a key one byte longer", long, &never),
        ("a node's own row", vec![1], &vec![2]),
    ] {
        assert_eq!(
            changed(&|rows| {
                rows.write_only.push((key.clone(), value.clone()));
                rows.write_only.sort();
            }),
            not_named(&key),
            "{what}"
        );
    }
    // THE ORDER: the rows after those of `native`; two rows the other way
    // round; a row twice.
    assert_eq!(
        changed(&|rows| rows.after_native = true),
        Err("Databases are in the wrong order".to_string())
    );
    assert_eq!(
        changed(&|rows| rows.write_only.swap(0, 1)),
        Err("Keys must be inserted in increasing order".to_string())
    );
    assert_eq!(
        changed(&|rows| {
            let again = rows.write_only[2].clone();
            rows.write_only.push(again);
        }),
        Err("Keys must be inserted in increasing order".to_string())
    );
    // A STATE THE STORE DID NOT WRITE: a row in its table of chunks that
    // is not a chunk's. Nothing is taken on a guess of what it names.
    let (cut_key, cut_row) = StoreState::small_row(&never, never.len(), 1, REPLICATED);
    assert_eq!(
        changed(&|rows| {
            rows.service
                .push((cut_key.clone(), cut_row[..cut_row.len() - 1].to_vec()));
            rows.service.sort();
        }),
        Err(format!("{NOT_A_CHUNK_ROW}{}", hex(&cut_key)))
    );

    // OVER A DATABASE THAT HOLDS A STATE: a refused file leaves its rows
    // as they were (`load_with_store` compares them), those of the
    // write-only database too.
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    assert_eq!(
        load_with_store(&system_context, &source, &whole),
        Ok(whole.write_only.clone())
    );
    let mut spoiled = whole.clone();
    spoiled.write_only[at(&state.page)].1[0] ^= 1;
    assert_eq!(
        load_with_store(&system_context, &source, &spoiled),
        not_its_bytes(&state.page, stored_chunk::WRONG_HASH)
    );
    let mut without = whole.clone();
    without.write_only.clear();
    assert_eq!(
        load_with_store(&system_context, &source, &without),
        left_out(3, first)
    );
    assert_eq!(state_rows(&system_context)[1], whole.write_only);
}

/// THE LIMITS OF A FILE'S STATE ARE HELD TO WHAT A BLOCK COULD HAVE
/// WRITTEN (doc/consensus/claims-build.md, 4.3). The rows of a snapshot
/// file are stored as the file has them, with no service's write: the
/// two rows of limits among them, those for services and those for
/// proofs, are held to the check of that write, each as the bytes the
/// file has, before anything of the file is kept. A file that fails is
/// refused in the words of the check, and the database is as it was.
///
/// The file is the one of the test above (the state of block 6 of a
/// chain, signed by two of its producers, who have no key) with rows of
/// limits added to its state.
#[test]
fn a_file_whose_state_holds_limits_no_block_could_have_written_is_refused() {
    use psibase::{WasmConfigRow, PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE};
    let source = bft_chain_with_a_change_pending();
    let key = |table| psio::to_key(&WasmConfigRow::key(table));
    let row = |change: &dyn Fn(&mut WasmConfigRow)| {
        let mut row = WasmConfigRow::default();
        change(&mut row);
        psio::to_pssz(&row)
    };
    // The number of the head a load gives, or what the file is refused
    // with.
    let load = |more: &[(Vec<u8>, Vec<u8>)]| -> Result<u32, String> {
        let dir = tempfile::tempdir().unwrap();
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        let mut notes = Vec::new();
        let result = psinode::load_snapshot::load_snapshot(
            &system_context,
            &file_inside_a_change_with_rows(&source, &[], more),
            &mut notes,
        );
        let database = Database::new(shared.clone(), shared.get_head());
        let _session = database.start_read().unwrap();
        let status: Option<StatusRow> = database
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap();
        match result {
            Ok(loaded) => {
                assert!(status.is_some());
                Ok(loaded.head.header.blockNum)
            }
            Err(refused) => {
                assert!(status.is_none(), "nothing of a refused file is kept");
                Err(refused.0)
            }
        }
    };
    let refused = |words: &str| {
        Err(format!(
            "Snapshot holds limits no block could have written: {words}"
        ))
    };
    // Rows a block could have written: both tables with the defaults of
    // the type (for proofs that is 512 pages, the most their limits may
    // allow), the proofs' table at its own default, and each stack at its
    // floor.
    assert_eq!(
        load(&[
            (key(TRANSACTION_WASM_CONFIG_TABLE), row(&|_| ())),
            (key(PROOF_WASM_CONFIG_TABLE), row(&|_| ())),
        ]),
        Ok(6)
    );
    assert_eq!(
        load(&[(
            key(PROOF_WASM_CONFIG_TABLE),
            psio::to_pssz(&WasmConfigRow::default_for(PROOF_WASM_CONFIG_TABLE))
        )]),
        Ok(6)
    );
    // (513 pages: the limits for services may allow them)
    assert_eq!(
        load(&[(
            key(TRANSACTION_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_pages = 513)
        )]),
        Ok(6)
    );
    assert_eq!(
        load(&[
            (
                key(TRANSACTION_WASM_CONFIG_TABLE),
                row(&|r| r.vmOptions.max_stack_bytes = 24)
            ),
            (
                key(PROOF_WASM_CONFIG_TABLE),
                row(&|r| r.vmOptions.max_stack_bytes = 48)
            ),
        ]),
        Ok(6)
    );
    // Rows no block could have written.
    assert_eq!(
        load(&[(
            key(PROOF_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_stack_bytes = 0)
        )]),
        refused("wasm configuration: max_stack_bytes is 0, under its floor of 48"),
        "no stack for proofs"
    );
    assert_eq!(
        load(&[(
            key(PROOF_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_table_elements = 65_537)
        )]),
        refused("wasm configuration: max_table_elements is 65537, above its ceiling of 65536"),
        "a table over the ceiling of every table of limits, for proofs"
    );
    assert_eq!(
        load(&[(
            key(PROOF_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_table_elements = 8_193)
        )]),
        refused(
            "wasm configuration for proofs: max_table_elements is 8193, above its ceiling of 8192"
        ),
        "an element more than the limits for proofs may allow a table"
    );
    assert_eq!(
        load(&[(
            key(PROOF_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_pages = 513)
        )]),
        refused("wasm configuration for proofs: max_pages is 513, above its ceiling of 512"),
        "a page more than the limits for proofs may allow"
    );
    assert_eq!(
        load(&[(
            key(TRANSACTION_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_stack_bytes = 23)
        )]),
        refused("wasm configuration: max_stack_bytes is 23, under its floor of 24"),
        "a byte less stack for services than the entry of a transaction costs"
    );
    assert_eq!(
        load(&[(
            key(TRANSACTION_WASM_CONFIG_TABLE),
            row(&|r| r.numExecutionMemories = 0)
        )]),
        refused("numExecutionMemories too small for a service to run"),
        "no execution memory, for services"
    );
    // The first of the two that fails is the one that is said (the
    // limits for services are asked first).
    assert_eq!(
        load(&[
            (
                key(TRANSACTION_WASM_CONFIG_TABLE),
                row(&|r| r.numExecutionMemories = 65)
            ),
            (
                key(PROOF_WASM_CONFIG_TABLE),
                row(&|r| r.vmOptions.max_stack_bytes = 0)
            ),
        ]),
        refused("numExecutionMemories too big")
    );
    // Bytes that are no row of limits.
    assert_eq!(
        load(&[(key(PROOF_WASM_CONFIG_TABLE), vec![1, 2, 3])]),
        refused("WasmConfigRow has invalid format")
    );
}

/// THE LIMITS OF A STATE A PEER SENDS ARE HELD TO WHAT A BLOCK COULD HAVE
/// WRITTEN, as those of a file's state are (the test above;
/// doc/consensus/claims-build.md, 4.3, "Where limits are held"). The rows
/// of a snapshot that comes from a peer are stored as they come, with no
/// service's write (`ForkDb::add_to_snapshot`). The two rows of limits
/// among them are held to the check of that write where the snapshot is
/// applied (`ForkDb::apply_snapshot`): after its signatures and its
/// checksum, and before anything of the node is changed. A snapshot that
/// fails is refused in the words the file's loader has for it, and the
/// node is as it was: at its start, with nothing recorded.
///
/// The snapshot is the one of
/// `a_node_that_joins_from_a_snapshot_has_the_first_block_and_the_producer_changes`
/// (the state of block 10 of a chain, signed by two of its producers,
/// who have no key) with rows of limits added to its state; the checksum
/// its producers signed is that of the state with those rows.
#[test]
fn a_peers_snapshot_whose_state_holds_limits_no_block_could_have_written_is_refused() {
    use psibase::{WasmConfigRow, PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE};
    let source = bft_chain(None, 12);
    let headers = headers_for_a_new_node(&source);
    let key = |table| psio::to_key(&WasmConfigRow::key(table));
    let row = |change: &dyn Fn(&mut WasmConfigRow)| {
        let mut row = WasmConfigRow::default();
        change(&mut row);
        psio::to_pssz(&row)
    };
    // The number of the head the node has after it was given the
    // snapshot, or what the snapshot was refused with.
    let given = |more: &[(Vec<u8>, Vec<u8>)]| -> Result<u32, String> {
        let (_dir, chain, result) = join_with_rows(&source, &headers, 10, more, &[], None);
        match result {
            Ok(_) => Ok(chain.get_head().blockNum),
            Err(refused) => {
                // (nothing of a refused snapshot is the node's)
                nothing_recorded(&chain);
                Err(refused)
            }
        }
    };
    let refused = |words: &str| {
        Err(format!(
            "Snapshot holds limits no block could have written: {words}"
        ))
    };
    // Rows a block could have written: both tables with the defaults of
    // the type (for proofs that is 512 pages, the most their limits may
    // allow), the proofs' table at its own default, each stack at its
    // floor, and 513 pages for services.
    assert_eq!(
        given(&[
            (key(TRANSACTION_WASM_CONFIG_TABLE), row(&|_| ())),
            (key(PROOF_WASM_CONFIG_TABLE), row(&|_| ())),
        ]),
        Ok(10)
    );
    assert_eq!(
        given(&[(
            key(PROOF_WASM_CONFIG_TABLE),
            psio::to_pssz(&WasmConfigRow::default_for(PROOF_WASM_CONFIG_TABLE))
        )]),
        Ok(10)
    );
    assert_eq!(
        given(&[
            (
                key(TRANSACTION_WASM_CONFIG_TABLE),
                row(&|r| {
                    r.vmOptions.max_stack_bytes = 24;
                    r.vmOptions.max_pages = 513;
                })
            ),
            (
                key(PROOF_WASM_CONFIG_TABLE),
                row(&|r| r.vmOptions.max_stack_bytes = 48)
            ),
        ]),
        Ok(10)
    );
    // Rows no block could have written.
    assert_eq!(
        given(&[(
            key(PROOF_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_stack_bytes = 0)
        )]),
        refused("wasm configuration: max_stack_bytes is 0, under its floor of 48"),
        "no stack for proofs"
    );
    assert_eq!(
        given(&[(
            key(PROOF_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_pages = 513)
        )]),
        refused("wasm configuration for proofs: max_pages is 513, above its ceiling of 512"),
        "a page more than the limits for proofs may allow"
    );
    assert_eq!(
        given(&[(
            key(TRANSACTION_WASM_CONFIG_TABLE),
            row(&|r| r.vmOptions.max_stack_bytes = 23)
        )]),
        refused("wasm configuration: max_stack_bytes is 23, under its floor of 24"),
        "a byte less stack for services than the entry of a transaction costs"
    );
    assert_eq!(
        given(&[(
            key(TRANSACTION_WASM_CONFIG_TABLE),
            row(&|r| r.numExecutionMemories = 0)
        )]),
        refused("numExecutionMemories too small for a service to run"),
        "no execution memory, for services"
    );
    // The first of the two that fails is the one that is said (the
    // limits for services are asked first).
    assert_eq!(
        given(&[
            (
                key(TRANSACTION_WASM_CONFIG_TABLE),
                row(&|r| r.numExecutionMemories = 65)
            ),
            (
                key(PROOF_WASM_CONFIG_TABLE),
                row(&|r| r.vmOptions.max_stack_bytes = 0)
            ),
        ]),
        refused("numExecutionMemories too big")
    );
    // Bytes that are no row of limits.
    assert_eq!(
        given(&[(key(PROOF_WASM_CONFIG_TABLE), vec![1, 2, 3])]),
        refused("WasmConfigRow has invalid format")
    );
}

/// `consensus` with these limits for proofs: those of a table with no
/// row, changed by `change`.
fn with_limits(
    mut consensus: Consensus,
    change: &dyn Fn(&mut psibase::WasmConfigRow),
) -> Consensus {
    let mut row = psibase::WasmConfigRow::default();
    change(&mut row);
    consensus.wasmConfig = psibase::BlockHeaderWasmConfig {
        numExecutionMemories: row.numExecutionMemories,
        vmOptions: row.vmOptions,
    };
    consensus
}

/// THE LIMITS THE CONSENSUS OF A FILE'S STATE ANNOUNCES ARE HELD TO WHAT
/// A BLOCK COULD HAVE WRITTEN, where the two rows of limits are
/// (doc/consensus/claims-build.md, 4.3, "Where limits are held"): those of
/// the consensus in office and those of a change that is pending at the
/// file's block, each as a change from the limits a chain starts with,
/// before anything of the file is kept.
///
/// The limits of a change that is still pending at the file's block are
/// the case that matters. The headers of the file are followed, and a
/// header's limits are asked where its change ends; a change that has not
/// ended was asked by nothing until the node wrote the state as its own,
/// after it had written its own rows of the file.
///
/// The file is the one of the tests above with other headers: block 5
/// announces a change of the verify services' side (the limits alone, the
/// producers as they are), and block 6, the file's block, is inside it.
/// The headers are made here by hand, since no node that follows a chain
/// takes a block that announces such limits.
#[test]
fn a_file_whose_consensus_announces_limits_no_block_could_have_written_is_refused() {
    let source = bft_chain_with_a_change_pending();
    let producers = || consensus(true, &["a", "b", "c", "d"]);
    // The number of the head a load gives, or what the file is refused
    // with. `in_office`: what block 2 announces; `pending`: what block 5
    // announces.
    let load = |in_office: Consensus, pending: Consensus| -> Result<u32, String> {
        let mut joint = JointConsensus::default();
        let mut second = source.header(2).clone();
        joint.next = Some(PendingConsensus {
            consensus: in_office.clone(),
            blockNum: 2,
        });
        second.newConsensus = Some(in_office.clone());
        second.consensusState = consensus_state_hash(&joint);
        let joint = JointConsensus {
            current: in_office,
            next: Some(PendingConsensus {
                consensus: pending.clone(),
                blockNum: 5,
            }),
        };
        let mut fifth = source.header(5).clone();
        fifth.newConsensus = Some(pending);
        fifth.consensusState = consensus_state_hash(&joint);
        let mut sixth = source.header(6).clone();
        sixth.previous = psibase::block_id(&fifth);
        sixth.consensusState = consensus_state_hash(&joint);
        let file = file_of_a_state([&second, &fifth, &sixth], joint, &[], &[]);

        let dir = tempfile::tempdir().unwrap();
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        let own_rows = || {
            let mut rows = 0;
            shared
                .kv_scan_subjective(
                    &shared.create_writer(),
                    DbId::NativeSubjective,
                    &[],
                    |_, _| rows += 1,
                )
                .unwrap();
            rows
        };
        let before = own_rows();
        let mut notes = Vec::new();
        let result = psinode::load_snapshot::load_snapshot(&system_context, &file, &mut notes);
        let database = Database::new(shared.clone(), shared.get_head());
        let _session = database.start_read().unwrap();
        let status: Option<StatusRow> = database
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap();
        match result {
            Ok(loaded) => {
                assert!(status.is_some());
                assert!(own_rows() > before, "the node's own rows of the file");
                Ok(loaded.head.header.blockNum)
            }
            Err(refused) => {
                assert!(status.is_none(), "nothing of a refused file is kept");
                assert_eq!(
                    own_rows(),
                    before,
                    "the node's own rows of a refused file: {}",
                    refused.0
                );
                Err(refused.0)
            }
        }
    };
    let refused = |words: &str| {
        Err(format!(
            "Snapshot holds limits no block could have written: {words}"
        ))
    };
    // Limits a block could have written, in office and pending: the file
    // is taken.
    assert_eq!(
        load(producers(), with_wasm_config(producers(), 7)),
        Ok(6),
        "a change of the limits that a block could have written"
    );
    assert_eq!(
        load(
            with_wasm_config(producers(), 7),
            with_limits(producers(), &|r| r.vmOptions.max_stack_bytes = 48)
        ),
        Ok(6),
        "in office and pending"
    );
    // A CHANGE THAT IS PENDING at the file's block.
    assert_eq!(
        load(
            producers(),
            with_limits(producers(), &|r| r.vmOptions.max_stack_bytes = 0)
        ),
        refused("wasm configuration: max_stack_bytes is 0, under its floor of 48"),
        "pending: no stack"
    );
    assert_eq!(
        load(
            producers(),
            with_limits(producers(), &|r| r.vmOptions.max_pages = 513)
        ),
        refused("wasm configuration for proofs: max_pages is 513, above its ceiling of 512"),
        "pending: a page more than the limits for proofs may allow"
    );
    assert_eq!(
        load(
            producers(),
            with_limits(producers(), &|r| r.numExecutionMemories = 0)
        ),
        refused("numExecutionMemories too small for a service to run"),
        "pending: no execution memory"
    );
    // THE CONSENSUS IN OFFICE, with a change pending that has limits a
    // block could have written. (The header that announced these was
    // refused for them before, in the words of a header.)
    assert_eq!(
        load(
            with_limits(producers(), &|r| r.vmOptions.max_stack_bytes = 0),
            with_wasm_config(producers(), 7)
        ),
        refused("wasm configuration: max_stack_bytes is 0, under its floor of 48"),
        "in office: no stack"
    );
}

/// THE SAME OF A STATE A PEER SENDS: the limits the consensus of its
/// status row announces, in office and pending, are held where the two
/// rows of limits are (`ForkDb::apply_snapshot`), before anything of the
/// node is changed.
///
/// For a peer's snapshot nothing else asks them in time. The status row
/// comes as a row of the state, and the node wrote the state as its own
/// with the limits of the newest consensus asked only there, as the
/// node's own failure and after the node had taken the snapshot's block
/// for a block it holds; the limits in office of a state with a change
/// pending were asked by nothing.
#[test]
fn a_peers_snapshot_whose_consensus_announces_limits_no_block_could_have_written_is_refused() {
    let source = bft_chain(None, 12);
    let headers = headers_for_a_new_node(&source);
    let producers = || consensus(true, &["a", "b", "c", "e"]);
    // The number of the head the node has after it was given the
    // snapshot, or what the snapshot was refused with.
    let given = |in_office: Consensus, pending: Option<Consensus>| -> Result<u32, String> {
        let joint = JointConsensus {
            current: in_office,
            next: pending.map(|consensus| PendingConsensus {
                consensus,
                blockNum: 9,
            }),
        };
        let (_dir, chain, result) = join_with_state(&source, &headers, 10, joint, &[], &[], None);
        match result {
            Ok(_) => Ok(chain.get_head().blockNum),
            Err(refused) => {
                // (nothing of a refused snapshot is the node's)
                nothing_recorded(&chain);
                assert!(
                    chain
                        .get_state(&psibase::block_id(source.header(10)))
                        .is_none(),
                    "the snapshot's block is not one the node holds: {refused}"
                );
                Err(refused)
            }
        }
    };
    let refused = |words: &str| {
        Err(format!(
            "Snapshot holds limits no block could have written: {words}"
        ))
    };
    // Limits a block could have written: the snapshot is taken.
    assert_eq!(given(with_wasm_config(producers(), 7), None), Ok(10));
    assert_eq!(
        given(
            with_wasm_config(producers(), 7),
            Some(with_limits(producers(), &|r| r.vmOptions.max_stack_bytes = 48))
        ),
        Ok(10),
        "in office and pending"
    );
    // The consensus in office.
    assert_eq!(
        given(
            with_limits(producers(), &|r| r.vmOptions.max_stack_bytes = 0),
            None
        ),
        refused("wasm configuration: max_stack_bytes is 0, under its floor of 48"),
        "in office: no stack"
    );
    assert_eq!(
        given(
            with_limits(producers(), &|r| r.vmOptions.max_pages = 513),
            None
        ),
        refused("wasm configuration for proofs: max_pages is 513, above its ceiling of 512"),
        "in office: a page more than the limits for proofs may allow"
    );
    // A change that is pending.
    assert_eq!(
        given(
            producers(),
            Some(with_limits(producers(), &|r| r.vmOptions.max_stack_bytes = 0))
        ),
        refused("wasm configuration: max_stack_bytes is 0, under its floor of 48"),
        "pending: no stack"
    );
    // THE CONSENSUS IN OFFICE WHILE A CHANGE IS PENDING: the newest
    // consensus is the pending one, and its limits are ones a block could
    // have written.
    assert_eq!(
        given(
            with_limits(producers(), &|r| r.numExecutionMemories = 0),
            Some(with_wasm_config(producers(), 7))
        ),
        refused("numExecutionMemories too small for a service to run"),
        "in office, with a change pending: no execution memory"
    );
}

/// A SNAPSHOT FILE IS HELD TO THE DEPLOYMENT ROOT, AND REFUSED IN THE
/// PLAIN WORDS. A file whose head names a root that its state has no tree
/// for, and a file one of whose headers has no root, are each refused, in
/// the words of the check itself. They are not the words of the store's
/// failure ("deployment tree: ..."), which a node has for a state of its
/// own store: a file is somebody else's, and the program that loads one
/// says what is wrong with it and ends.
#[test]
fn a_file_is_held_to_the_deployment_root_and_refused_in_the_plain_words() {
    let refused = |source: &Script| {
        let dir = tempfile::tempdir().unwrap();
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        let mut notes = Vec::new();
        psinode::load_snapshot::load_snapshot(
            &system_context,
            &file_inside_a_change(source, &[]),
            &mut notes,
        )
        .err()
        .map(|refused| refused.0)
    };
    // The file as it is made is taken.
    assert_eq!(refused(&bft_chain_with_a_change_pending()), None);
    // The head (block 6) names a root; the state has no row of the tree.
    let mut source = bft_chain_with_a_change_pending();
    source.blocks[6 - 2].block.header.deploymentRoot = Some([8; 32].into());
    assert_eq!(
        refused(&source).as_deref(),
        Some("deployment directory disagrees with head commitment")
    );
    // A header of the block log (block 5) has no root.
    let mut source = bft_chain_with_a_change_pending();
    source.blocks[5 - 2].block.header.deploymentRoot = None;
    assert_eq!(
        refused(&source).as_deref(),
        Some("the header has no deploymentRoot")
    );
}

// ---- the consensus data stored under a block's id (gofractally/psibase#2503) ----

/// Four BFT producers; block 3 is irreversible and block 4 is the head.
fn bft_chain_with_block_4_at_the_head() -> Script {
    let mut s = Script::new();
    s.block(Next {
        new_consensus: Some(consensus(true, &["a", "b", "c", "d"])),
        ..commit(2)
    });
    s.block(commit(2));
    s.block(Next {
        aux: Some(confirm(3, &["a", "b", "c"], None)),
        ..commit(3)
    });
    assert_eq!(s.chain().commit_index(), 3);
    assert_eq!(s.chain().get_head_state().block_num(), 4);
    s.no_errors();
    s
}

/// Block `num` as the node gives it from its block log: the block, and as
/// its data the row under its id (`ForkDb::get_block_by_num`).
fn from_the_log(s: &mut Script, num: u32) -> SignedBlock {
    let mut block = s.blocks[num as usize - 2].clone();
    let id = psibase::block_id(&block.block.header);
    block.auxConsensusData = s.chain().get_block_data(&id).unwrap();
    block
}

fn give(node: &mut Script, block: &SignedBlock) -> Result<(), String> {
    node.harness
        .recv(
            PEER,
            Message::Block(BlockMessage {
                block: psio::pssz::Nested::unchecked(psio::to_pssz(block)),
            }),
        )
        .unwrap();
    if !node.harness.disconnected.is_empty() {
        return Err(format!("{:?}", node.harness.node.stats.last_peer_error));
    }
    Ok(())
}

/// A row under the id of a block the node holds, which the node did not
/// write from data it verified, is held to the check when the block
/// becomes irreversible: here a `BlockConfirm` of block 4 by one producer
/// of four. Block 4 becomes irreversible through block 5's confirm. The
/// row is removed, no light record is made of it, and a new node that is
/// given the blocks as this node's log has them takes them all.
#[test]
fn a_row_that_does_not_verify_is_removed_when_its_block_becomes_irreversible() {
    let old = ["a", "b", "c"];
    let mut s = bft_chain_with_block_4_at_the_head();
    let id4 = psibase::block_id(s.header(4));
    let planted = confirm(4, &["b"], None);
    s.chain().set_block_data(&id4, planted.clone()).unwrap();
    s.block(commit(3));
    s.block(Next {
        aux: Some(confirm(5, &old, None)),
        ..commit(5)
    });
    assert_eq!(s.chain().commit_index(), 5);
    assert_eq!(
        s.chain().get_block_data(&id4).unwrap(),
        None,
        "the row that was put under block 4"
    );
    assert_eq!(
        (s.chain().block_data_removed, s.chain().block_data_replaced),
        (1, 0)
    );
    assert_eq!(s.chain().light_record(DbId::BlockConfirm, 4).unwrap(), None);
    assert_eq!(
        s.chain().light_record(DbId::BlockConfirm, 5).unwrap(),
        Some(confirm(5, &old, None))
    );
    s.no_errors();
    let line = "the stored consensus data of block 4 does not verify; removed";
    assert_eq!(
        common::logged()
            .iter()
            .filter(|(_, _, text)| text.contains(line))
            .count(),
        1
    );

    // What a node is given from this node's log, and what it would have
    // been given had the row stayed.
    let served: Vec<SignedBlock> = (2..=6).map(|num| from_the_log(&mut s, num)).collect();
    assert_eq!(served[2].auxConsensusData, None);
    let mut fresh = Script::new();
    for block in &served {
        give(&mut fresh, block)
            .unwrap_or_else(|e| panic!("block {}: {e}", block.block.header.blockNum));
    }
    assert_eq!(fresh.chain().get_head_state().block_num(), 6);
    // (block 4 is irreversible there too: the confirm of block 5 came
    // with block 5 itself, and takes effect one block behind)
    assert!(fresh.chain().commit_index() >= 4);
    let mut other = Script::new();
    for block in &served[..2] {
        give(&mut other, block).unwrap();
    }
    // (Had the row stayed, block 4 would have gone out with it. A node
    // takes such a block without the data, gofractally/psibase#2504;
    // until that rule it refused the block and dropped the peer: "Not
    // enough confirmations".)
    let mut with_the_row = served[2].clone();
    with_the_row.auxConsensusData = Some(planted);
    give(&mut other, &with_the_row).unwrap();
    assert_eq!(held(&mut other, &with_the_row).unwrap().1, None);
    assert_eq!(other.harness.node.peers[0].data_failures, 1);
}

/// The row of a block that ends a change of the producers is the data
/// the block came with: a confirm of an EARLIER block (from its
/// `commitNum` on), by the producers before and after. Held to the check
/// again when the end becomes irreversible (as after a restart, when the
/// node no longer knows it verified the row), it passes and is kept, and
/// the record of the change is made with it.
#[test]
fn the_row_of_a_block_that_ends_a_change_is_kept() {
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    let mut s = bft_chain_with_a_change_pending();
    let of_6 = confirm(6, &old, Some(&new));
    s.block(Next {
        aux: Some(of_6.clone()),
        ..commit(6)
    });
    let id7 = psibase::block_id(s.header(7));
    assert_eq!(s.chain().commit_index(), 6);
    assert_eq!(
        s.chain().get_block_data(&id7).unwrap(),
        Some(of_6.clone()),
        "the data the end came with"
    );
    assert!(s.chain().verified_block_data.contains(&id7));
    s.chain().verified_block_data.clear();
    s.block(commit(6));
    s.block(Next {
        aux: Some(confirm(8, &new, None)),
        ..commit(8)
    });
    assert_eq!(s.chain().commit_index(), 8);
    assert_eq!(s.chain().get_block_data(&id7).unwrap(), Some(of_6));
    assert_eq!(
        (s.chain().block_data_removed, s.chain().block_data_replaced),
        (0, 0)
    );
    assert_eq!(s.change(5).end, 7);
    s.no_errors();
}

/// Data the node verified for a block replaces the row under its id. Two
/// confirms of one block that both verify are rarely the same bytes (each
/// holds the commits its maker counted): one replaces the other and
/// nothing is reported. A row that does not pass the check is reported
/// when it is replaced.
#[test]
fn verified_data_replaces_the_row_and_reports_only_a_row_that_does_not_verify() {
    let mut s = bft_chain_with_block_4_at_the_head();
    let id4 = psibase::block_id(s.header(4));
    let (one, other) = (
        confirm(4, &["a", "b", "c"], None),
        confirm(4, &["a", "b", "d"], None),
    );
    s.chain()
        .set_verified_block_data(&id4, one.clone())
        .unwrap();
    // (as after a restart: the node no longer knows it verified the row)
    s.chain().verified_block_data.clear();
    s.chain()
        .set_verified_block_data(&id4, other.clone())
        .unwrap();
    assert_eq!(s.chain().get_block_data(&id4).unwrap(), Some(other));
    assert_eq!(
        (s.chain().block_data_removed, s.chain().block_data_replaced),
        (0, 0)
    );

    s.chain().verified_block_data.clear();
    s.chain()
        .set_block_data(&id4, confirm(4, &["b"], None))
        .unwrap();
    s.chain()
        .set_verified_block_data(&id4, one.clone())
        .unwrap();
    assert_eq!(s.chain().get_block_data(&id4).unwrap(), Some(one));
    assert_eq!(
        (s.chain().block_data_removed, s.chain().block_data_replaced),
        (0, 1)
    );
    let line = "the stored consensus data of block 4 was not what this node verified; replaced";
    assert_eq!(
        common::logged()
            .iter()
            .filter(|(_, _, text)| text.contains(line))
            .count(),
        1
    );
}

/// In steady state (each block comes with the confirm of the block
/// before it) a row is written from data the node verified as it came,
/// and is not held to the check again: not when its block becomes
/// irreversible, and not at the commit after that one.
#[test]
fn a_row_the_node_verified_is_not_checked_again() {
    let old = ["a", "b", "c"];
    let mut s = bft_chain_with_block_4_at_the_head();
    let before = s.chain().block_data_checks.get();
    for num in 5..=12 {
        s.block(Next {
            aux: Some(confirm(num - 1, &old, None)),
            ..commit(num - 1)
        });
        assert_eq!(s.chain().commit_index(), num - 1);
    }
    assert_eq!(
        s.chain().block_data_checks.get() - before,
        0,
        "checks of a stored row over eight blocks"
    );
    assert_eq!(
        (s.chain().block_data_removed, s.chain().block_data_replaced),
        (0, 0)
    );
    for num in 4..=11 {
        assert_eq!(
            s.chain().light_record(DbId::BlockConfirm, num).unwrap(),
            Some(confirm(num, &old, None)),
            "block {num}"
        );
    }
    s.no_errors();
}

/// A block's confirm is in its light record only from a row that passed
/// the check: the row under the block that becomes irreversible in THIS
/// commit is settled before the record is written. Here a row the node
/// did not verify (as one from before a restart) lies under block 5 when
/// block 5 becomes irreversible, and nothing replaces it on the way.
#[test]
fn the_row_of_the_block_that_becomes_irreversible_now_is_settled_before_its_record() {
    let mut s = bft_chain_with_block_4_at_the_head();
    s.block(commit(3));
    let id5 = psibase::block_id(s.header(5));
    let planted = confirm(5, &["b"], None);
    s.chain().set_block_data(&id5, planted.clone()).unwrap();
    assert!(s.chain().commit(5).unwrap());
    assert_eq!(s.chain().commit_index(), 5);
    assert_eq!(
        s.chain().light_record(DbId::BlockConfirm, 5).unwrap(),
        None,
        "the record of block 5 has the row that was planted"
    );
    assert_eq!(s.chain().get_block_data(&id5).unwrap(), None);
    assert_eq!(
        (s.chain().block_data_removed, s.chain().block_data_replaced),
        (1, 0)
    );

    // And a row that passes is in the record, checked once.
    let mut s = bft_chain_with_block_4_at_the_head();
    s.block(commit(3));
    let id5 = psibase::block_id(s.header(5));
    let good = confirm(5, &["a", "b", "c"], None);
    s.chain().set_block_data(&id5, good.clone()).unwrap();
    let before = s.chain().block_data_checks.get();
    assert!(s.chain().commit(5).unwrap());
    assert_eq!(
        s.chain().light_record(DbId::BlockConfirm, 5).unwrap(),
        Some(good.clone())
    );
    s.block(commit(5));
    s.block(Next {
        aux: Some(confirm(6, &["a", "b", "c"], None)),
        ..commit(6)
    });
    assert_eq!(s.chain().commit_index(), 6);
    assert_eq!(s.chain().get_block_data(&id5).unwrap(), Some(good));
    assert_eq!(
        s.chain().block_data_checks.get() - before,
        1,
        "checks of the row of block 5"
    );
    assert_eq!(
        (s.chain().block_data_removed, s.chain().block_data_replaced),
        (0, 0)
    );
}

/// A row is removed only when the check ANSWERS no. Where the node could
/// not run the check (the engine, a timeout, work put off) the row stays
/// as it is, not as one the node verified: no light record is made of it,
/// and it is checked again at the next commit. A failure of the store
/// under the check stops the node as any failure of the store does.
#[cfg(feature = "crash-points")]
#[test]
fn a_row_the_node_could_not_check_is_left_and_checked_again() {
    use psinode_native::fork_db::block_data_fault;
    let old = ["a", "b", "c"];
    for kind in ["engine", "timeout", "deferred"] {
        let mut s = bft_chain_with_block_4_at_the_head();
        s.block(commit(3));
        let id4 = psibase::block_id(s.header(4));
        let row = confirm(4, &old, None);
        // (not data the node verified in this run: as a row from before
        // a restart)
        s.chain().set_block_data(&id4, row.clone()).unwrap();
        let before = s.chain().block_data_checks.get();
        block_data_fault::arm(kind, 1);
        assert!(s.chain().commit(5).unwrap(), "{kind}");
        assert_eq!(
            s.chain().get_block_data(&id4).unwrap(),
            Some(row.clone()),
            "{kind}: the row"
        );
        assert_eq!(
            (s.chain().block_data_removed, s.chain().block_data_replaced),
            (0, 0),
            "{kind}"
        );
        assert_eq!(s.chain().block_data_checks_put_off, 1, "{kind}");
        assert_eq!(
            s.chain().light_record(DbId::BlockConfirm, 4).unwrap(),
            None,
            "{kind}: a record from a row that was not checked"
        );
        assert_eq!(s.chain().store_failed(), None, "{kind}");
        // The next commit: the row is checked, passes, and its record is made.
        s.block(Next {
            aux: Some(confirm(5, &old, None)),
            ..commit(5)
        });
        s.block(Next {
            aux: Some(confirm(6, &old, None)),
            ..commit(6)
        });
        assert_eq!(s.chain().commit_index(), 6, "{kind}");
        assert_eq!(
            s.chain().get_block_data(&id4).unwrap(),
            Some(row.clone()),
            "{kind}"
        );
        assert_eq!(
            s.chain().light_record(DbId::BlockConfirm, 4).unwrap(),
            Some(row),
            "{kind}: the record after the row was checked"
        );
        assert_eq!(
            s.chain().block_data_checks.get() - before,
            2,
            "{kind}: checks of the row of block 4"
        );
        assert_eq!(
            (s.chain().block_data_removed, s.chain().block_data_replaced),
            (0, 0),
            "{kind}"
        );
        s.no_errors();
    }

    // The store fails under the check: the commit fails, the node is told
    // to stop, and the row is as it was.
    let mut s = bft_chain_with_block_4_at_the_head();
    s.block(commit(3));
    let id4 = psibase::block_id(s.header(4));
    let row = confirm(4, &old, None);
    s.chain().set_block_data(&id4, row.clone()).unwrap();
    block_data_fault::arm("store", 1);
    assert!(s.chain().commit(5).is_err());
    let (what, why) = s
        .chain()
        .store_failed()
        .cloned()
        .expect("the node was not told that its store failed");
    assert!(
        what.contains("block 4") && what.contains("its stored consensus data was not checked"),
        "{what}"
    );
    assert!(why.contains("the store fails"), "{why}");
    assert_eq!(s.chain().get_block_data(&id4).unwrap(), Some(row));
    assert_eq!(s.chain().block_data_removed, 0);
}

/// The same where a block arrives: data the node could not check is not
/// data that does not hold. The block is taken as it came, nothing is
/// stored or used from its data, the peer is not counted against and
/// stays. (The block that ends a change is not taken yet:
/// `an_end_of_a_change_whose_data_the_node_could_not_check_is_not_taken_yet`.)
#[cfg(feature = "crash-points")]
#[test]
fn data_the_node_could_not_check_as_its_block_arrives_is_not_bad_data() {
    use psinode_native::fork_db::block_data_fault;
    let old = ["a", "b", "c"];
    for kind in ["engine", "timeout", "deferred"] {
        // a block that does not end a change
        let mut s = bft_chain_with_block_4_at_the_head();
        let id4 = psibase::block_id(s.header(4));
        block_data_fault::arm(kind, 1);
        let block = s
            .try_block(Next {
                aux: Some(confirm(4, &old, None)),
                ..commit(4)
            })
            .unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert_eq!(
            held(&mut s, &block),
            Some((psio::to_pssz(&block), Some(confirm(4, &old, None)))),
            "{kind}: the block as the node holds it"
        );
        assert_eq!(s.harness.node.peers[0].data_failures, 0, "{kind}");
        assert_eq!(
            s.chain().get_block_data(&id4).unwrap(),
            None,
            "{kind}: a row from data that was not checked"
        );
        assert_eq!(s.chain().commit_index(), 3, "{kind}");
    }
}

/// The block that ends a change of the producers is never held without a
/// checked proof. When the node could not check the data it came with (a
/// failure of the node's own) the block is not taken yet: kept, not
/// executed, nothing stored from its data, the block the node's status
/// names as not executed; the peer is not counted against and stays. The
/// check is run again on the schedule of a block that could not be
/// executed, and when a block that builds on it arrives; once it has run
/// and holds the block is taken, with its data stored.
#[cfg(feature = "crash-points")]
#[test]
fn an_end_of_a_change_whose_data_the_node_could_not_check_is_not_taken_yet() {
    use psinode_native::fork_db::block_data_fault;
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    let _clock = psinode::clock::mock::install(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap(),
        1,
    );
    let seconds = |n| psinode::clock::mock::advance(std::time::Duration::from_secs(n));
    for (kind, faults, by_a_child) in [
        ("engine", 1, false),
        ("timeout", 1, false),
        ("deferred", 1, false),
        ("engine", 2, false),
        ("timeout", 2, false),
        ("engine", 1, true),
    ] {
        let what = format!("{kind}, {faults} failures, retried by a child: {by_a_child}");
        let mut s = bft_chain_with_a_change_pending();
        let id6 = psibase::block_id(s.header(6));
        let of_6 = confirm(6, &old, Some(&new));
        let not_taken = |s: &mut Script, id7: &Checksum256, attempts: u64| {
            assert!(
                s.harness.disconnected.is_empty(),
                "{what}: the peer is dropped: {:?}",
                s.harness.node.stats.last_peer_error
            );
            assert_eq!(s.harness.node.peers[0].data_failures, 0, "{what}");
            assert!(
                s.chain().get_state(id7).is_some(),
                "{what}: the block is not kept"
            );
            assert_eq!(
                *s.chain().get_head_state().block_id(),
                id6,
                "{what}: the head"
            );
            assert_eq!(
                s.chain().get_block_data(id7).unwrap(),
                None,
                "{what}: a row from data that was not checked"
            );
            assert!(!s.chain().verified_block_data.contains(id7), "{what}");
            let untaken = s
                .chain()
                .untaken()
                .map(|untaken| (untaken.id, untaken.attempts));
            assert_eq!(
                untaken,
                Some((*id7, attempts)),
                "{what}: the block the status names as not executed"
            );
            assert_eq!(s.chain().commit_index(), 4, "{what}");
        };
        block_data_fault::arm(kind, 1);
        // (the script takes a block that is not the head for a refusal)
        let refused = s
            .try_block(Next {
                aux: Some(of_6.clone()),
                ..commit(6)
            })
            .err();
        assert_eq!(
            refused.as_deref(),
            Some("block 7 is not the head"),
            "{what}"
        );
        let id7 = *s
            .chain()
            .untaken()
            .map(|untaken| &untaken.id)
            .unwrap_or_else(|| panic!("{what}: no block is named as not executed"));
        assert_eq!(s.chain().get_state(&id7).unwrap().block_num(), 7, "{what}");
        not_taken(&mut s, &id7, 1);
        // Too soon: nothing is tried.
        s.harness.node.on_deadline().unwrap();
        not_taken(&mut s, &id7, 1);
        if faults == 2 {
            block_data_fault::arm(kind, 1);
            seconds(2);
            s.harness.node.on_deadline().unwrap();
            not_taken(&mut s, &id7, 2);
        }
        // Whatever else asks for a fork switch, and whenever (a message
        // of a producer, a view change): the block is not executed
        // before the check of its data has run.
        seconds(3);
        s.chain().async_switch_fork(&mut |_, _| Ok(())).unwrap();
        not_taken(&mut s, &id7, faults);
        if by_a_child {
            // A block that builds on it arrives, a second after: the
            // check is run again, the block is taken, and then its child.
            seconds(1);
            s.previous = id7;
            s.previous_commit = 6;
            let child = s
                .try_block(commit(6))
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(
                *s.chain().get_head_state().block_id(),
                psibase::block_id(&child.block.header),
                "{what}"
            );
        } else {
            seconds(5);
            s.harness.node.on_deadline().unwrap();
            assert_eq!(
                *s.chain().get_head_state().block_id(),
                id7,
                "{what}: the block is not taken when the check can run"
            );
        }
        assert!(s.harness.disconnected.is_empty(), "{what}");
        assert_eq!(s.harness.node.peers[0].data_failures, 0, "{what}");
        assert!(
            s.chain().untaken().is_none(),
            "{what}: still named as not executed"
        );
        assert_eq!(
            s.chain().get_block_data(&id7).unwrap(),
            Some(of_6.clone()),
            "{what}: the row of the block"
        );
        assert!(
            s.chain()
                .get_state(&id7)
                .is_some_and(|state| state.revision.is_some()),
            "{what}: not executed"
        );
    }
}

/// The row under a block that never becomes irreversible goes with the
/// block: here the end of a change on a fork, stored with the data it
/// came with (which the node verified), when the chain passes the fork.
#[test]
fn the_row_of_a_block_on_a_fork_that_dies_goes_with_the_block() {
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    let mut maker = Script::new();
    maker.block(Next {
        new_consensus: Some(consensus(true, &["a", "b", "c", "d"])),
        ..commit(2)
    });
    maker.block(commit(2));
    maker.block(Next {
        aux: Some(confirm(3, &old, None)),
        ..commit(3)
    });
    maker.block(Next {
        aux: Some(confirm(4, &old, None)),
        new_consensus: Some(consensus(true, &["a", "b", "c", "e"])),
        ..commit(4)
    });
    let six = maker.block(commit(3));
    let of_6 = confirm(6, &old, Some(&new));
    let end = maker.block(Next {
        aux: Some(of_6.clone()),
        ..commit(6)
    });
    let (id6_fork, id7_fork) = (
        psibase::block_id(&six.block.header),
        psibase::block_id(&end.block.header),
    );

    // The node has the end of the change on its own block 6, with the
    // data that end came with (a confirm of block 5, which both have).
    let mut s = bft_chain_with_a_change_pending();
    let of_5 = confirm(5, &old, Some(&new));
    let own_end = s.block(Next {
        aux: Some(of_5.clone()),
        ..commit(5)
    });
    let (id6, id7) = (
        psibase::block_id(s.header(6)),
        psibase::block_id(&own_end.block.header),
    );
    assert_eq!(s.chain().commit_index(), 5);
    assert_eq!(
        s.chain().get_block_data(&id7).unwrap(),
        Some(of_5),
        "the data the end came with"
    );
    // The other block 6 is the one that becomes irreversible: the node's
    // own blocks 6 and 7 are a fork that died.
    give(&mut s, &six).unwrap();
    give(&mut s, &end).unwrap();
    assert_eq!(s.chain().commit_index(), 6);
    assert_eq!(s.chain().get_block_id(6).unwrap(), id6_fork);
    assert!(
        s.chain().get_state(&id7).is_none() && s.chain().get_state(&id6).is_none(),
        "the fork that died is still held"
    );
    assert_eq!(
        s.chain().get_block_data(&id7).unwrap(),
        None,
        "the row under the end of the fork that died"
    );
    // (the row of the end that lives stays)
    assert_eq!(s.chain().get_block_data(&id7_fork).unwrap(), Some(of_6));
}

// ---- the consensus data a block arrives with (gofractally/psibase#2504) ----

fn give_from(
    node: &mut Script,
    peer: psinode_net::PeerId,
    block: &SignedBlock,
) -> Result<(), String> {
    node.harness
        .recv(
            peer,
            Message::Block(BlockMessage {
                block: psio::pssz::Nested::unchecked(psio::to_pssz(block)),
            }),
        )
        .unwrap();
    if node.harness.disconnected.contains(&peer) {
        return Err(format!("{:?}", node.harness.node.stats.last_peer_error));
    }
    Ok(())
}

fn held(node: &mut Script, block: &SignedBlock) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    let id = psibase::block_id(&block.block.header);
    node.chain().get(&id).unwrap().map(|stored| {
        (
            (*stored.packed).clone(),
            stored.block.auxConsensusData.clone(),
        )
    })
}

/// The held copy of `block` is the block without data: the record of the
/// block's and the signature's bytes as they came.
fn held_without_data(node: &mut Script, block: &SignedBlock, what: &str) {
    let came = psio::to_pssz(block);
    let (packed, aux) =
        held(node, block).unwrap_or_else(|| panic!("{what}: the block is not held"));
    assert_eq!(aux, None, "{what}");
    assert_eq!(
        packed,
        psibase::packed_signed_block_without_data(&came).unwrap(),
        "{what}"
    );
    assert_eq!(
        psibase::packed_signed_block_block_bytes(&packed).unwrap(),
        psibase::packed_signed_block_block_bytes(&came).unwrap(),
        "{what}: the block's bytes"
    );
    let again: SignedBlock = psibase::exact_pssz(&packed).unwrap();
    assert_eq!(again.signature, block.signature, "{what}: the signature");
    assert_eq!(
        packed,
        psio::to_pssz(&SignedBlock {
            auxConsensusData: None,
            ..block.clone()
        }),
        "{what}"
    );
}

/// E3, E4 of the scenario list (SNAPSHOT-AND-BLOCKLOG.md): the block that
/// ends a change, when the node no longer holds the state of the block
/// its data names. The data is checked all the same, against the end
/// block's own two sets. Made up: the block is not taken from that peer
/// (not kept, not marked invalid) and the peer is dropped. True, from
/// another peer: taken, and the data kept under the end block.
#[test]
fn the_data_of_an_end_block_is_checked_when_the_block_it_names_is_let_go() {
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    let of_5 = confirm(5, &old, Some(&new));
    // The end block: block 7, which commits block 5 and carries its confirm.
    let mut maker = bft_chain_with_a_change_pending();
    let end = maker.block(Next {
        aux: Some(of_5.clone()),
        signature: &[1, 2, 3],
        ..commit(5)
    });
    let id7 = psibase::block_id(&end.block.header);

    let mut s = bft_chain_with_a_change_pending();
    s.harness.connect(1).unwrap();
    s.chain().commit(6).unwrap();
    s.chain().gc().unwrap();
    let id5 = psibase::block_id(s.header(5));
    assert!(
        s.chain().get_state(&id5).is_none(),
        "the state of block 5 is still held"
    );

    let made_up = SignedBlock {
        auxConsensusData: Some(confirm(5, &["b"], Some(&new))),
        ..end.clone()
    };
    let refused = give_from(&mut s, PEER, &made_up).expect_err("an end block with made-up data");
    assert!(refused.contains("Not enough confirmations"), "{refused}");
    assert_eq!(held(&mut s, &end), None, "the block was kept");
    assert_eq!(s.chain().get_block_data(&id7).unwrap(), None);

    give_from(&mut s, 1, &end).unwrap();
    assert_eq!(
        held(&mut s, &end),
        Some((psio::to_pssz(&end), Some(of_5.clone()))),
        "held as it came"
    );
    assert_eq!(*s.chain().get_head_state().block_id(), id7);
    assert_eq!(s.chain().get_block_data(&id7).unwrap(), Some(of_5));
    s.no_errors();
}

/// An end block on a fork that is not the best chain, whose data is a
/// true confirm of its own ancestor at a number where the best chain has
/// another block: the id the confirm is checked over is taken from the
/// end block's own ancestry, and the block is taken.
#[test]
fn the_data_of_an_end_block_on_a_fork_names_a_block_of_its_fork() {
    let old = ["a", "b", "c"];
    let new = ["a", "b", "e"];
    let fork = |s: &mut Script| {
        s.block(Next {
            new_consensus: Some(consensus(true, &["a", "b", "c", "d"])),
            ..commit(2)
        });
        s.block(commit(2));
        s.block(Next {
            aux: Some(confirm(3, &old, None)),
            ..commit(3)
        });
        s.block(Next {
            aux: Some(confirm(4, &old, None)),
            new_consensus: Some(consensus(true, &["a", "b", "c", "e"])),
            ..commit(4)
        });
    };
    // The fork: block 6 with a signature the best chain's block 6 has
    // not... the header must differ, so it commits block 3 where the
    // best chain's commits block 4.
    let mut maker = Script::new();
    fork(&mut maker);
    let six = maker.block(commit(3));
    let of_6 = confirm(6, &old, Some(&new));
    let end = maker.block(Next {
        aux: Some(of_6.clone()),
        ..commit(6)
    });
    let (id6_fork, id7) = (
        psibase::block_id(&six.block.header),
        psibase::block_id(&end.block.header),
    );

    // The node's chain is one block longer when the fork comes.
    let mut s = bft_chain_with_a_change_pending();
    let id6 = psibase::block_id(s.header(6));
    assert_ne!(id6, id6_fork);
    let best = s.block(commit(4));
    give(&mut s, &six).unwrap();
    assert_eq!(
        *s.chain().get_head_state().block_id(),
        psibase::block_id(&best.block.header),
        "the fork became the best chain before its end came"
    );
    assert_eq!(s.chain().get_block_id(6).unwrap(), id6);
    give(&mut s, &end).unwrap();
    assert_eq!(
        held(&mut s, &end),
        Some((psio::to_pssz(&end), Some(of_6.clone())))
    );
    assert_eq!(s.chain().get_block_data(&id7).unwrap(), Some(of_6));
    let state = s.chain().get_state(&id7).cloned().unwrap();
    assert_eq!(
        psinode::snapshot::ancestor_id(s.chain(), &state, 6).unwrap(),
        id6_fork
    );
    assert_eq!(
        psinode::snapshot::ancestor_id(s.chain(), &state, 5).unwrap(),
        psibase::block_id(s.header(5))
    );
    assert_eq!(
        psinode::snapshot::ancestor_id(s.chain(), &state, 2).unwrap(),
        psibase::block_id(s.header(2))
    );
}

#[test]
fn the_counts_of_a_block_confirm_are_read_from_its_bytes() {
    let counts =
        |bytes: Vec<u8>| psinode::snapshot::confirm_counts(&bytes).map_err(|e| e.to_string());
    assert_eq!(counts(confirm(4, &["a", "b", "c"], None)), Ok((4, 3, None)));
    assert_eq!(
        counts(confirm(9, &["a"], Some(&["a", "b", "c", "d", "e"]))),
        Ok((9, 1, Some(5)))
    );
    assert_eq!(counts(confirm(7, &[], Some(&[]))), Ok((7, 0, Some(0))));
    assert!(counts(vec![1; 3]).is_err());
}

/// O2, O4, H2, the size refusals and the count: a block that does not
/// end a change is taken whatever its data is. Data that does not hold
/// is dropped: the copy the node holds and sends on has none, and the
/// block's and the signature's bytes are as they came. The peer is not
/// dropped, until it has sent such data more than 16 times.
#[test]
fn an_ordinary_block_is_taken_without_data_that_does_not_hold() {
    let old = ["a", "b", "c"];
    let mut s = bft_chain_with_block_4_at_the_head();
    let id4 = psibase::block_id(s.header(4));
    let failures = |s: &Script| s.harness.node.peers[0].data_failures;
    let cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "O2: a confirm of block 4 by one producer",
            confirm(4, &["b"], None),
        ),
        ("O4: bytes that are no BlockConfirm", vec![1; 64]),
        (
            "O4: a confirm of a block before the block's commitNum",
            confirm(2, &old, None),
        ),
        (
            "more signatures than the set has producers",
            confirm(4, &["a", "b", "c", "d", "e"], None),
        ),
        ("data larger than a node sends on", vec![0; (1 << 20) + 1]),
    ];
    let mut first = None;
    for (count, (what, aux)) in cases.into_iter().enumerate() {
        let block = s
            .try_block(Next {
                aux: Some(aux),
                signature: &[1, 2, 3],
                ..commit(3)
            })
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        held_without_data(&mut s, &block, what);
        assert_eq!(s.chain().get_block_data(&id4).unwrap(), None, "{what}");
        assert_eq!(s.chain().commit_index(), 3, "{what}");
        assert_eq!(failures(&s), count as u32 + 1, "{what}");
        first.get_or_insert(block);
    }
    let lines: Vec<String> = common::logged()
        .into_iter()
        .map(|(_, _, text)| text)
        .collect();
    for line in [
        "the consensus data of block 5 does not verify and is not used: Not enough confirmations",
        "the consensus data of block 7 does not verify and is not used: blockNum out of range",
        "the consensus data of block 8 has more signatures than the producers it is checked against",
        "the consensus data of block 9 is larger than a node sends on",
    ] {
        assert!(lines.iter().any(|text| text.contains(line)), "not logged: {line}");
    }
    // H2: a block the node holds without data comes again with data that
    // does not hold: the held copy stays, and the peer.
    let first = first.unwrap();
    for again in 6..=16 {
        give(&mut s, &first).unwrap_or_else(|e| panic!("time {again}: {e}"));
        assert_eq!(failures(&s), again);
        held_without_data(&mut s, &first, "H2");
    }
    // the seventeenth time
    let dropped = give(&mut s, &first).expect_err("data that does not verify, once more");
    assert!(
        dropped.contains("this peer sent consensus data that does not verify too many times"),
        "{dropped}"
    );
    assert_eq!(s.chain().get_head_state().block_num(), 9);
    s.no_errors();
}

/// S2: on a chain of one BFT producer a block with made-up data is taken
/// without it, and what is irreversible still moves by the header.
#[test]
fn a_one_producer_block_is_taken_without_data_that_does_not_hold() {
    let mut s = Script::new();
    s.block(Next {
        new_consensus: Some(consensus(true, &["a"])),
        ..commit(2)
    });
    s.block(commit(2));
    s.block(commit(3));
    assert_eq!(s.chain().commit_index(), 3);
    let block = s.block(Next {
        aux: Some(confirm(4, &["b"], None)),
        ..commit(4)
    });
    held_without_data(&mut s, &block, "S2");
    assert_eq!(s.chain().commit_index(), 4);
    let id4 = psibase::block_id(s.header(4));
    assert_eq!(s.chain().get_block_data(&id4).unwrap(), None);
    assert_eq!(s.harness.node.peers[0].data_failures, 1);
}

/// F1, F2: a block passes through a node that has let go of the block its
/// data names (it cannot check the data: it uses none of it, keeps none,
/// and sends the block on as it came) to a node that holds that block.
/// True data moves that node's irreversible block; made-up data is
/// dropped there, and the node that passed it on is not.
#[test]
fn data_a_relay_cannot_check_is_checked_by_the_node_that_can() {
    let old = ["a", "b", "c"];
    for (what, aux, moves) in [
        ("F1", confirm(4, &old, None), true),
        ("F2", confirm(4, &["b"], None), false),
    ] {
        let mut relay = bft_chain_with_block_4_at_the_head();
        relay.block(commit(3));
        let id4 = psibase::block_id(relay.header(4));
        let mut follower = Script::new();
        for block in relay.blocks.clone() {
            give(&mut follower, &block).unwrap();
        }
        assert_eq!(follower.chain().commit_index(), 3);
        relay.chain().commit(5).unwrap();
        relay.chain().gc().unwrap();
        assert!(
            relay.chain().get_state(&id4).is_none(),
            "{what}: the relay holds the state of block 4"
        );
        let before = relay.chain().get_block_data(&id4).unwrap();

        let block = relay.block(Next {
            aux: Some(aux.clone()),
            signature: &[1, 2, 3],
            ..commit(4)
        });
        let (sent_on, relay_aux) = held(&mut relay, &block).unwrap();
        assert_eq!(
            (&sent_on, &relay_aux),
            (&psio::to_pssz(&block), &Some(aux.clone())),
            "{what}: the relay's copy is not as it came"
        );
        assert_eq!(
            relay.chain().get_block_data(&id4).unwrap(),
            before,
            "{what}: the relay stored something"
        );
        assert_eq!(relay.harness.node.peers[0].data_failures, 0, "{what}");

        let relayed: SignedBlock = psibase::exact_pssz(&sent_on).unwrap();
        give(&mut follower, &relayed)
            .unwrap_or_else(|e| panic!("{what}: the follower dropped the relay: {e}"));
        assert_eq!(follower.chain().get_head_state().block_num(), 6, "{what}");
        if moves {
            assert_eq!(follower.chain().commit_index(), 4, "{what}");
            assert_eq!(
                follower.chain().get_block_data(&id4).unwrap(),
                Some(aux),
                "{what}"
            );
            assert_eq!(held(&mut follower, &block).unwrap().1, relay_aux, "{what}");
        } else {
            assert_eq!(follower.chain().commit_index(), 3, "{what}");
            assert_eq!(
                follower.chain().get_block_data(&id4).unwrap(),
                None,
                "{what}"
            );
            held_without_data(&mut follower, &block, what);
            assert_eq!(follower.harness.node.peers[0].data_failures, 1, "{what}");
        }
    }
}
