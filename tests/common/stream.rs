//! Observe content and timing from real HTTP event streams.
use futures::StreamExt;
pub fn chunk_contents(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(data) = line.strip_prefix("data: ") {
            let data = data.trim();
            if data == "[DONE]" {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                if let Some(c) = v["choices"][0]["delta"]["content"].as_str() {
                    out.push(c.to_string());
                }
            }
        }
    }
    out
}

pub async fn measure_chunk_offsets(resp: reqwest::Response) -> Vec<u64> {
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let start = std::time::Instant::now();
    let mut first: Option<u64> = None;
    let mut measured = Vec::new();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.unwrap();
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].to_string();
            buf.drain(..=pos);
            if let Some(data) = line.strip_prefix("data: ") {
                let data = data.trim();
                if data == "[DONE]" {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                    if v["choices"][0]["delta"]["content"].as_str().is_some() {
                        let ms = start.elapsed().as_millis() as u64;
                        let base = *first.get_or_insert(ms);
                        measured.push(ms - base);
                    }
                }
            }
        }
    }
    measured
}

pub async fn first_content_chunk_ms(
    client: &reqwest::Client,
    url: &str,
    ttft_override: Option<u32>,
) -> u64 {
    let start = std::time::Instant::now();
    let mut req = client.post(url).json(&serde_json::json!({
        "model": "GLM-5.2",
        "messages": [{"role": "user", "content": "hello world"}],
        "stream": true
    }));
    if let Some(ttft) = ttft_override {
        req = req.header("x-mockllm-ttft-ms", ttft.to_string());
    }
    let resp = req.send().await.unwrap();
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.unwrap();
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].to_string();
            buf.drain(..=pos);
            if let Some(data) = line.strip_prefix("data: ") {
                let data = data.trim();
                if data == "[DONE]" {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                    if v["choices"][0]["delta"]["content"].as_str().is_some() {
                        return start.elapsed().as_millis() as u64;
                    }
                }
            }
        }
    }
    start.elapsed().as_millis() as u64
}
