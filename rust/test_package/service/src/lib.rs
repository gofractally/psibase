#[psibase::service_tables]
pub mod tables {
    #[table(name = "NumberTable", index = 0)]
    #[derive(
        Default,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Number {
        #[primary_key]
        pub n: u32,
    }
}

#[psibase::service(tables = "tables")]
#[allow(non_snake_case)]
mod service {
    use crate::tables::{Number, NumberTable};
    use psibase::Table;
    use std::ops::Bound;

    #[action]
    fn foo(value: i32) -> i32 {
        value
    }
    #[action]
    fn init() {}

    #[action]
    fn put(numbers: Vec<u32>) {
        let table = NumberTable::new();
        for n in numbers {
            table.put(&Number { n }).unwrap();
        }
    }

    fn bounds(lo: u32, lo_included: bool, hi: u32) -> (Bound<u32>, Bound<u32>) {
        let lo = if lo_included {
            Bound::Included(lo)
        } else {
            Bound::Excluded(lo)
        };
        (lo, Bound::Included(hi))
    }

    /// The rows of a range, read from the back.
    #[action]
    fn backward(lo: u32, lo_included: bool, hi: u32) -> Vec<u32> {
        NumberTable::read()
            .get_index_pk()
            .range(bounds(lo, lo_included, hi))
            .rev()
            .map(|r| r.n)
            .collect()
    }

    /// The rows of a range, read one from the front, one from the back, in turn.
    #[action]
    fn inward(lo: u32, lo_included: bool, hi: u32) -> Vec<u32> {
        let table = NumberTable::read();
        let index = table.get_index_pk();
        let mut it = index.range(bounds(lo, lo_included, hi));
        let mut out = Vec::new();
        loop {
            match it.next() {
                Some(r) => out.push(r.n),
                None => break,
            }
            match it.next_back() {
                Some(r) => out.push(r.n),
                None => break,
            }
        }
        out
    }
}

#[psibase::test_case(packages("TestPackage"))]
fn test_foo(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    assert_eq!(Wrapper::push(&chain).foo(42).get()?, 42);
    Ok(())
}

// gofractally/psibase#2358: a row at the included start of a range was not
// returned when the range was read from the back.
#[psibase::test_case(packages("TestPackage"))]
fn a_range_read_from_the_back(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    Wrapper::push(&chain).put(vec![1, 3, 5, 7, 9]).get()?;
    let back = |lo, inc, hi| Wrapper::push(&chain).backward(lo, inc, hi).get().unwrap();
    let inward = |lo, inc, hi| Wrapper::push(&chain).inward(lo, inc, hi).get().unwrap();

    assert_eq!(back(3, true, 7), [7, 5, 3]);
    assert_eq!(back(3, true, 3), [3]);
    assert_eq!(back(3, false, 7), [7, 5]);
    assert_eq!(back(3, false, 3), [] as [u32; 0]);
    assert_eq!(back(2, true, 8), [7, 5, 3]);
    assert_eq!(back(4, true, 4), [] as [u32; 0]);
    assert_eq!(back(0, true, 1), [1]);

    assert_eq!(inward(1, true, 9), [1, 9, 3, 7, 5]);
    assert_eq!(inward(3, true, 7), [3, 7, 5]);
    assert_eq!(inward(3, true, 5), [3, 5]);
    assert_eq!(inward(3, true, 3), [3]);
    assert_eq!(inward(3, false, 7), [5, 7]);
    Ok(())
}
