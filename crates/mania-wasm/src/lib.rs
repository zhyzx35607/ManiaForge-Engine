use mania_difficulty::calculate;
use mania_linter::lint;
use mania_parser::parse;
use mania_patterns::classify;
use wasm_bindgen::prelude::*;

fn json<T: serde::Serialize>(value: &T) -> Result<String, JsValue> {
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
