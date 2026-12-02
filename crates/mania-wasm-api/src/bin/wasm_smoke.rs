use mania_wasm_api::{analyze_bytes, ErrorCode, API_VERSION, MAX_INPUT_BYTES};
fn main() {
    let valid = include_bytes!("../../fixtures/valid.osu");
    let a = analyze_bytes(API_VERSION, valid).expect("valid fixture");
    let b = analyze_bytes(API_VERSION, valid).expect("repeat fixture");
    assert_eq!(a, b, "output must be deterministic");
    assert!(std::str::from_utf8(&a).unwrap().contains("schema_version"));
    assert_eq!(
        analyze_bytes(API_VERSION, b"not a chart").unwrap_err().code,
        ErrorCode::InvalidChart
    );
    assert_eq!(
        analyze_bytes(API_VERSION, &vec![0; MAX_INPUT_BYTES + 1])
            .unwrap_err()
            .code,
        ErrorCode::InputTooLarge
    );
    println!(
        "WASM API smoke passed: deterministic valid output, malformed and over-limit rejection"
    );
}
