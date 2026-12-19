//! FWMD adaptation. The host supplies widths without scanning or copying installed fonts.
use std::sync::OnceLock;
pub static MEASURE: OnceLock<fn(&str, f32) -> f32> = OnceLock::new();
pub fn measure_text_width(text: &str, size: f32, _: &str) -> Option<f32> {
    Some(MEASURE.get()?(text, size))
}
pub fn average_char_width(family: &str, size: f32) -> Option<f32> {
    measure_text_width("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ",size,family).map(|v| v/52.)
}

