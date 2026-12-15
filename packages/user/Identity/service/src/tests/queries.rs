use crate::{
    tables::{Attestation, AttestationStats},
    tests::helpers::test_helpers::{
        init_identity_svc, PartialAttestation, PartialAttestationStats,
    },
};
use psibase::account;

#[psibase::test_case(packages("Identity"))]
// ATTEST QUERY: verify first *high* confidence attestation is saved properly to table
pub fn test_attestation_queries(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let svc = init_identity_svc(&chain);

    chain.new_account(account!("alice"))?;
    chain.new_account(account!("bob"))?;
    chain.new_account(account!("carol"))?;

    svc.from("carol").attest(account!("bob"), 76).get()?;
    svc.from("alice").attest(account!("carol"), 77).get()?;
    svc.from("alice").attest(account!("bob"), 75).get()?;

    // Each list is SORTED HERE by name before it is compared: a query answers in the order of
    // account numbers, which is not the order of the names.
    let by_names = |mut list: Vec<Attestation>| {
        list.sort_by_key(|a| (a.subject.to_string(), a.attester.to_string()));
        list
    };
    let all = by_names(svc.query::<Vec<Attestation>>("allAttestations"));
    let all_expected = vec![
        PartialAttestation::new("alice", "bob", 75),
        PartialAttestation::new("carol", "bob", 76),
        PartialAttestation::new("alice", "carol", 77),
    ];
    assert_eq!(&all_expected, &all);

    let mut all_stats = svc.query::<Vec<AttestationStats>>("allAttestationStats");
    all_stats.sort_by_key(|stats| stats.subject.to_string());
    let all_stats_expected = vec![
        PartialAttestationStats::new("bob", 2, 1),
        PartialAttestationStats::new("carol", 1, 1),
    ];
    assert_eq!(&all_stats_expected, &all_stats);

    let by_subject =
        by_names(svc.query::<Vec<Attestation>>(r#"attestationsBySubject(subject: "bob")"#));
    let by_subject_expected = vec![
        PartialAttestation::new("alice", "bob", 75),
        PartialAttestation::new("carol", "bob", 76),
    ];
    assert_eq!(&by_subject_expected, &by_subject);

    let by_subject_stats = svc
        .query::<Option<AttestationStats>>(r#"subjectStats(subject: "bob")"#)
        .unwrap();
    let by_subject_stats_expected = PartialAttestationStats::new("bob", 2, 1);
    assert!(by_subject_stats_expected == by_subject_stats);

    let by_attester =
        by_names(svc.query::<Vec<Attestation>>(r#"attestationsByAttester(attester: "alice")"#));
    let by_attester_expected = vec![
        PartialAttestation::new("alice", "bob", 75),
        PartialAttestation::new("alice", "carol", 77),
    ];
    assert_eq!(&by_attester_expected, &by_attester);

    Ok(())
}

#[psibase::test_case(packages("Identity"))]
// ATTEST QUERY: verify empty query responses are correct
pub fn test_empty_attestation_queries(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let svc = init_identity_svc(&chain);

    chain.new_account(account!("alice"))?;
    chain.new_account(account!("bob"))?;
    chain.new_account(account!("carol"))?;

    let response = svc.query::<Vec<Attestation>>("allAttestations");
    assert!(response.len() == 0);

    let response = svc.query::<Vec<AttestationStats>>("allAttestationStats");
    assert!(response.len() == 0);

    svc.from("carol").attest(account!("bob"), 76).get()?;
    svc.from("alice").attest(account!("carol"), 77).get()?;
    svc.from("alice").attest(account!("bob"), 75).get()?;

    let response = svc.query::<Vec<Attestation>>(r#"attestationsByAttester(attester: "bob")"#);
    assert!(response.len() == 0);

    let response = svc.query::<Vec<Attestation>>(r#"attestationsBySubject(subject: "alice")"#);
    assert!(response.len() == 0);

    let response = svc.query::<Option<AttestationStats>>(r#"subjectStats(subject: "alice")"#);
    assert!(response.is_none());

    Ok(())
}
