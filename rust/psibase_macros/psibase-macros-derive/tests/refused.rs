#[test]
fn each_refusal_of_the_service_macros_says_its_sentence() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/refused/*.rs");
}
