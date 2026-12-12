use exchange_margin_model::gen::*;
use exchange_margin_model::params::Params;
#[test]
fn smoke() {
    let t = std::time::Instant::now();
    let mut tot = (0, 0, 0);
    for seed in 0..20 {
        let r = random_run(Params::default(), seed, 5000, 64);
        tot = (tot.0 + r.applied, tot.1 + r.refused, tot.2 + r.batches);
        let mut names: Vec<&str> = r.soft.iter().map(|s| s.0).collect();
        names.sort();
        names.dedup();
        println!("seed {seed}: applied {} refused {} batches {} hard {:?} soft {:?} capped {}/{}", r.applied, r.refused, r.batches, r.hard, names, r.capped.len(), r.accruals);
        if let Some((h, i)) = &r.hard {
            let small = shrink(&Params::default(), seed, &r.actions[..=*i], h.split(':').next().unwrap(), false);
            println!("{}", witness(&Params::default(), seed, h, "", &small));
            panic!();
        }
    }
    println!("{tot:?} in {:?}", t.elapsed());
}
