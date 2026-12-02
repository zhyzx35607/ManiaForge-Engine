use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

pub const API_VERSION: u32 = 1;
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    UnsupportedVersion,
    InputTooLarge,
    InvalidUtf8,
    InvalidChart,
    OutputTooLarge,
    Serialization,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiError {
    pub schema_version: u32,
    pub code: ErrorCode,
    pub message: String,
}
#[derive(Debug, Serialize)]
struct Response {
    schema_version: u32,
    chart: mania_parser::Chart,
    difficulty: serde_json::Value,
    analysis: serde_json::Value,
}

pub fn analyze_bytes(version: u32, input: &[u8]) -> Result<Vec<u8>, ApiError> {
    let fail = |code, message: &str| ApiError {
        schema_version: API_VERSION,
        code,
        message: message.into(),
    };
    if version != API_VERSION {
        return Err(fail(
            ErrorCode::UnsupportedVersion,
            "unsupported API version",
        ));
    }
    if input.len() > MAX_INPUT_BYTES {
        return Err(fail(
            ErrorCode::InputTooLarge,
            "input exceeds 4194304 bytes",
        ));
    }
    let source = std::str::from_utf8(input)
        .map_err(|_| fail(ErrorCode::InvalidUtf8, "input is not UTF-8"))?;
    let chart = mania_parser::parse(source)
        .map_err(|_| fail(ErrorCode::InvalidChart, "chart parsing failed"))?;
    let base = mania_wasm::analyze_json(input)
        .map_err(|_| fail(ErrorCode::InvalidChart, "chart analysis failed"))?;
    let analyzed: serde_json::Value = serde_json::from_slice(&base)
        .map_err(|_| fail(ErrorCode::Serialization, "analysis serialization failed"))?;
    let bytes = serde_json::to_vec(&Response {
        schema_version: API_VERSION,
        chart,
        difficulty: analyzed
            .get("difficulty")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
        analysis: analyzed
            .get("analysis")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    })
    .map_err(|_| fail(ErrorCode::Serialization, "response serialization failed"))?;
    if bytes.len() > MAX_OUTPUT_BYTES {
        return Err(fail(
            ErrorCode::OutputTooLarge,
            "output exceeds 16777216 bytes",
        ));
    }
    Ok(bytes)
}

#[wasm_bindgen]
pub fn analyze_chart_v1(source: &[u8]) -> Result<String, JsValue> {
    let bytes = analyze_bytes(API_VERSION, source).map_err(|e| {
        JsValue::from_str(
            &serde_json::to_string(&e).unwrap_or_else(|_| "{\"code\":\"serialization\"}".into()),
        )
    })?;
    String::from_utf8(bytes).map_err(|_| JsValue::from_str("response encoding failed"))
}

#[wasm_bindgen]
pub fn parse_chart_v1(source: &[u8]) -> Result<String, JsValue> {
    if source.len() > MAX_INPUT_BYTES {
        return Err(JsValue::from_str("input_too_large"));
    }
    let text = std::str::from_utf8(source).map_err(|_| JsValue::from_str("invalid_utf8"))?;
    let chart = mania_parser::parse(text).map_err(|_| JsValue::from_str("invalid_chart"))?;
    serde_json::to_string(&serde_json::json!({"schema_version": API_VERSION, "chart": chart}))
        .map_err(|_| JsValue::from_str("serialization"))
}
