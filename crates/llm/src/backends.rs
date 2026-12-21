//! # evanalyzer_llm::backends
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The providers behind [`PipelineGenerator`](crate::PipelineGenerator):
//!
//! - [`claude::Claude`] - Anthropic's Messages API.
//! - [`openai::OpenAiCompatible`] - the chat completions API of OpenAI,
//!   which local servers speak too: llama.cpp (`llama-server`), Ollama,
//!   vLLM, LM Studio. Models from Hugging Face run through one of these.
//!
//! API keys come from the caller (user settings), never from environment
//! variables, and are never written to a log or a `Debug` output.

pub mod claude;
mod http;
pub mod openai;

/// What a shown request has in place of a picture's data: its size, not
/// the bytes.
pub(crate) fn placeholder(picture: &crate::Picture) -> String {
    format!(
        "<PNG {} × {} px, {} KB, not shown here>",
        picture.width,
        picture.height,
        picture.png.len().div_ceil(1024)
    )
}

/// A request as the user reads it ("What is sent"): where it goes, then
/// its body as indented JSON. The API key goes in a header: not shown.
pub(crate) fn shown(url: &str, body: &serde_json::Value) -> String {
    let json = serde_json::to_string_pretty(body).unwrap_or_default();
    format!("POST {url}\n\n{json}")
}

/// `bytes` in standard Base64 with padding, as both APIs take a picture.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_pads_like_the_standard() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(super::base64(&[0xFF, 0xFE, 0x00]), "//4A");
    }
}
