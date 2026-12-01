use mania_wasm::{
    mania_analyze_v1, mania_error_v1, AbiInfo, BUFFER_TOO_SMALL, INPUT_TOO_LARGE, INVALID_CHART,
    MAX_INPUT_BYTES, OK, UNSUPPORTED_VERSION,
};

const CHART: &[u8] = b"osu file format v14\n[General]\nMode: 3\n[Difficulty]\nCircleSize: 4\n[HitObjects]\n64,192,100,1,0\n";

unsafe fn invoke(version: u32, input: &[u8]) -> (i32, Vec<u8>) {
    let mut needed = 0usize;
    let mut error = 0i32;
    let code = mania_analyze_v1(
        version,
        input.as_ptr(),
        input.len(),
        std::ptr::null_mut(),
        0,
        &mut needed,
        &mut error,
    );
    if code != BUFFER_TOO_SMALL {
        return (code, Vec::new());
    }
    let mut output = vec![0; needed];
    let code = mania_analyze_v1(
        version,
        input.as_ptr(),
        input.len(),
        output.as_mut_ptr(),
        output.len(),
        &mut needed,
        &mut error,
    );
    output.truncate(needed);
    (code, output)
}

fn main() {
    unsafe {
        let mut info = AbiInfo::default();
        assert_eq!(mania_wasm::mania_abi_info(&mut info), OK);
        assert_eq!(info.abi_version, 1);
        let (code, a) = invoke(1, CHART);
        let (again, b) = invoke(1, CHART);
        assert_eq!((code, again), (OK, OK));
        assert_eq!(a, b, "serialization must be deterministic");
        assert!(std::str::from_utf8(&a).unwrap().contains("schema_version"));
        assert_eq!(invoke(1, b"not a chart").0, INVALID_CHART);
        assert_eq!(invoke(2, CHART).0, UNSUPPORTED_VERSION);
        let (oversized, _) = invoke(1, &vec![0; MAX_INPUT_BYTES + 1]);
        assert_eq!(oversized, INPUT_TOO_LARGE);
        let mut needed = 0;
        let mut error_json = vec![0; 64];
        assert_eq!(
            mania_error_v1(
                INVALID_CHART,
                error_json.as_mut_ptr(),
                error_json.len(),
                &mut needed
            ),
            OK
        );
        error_json.truncate(needed);
        assert_eq!(
            std::str::from_utf8(&error_json).unwrap(),
            r#"{"code":2,"message":"invalid chart"}"#
        );
        println!("ABI harness passed: valid deterministic output, malformed, oversized, unsupported version, structured error");
    }
}
