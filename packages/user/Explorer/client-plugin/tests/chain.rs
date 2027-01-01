use explorer_client_plugin::api::live::{Block, FORKS_KEPT, WINDOW};
use explorer_client_plugin::chain::Chain;

fn block(number: u32, branch: u8) -> Block {
    let mut id = vec![branch; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    Block {
        id,
        block_num: number,
        producer: if branch == 1 { "alice" } else { "carol" }.to_string(),
        time: 1_700_000_000 + number,
        ..Block::default()
    }
}

fn numbers(chain: &Chain) -> Vec<u32> {
    chain.recent().blocks.iter().map(|b| b.block_num).collect()
}

#[test]
fn the_window_holds_the_newest_blocks_and_no_more() {
    let mut chain = Chain::default();
    chain.append((2..=WINDOW + 10).map(|n| block(n, 1)).collect());
    let held = numbers(&chain);
    assert_eq!(held.len(), WINDOW as usize);
    assert_eq!((held[0], *held.last().unwrap()), (11, WINDOW + 10));
}

#[test]
fn older_blocks_go_before_the_ones_held_in_their_order() {
    let mut chain = Chain::default();
    chain.append(vec![block(8, 1), block(9, 1)]);
    chain.prepend(vec![block(5, 1), block(6, 1), block(7, 1)]);
    assert_eq!(numbers(&chain), [5, 6, 7, 8, 9]);
}

#[test]
fn a_block_with_another_id_at_a_height_that_was_held_is_a_fork() {
    let mut chain = Chain::default();
    chain.append((2..=9).map(|n| block(n, 1)).collect());
    chain.replace(&[block(7, 1), block(8, 2), block(9, 2)], 5_000);
    let recent = chain.recent();
    assert_eq!(numbers(&chain), [2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(recent.blocks[5], block(7, 1));
    assert_eq!(recent.blocks[6], block(8, 2));
    let said: Vec<(u32, u64)> = recent
        .forks
        .iter()
        .map(|f| (f.block_num, f.seen_at))
        .collect();
    assert_eq!(said, [(9, 5_000), (8, 5_000)]);
    assert_eq!(recent.forks[0].abandoned[0].id, block(9, 1).id);
    assert_eq!(recent.forks[0].abandoned[0].producer, "alice");
    assert_eq!(recent.forks[0].adopted.id, block(9, 2).id);
    assert_eq!(recent.forks[0].adopted.producer, "carol");
}

#[test]
fn a_height_the_chain_no_longer_has_is_dropped_and_is_no_fork() {
    let mut chain = Chain::default();
    chain.append((2..=9).map(|n| block(n, 1)).collect());
    chain.replace(&[block(6, 1), block(7, 1)], 5_000);
    assert_eq!(numbers(&chain), [2, 3, 4, 5, 6, 7]);
    assert!(chain.recent().forks.is_empty());
}

#[test]
fn the_newest_forks_are_kept_and_no_more() {
    let mut chain = Chain::default();
    chain.append((2..=200).map(|n| block(n, 1)).collect());
    chain.replace(&(51..=200).map(|n| block(n, 2)).collect::<Vec<_>>(), 5_000);
    let forks = chain.recent().forks;
    assert_eq!(forks.len(), FORKS_KEPT as usize);
    assert_eq!(
        (forks[0].block_num, forks.last().unwrap().block_num),
        (200, 101)
    );
    chain.replace(&[block(200, 3)], 6_000);
    let forks = chain.recent().forks;
    assert_eq!(forks.len(), FORKS_KEPT as usize);
    assert_eq!((forks[0].block_num, forks[0].seen_at), (200, 6_000));
    assert_eq!(forks[1].block_num, 200);
}
