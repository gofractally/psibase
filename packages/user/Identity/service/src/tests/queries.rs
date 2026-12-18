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

    // THE ORDER OF THE LISTS is the order of their index, which is by ACCOUNT NUMBER and not by the
    // alphabet or by time. The numbers, by the tree's Python coder (programs/psinode/tests/name.py; alice
    // and bob are also in doc/consensus/vectors/account-names.json):
    //   alice 0x09178f0000000000 < carol 0x4af8ec0000000000 < bob 0x5c5dc00000000000
    // so carol is before bob wherever the two are compared. Who attests whom is chosen so that the
    // three are in a different order by (subject, attester), by (attester, subject) and by time: a list
    // read from the wrong index, or in the order of writing, is seen.
    svc.from("bob").attest(account!("carol"), 76).get()?;
    svc.from("alice").attest(account!("bob"), 77).get()?;
    svc.from("alice").attest(account!("carol"), 75).get()?;

    // All of them: by (subject, attester).
    let all = svc.query::<Vec<Attestation>>("allAttestations");
    let all_expected = vec![
        PartialAttestation::new("alice", "carol", 75),
        PartialAttestation::new("bob", "carol", 76),
        PartialAttestation::new("alice", "bob", 77),
    ];
    assert_eq!(&all_expected, &all);

    // The stats: by subject.
    let all_stats = svc.query::<Vec<AttestationStats>>("allAttestationStats");
    let all_stats_expected = vec![
        PartialAttestationStats::new("carol", 2, 1),
        PartialAttestationStats::new("bob", 1, 1),
    ];
    assert_eq!(&all_stats_expected, &all_stats);

    // One subject's: by attester.
    let by_subject = svc.query::<Vec<Attestation>>(r#"attestationsBySubject(subject: "carol")"#);
    let by_subject_expected = vec![
        PartialAttestation::new("alice", "carol", 75),
        PartialAttestation::new("bob", "carol", 76),
    ];
    assert_eq!(&by_subject_expected, &by_subject);

    let by_subject_stats = svc
        .query::<Option<AttestationStats>>(r#"subjectStats(subject: "carol")"#)
        .unwrap();
    let by_subject_stats_expected = PartialAttestationStats::new("carol", 2, 1);
    assert!(by_subject_stats_expected == by_subject_stats);

    // One attester's: by subject.
    let by_attester = svc.query::<Vec<Attestation>>(r#"attestationsByAttester(attester: "alice")"#);
    let by_attester_expected = vec![
        PartialAttestation::new("alice", "carol", 75),
        PartialAttestation::new("alice", "bob", 77),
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
