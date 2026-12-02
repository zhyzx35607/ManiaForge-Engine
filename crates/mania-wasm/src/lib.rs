use mania_difficulty::{analyze, calculate, DifficultyConfig};
use mania_linter::lint;
use mania_parser::parse;
use mania_patterns::classify;
use serde::Serialize;
use std::slice;
use wasm_bindgen::prelude::*;

/// ABI v1 uses caller-owned buffers. No pointer returned by this module is retained.
pub const ABI_VERSION: u32 = 1;
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
pub const OK: i32 = 0;
pub const INVALID_ARGUMENT: i32 = 1;
pub const INVALID_CHART: i32 = 2;
pub const UNSUPPORTED_VERSION: i32 = 3;
pub const BUFFER_TOO_SMALL: i32 = 4;
pub const INPUT_TOO_LARGE: i32 = 5;
pub const OUTPUT_TOO_LARGE: i32 = 6;
pub const INTERNAL_ERROR: i32 = 7;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AbiInfo {
    pub abi_version: u32,
    pub struct_size: u32,
    pub max_input_bytes: u32,
    pub max_output_bytes: u32,
}

#[derive(Serialize)]
struct AnalysisResult {
    schema_version: u32,
    difficulty: mania_difficulty::Difficulty,
    analysis: mania_difficulty::Analysis,
    patterns: serde_json::Value,
    lint: serde_json::Value,
}

#[derive(Serialize)]
struct ErrorRecord<'a> {
    code: i32,
    message: &'a str,
}

pub fn analyze_json(input: &[u8]) -> Result<Vec<u8>, (i32, &'static str)> {
    if input.len() > MAX_INPUT_BYTES {
        return Err((INPUT_TOO_LARGE, "input exceeds 4194304 bytes"));
    }
    let source = std::str::from_utf8(input).map_err(|_| (INVALID_CHART, "input is not UTF-8"))?;
    let chart = parse(source).map_err(|_| (INVALID_CHART, "chart parsing failed"))?;
    let difficulty = calculate(&chart);
    let analysis = analyze(&chart, &DifficultyConfig::default())
        .map_err(|_| (INVALID_CHART, "chart analysis failed"))?;
    let patterns = serde_json::to_value(classify(&chart, 400))
        .map_err(|_| (INTERNAL_ERROR, "serialization failed"))?;
    let lint =
        serde_json::to_value(lint(&chart)).map_err(|_| (INTERNAL_ERROR, "serialization failed"))?;
    let bytes = serde_json::to_vec(&AnalysisResult {
        schema_version: 1,
        difficulty,
        analysis,
        patterns,
        lint,
    })
    .map_err(|_| (INTERNAL_ERROR, "serialization failed"))?;
    if bytes.len() > MAX_OUTPUT_BYTES {
        return Err((OUTPUT_TOO_LARGE, "output exceeds 16777216 bytes"));
    }
    Ok(bytes)
}

/// Returns ABI metadata.
///
/// # Safety
/// `out` must be null or point to writable storage for one `AbiInfo` value.
#[no_mangle]
pub unsafe extern "C" fn mania_abi_info(out: *mut AbiInfo) -> i32 {
    if out.is_null() {
        return INVALID_ARGUMENT;
    }
    out.write(AbiInfo {
        abi_version: ABI_VERSION,
        struct_size: std::mem::size_of::<AbiInfo>() as u32,
        max_input_bytes: MAX_INPUT_BYTES as u32,
        max_output_bytes: MAX_OUTPUT_BYTES as u32,
    });
    OK
}

/// Analyze length-delimited chart bytes. `written` always reports required output size
/// on success or buffer-too-small; `error` receives a stable error code. All buffers
/// belong to the caller and are valid only for the duration of this call.
///
/// # Safety
/// Each non-null pointer must be valid for the access implied by its length or type.
/// `input` must be readable for `input_len` bytes, `output` must be writable for
/// `output_capacity` bytes, and `written` and `error` must be writable. The input and
/// output regions must not overlap either metadata pointer.
#[no_mangle]
pub unsafe extern "C" fn mania_analyze_v1(
    version: u32,
    input: *const u8,
    input_len: usize,
    output: *mut u8,
    output_capacity: usize,
    written: *mut usize,
    error: *mut i32,
) -> i32 {
    if !written.is_null() {
        written.write(0);
    }
    if !error.is_null() {
        error.write(OK);
    }
    if version != ABI_VERSION {
        return set_error(error, UNSUPPORTED_VERSION);
    }
    if written.is_null()
        || error.is_null()
        || (input.is_null() && input_len != 0)
        || (output.is_null() && output_capacity != 0)
    {
        return set_error(error, INVALID_ARGUMENT);
    }
    if input_len > MAX_INPUT_BYTES {
        return set_error(error, INPUT_TOO_LARGE);
    }
    let input = if input_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(input, input_len)
    };
    let bytes = match analyze_json(input) {
        Ok(bytes) => bytes,
        Err((code, _)) => return set_error(error, code),
    };
    written.write(bytes.len());
    if output_capacity < bytes.len() {
        return set_error(error, BUFFER_TOO_SMALL);
    }
    if !bytes.is_empty() {
        slice::from_raw_parts_mut(output, bytes.len()).copy_from_slice(&bytes);
    }
    OK
}

/// Serialize the current structured error record as deterministic JSON into caller storage.
/// Returns BUFFER_TOO_SMALL and writes the required byte count when capacity is insufficient.
///
/// # Safety
/// `written` must point to writable `usize` storage. If `output` is non-null, it must
/// point to writable storage for `capacity` bytes. The output region must not overlap
/// `written`.
#[no_mangle]
pub unsafe extern "C" fn mania_error_v1(
    code: i32,
    output: *mut u8,
    capacity: usize,
    written: *mut usize,
) -> i32 {
    if written.is_null() || (output.is_null() && capacity != 0) {
        return INVALID_ARGUMENT;
    }
    let message = match code {
        OK => "success",
        INVALID_ARGUMENT => "invalid argument",
        INVALID_CHART => "invalid chart",
        UNSUPPORTED_VERSION => "unsupported ABI version",
        BUFFER_TOO_SMALL => "output buffer too small",
        INPUT_TOO_LARGE => "input exceeds 4194304 bytes",
        OUTPUT_TOO_LARGE => "output exceeds 16777216 bytes",
        _ => "internal error",
    };
    let bytes = match serde_json::to_vec(&ErrorRecord { code, message }) {
        Ok(v) => v,
        Err(_) => return INTERNAL_ERROR,
    };
    written.write(bytes.len());
    if capacity < bytes.len() {
        return BUFFER_TOO_SMALL;
    }
    if !bytes.is_empty() {
        slice::from_raw_parts_mut(output, bytes.len()).copy_from_slice(&bytes);
    }
    OK
}

unsafe fn set_error(error: *mut i32, code: i32) -> i32 {
    if !error.is_null() {
        error.write(code);
    }
    code
}

fn json<T: Serialize>(value: &T) -> Result<String, JsValue> {
    serde_json::to_string(value).map_err(|error| JsValue::from_str(&error.to_string()))
}

#[wasm_bindgen]
pub fn parse_chart(source: &str) -> Result<String, JsValue> {
    let chart = parse(source).map_err(|error| JsValue::from_str(&error.to_string()))?;
    json(&chart)
}
#[wasm_bindgen]
pub fn calculate_sr_pp(source: &str) -> Result<String, JsValue> {
    let chart = parse(source).map_err(|error| JsValue::from_str(&error.to_string()))?;
    json(&calculate(&chart))
}
#[wasm_bindgen]
pub fn pattern_breakdown(source: &str, window_ms: i64) -> Result<String, JsValue> {
    let chart = parse(source).map_err(|error| JsValue::from_str(&error.to_string()))?;
    json(&classify(&chart, window_ms))
}
#[wasm_bindgen]
pub fn lint_chart(source: &str) -> Result<String, JsValue> {
    let chart = parse(source).map_err(|error| JsValue::from_str(&error.to_string()))?;
    json(&lint(&chart))
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHART: &[u8] = b"osu file format v14\n[General]\nMode: 3\n[Difficulty]\nCircleSize: 4\n[HitObjects]\n64,192,100,1,0\n";
    #[test]
    fn abi_sizes_errors_and_determinism() {
        unsafe {
            let mut info = AbiInfo::default();
            assert_eq!(mania_abi_info(&mut info), OK);
            assert_eq!(info.abi_version, ABI_VERSION);
            let mut required = 0usize;
            let mut error = 0i32;
            assert_eq!(
                mania_analyze_v1(
                    1,
                    CHART.as_ptr(),
                    CHART.len(),
                    std::ptr::null_mut(),
                    0,
                    &mut required,
                    &mut error
                ),
                BUFFER_TOO_SMALL
            );
            assert!(required > 0);
            let mut first = vec![0; required];
            assert_eq!(
                mania_analyze_v1(
                    1,
                    CHART.as_ptr(),
                    CHART.len(),
                    first.as_mut_ptr(),
                    first.len(),
                    &mut required,
                    &mut error
                ),
                OK
            );
            let mut second = vec![0; required];
            assert_eq!(
                mania_analyze_v1(
                    1,
                    CHART.as_ptr(),
                    CHART.len(),
                    second.as_mut_ptr(),
                    second.len(),
                    &mut required,
                    &mut error
                ),
                OK
            );
            assert_eq!(first, second);
            assert_eq!(
                mania_analyze_v1(
                    2,
                    CHART.as_ptr(),
                    CHART.len(),
                    first.as_mut_ptr(),
                    first.len(),
                    &mut required,
                    &mut error
                ),
                UNSUPPORTED_VERSION
            );
            assert_eq!(error, UNSUPPORTED_VERSION);
            assert_eq!(
                mania_analyze_v1(
                    1,
                    b"broken".as_ptr(),
                    6,
                    first.as_mut_ptr(),
                    first.len(),
                    &mut required,
                    &mut error
                ),
                INVALID_CHART
            );
            assert_eq!(
                mania_analyze_v1(
                    1,
                    CHART.as_ptr(),
                    MAX_INPUT_BYTES + 1,
                    first.as_mut_ptr(),
                    first.len(),
                    &mut required,
                    &mut error
                ),
                INPUT_TOO_LARGE
            );
        }
    }
}
