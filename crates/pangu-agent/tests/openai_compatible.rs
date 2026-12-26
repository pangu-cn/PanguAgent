use pangu_agent::{ChatRequest, OpenAiCompatibleProvider, Provider};
use pangu_budget::PricePerMtok;
use pangu_core::Message;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::test]
async fn openai_compatible_uses_local_tcp_mock_without_external_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let n = stream.read(&mut chunk).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = find_header_end(&buf) {
                let headers = String::from_utf8_lossy(&buf[..pos]).to_string();
                let len = headers
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                if buf.len() >= pos + 4 + len {
                    break;
                }
            }
        }
        let request = String::from_utf8_lossy(&buf);
        assert!(
            request.starts_with("POST /v1/chat/completions HTTP/1.1"),
            "{request}"
        );
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer test-key"));

        let body = serde_json::to_string(&serde_json::json!({
            "choices": [{ "message": { "role": "assistant", "content": null, "tool_calls": [{ "id": "call_1", "type": "function", "function": { "name": "read_file", "arguments": "{\"path\":\"Cargo.toml\"}" } }] } }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 7 }
        })).unwrap();
        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
        stream.write_all(response.as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
    });

    let provider = OpenAiCompatibleProvider::for_test(
        format!("http://{addr}/v1"),
        "mock-model",
        "test-key",
        PricePerMtok {
            input_usd: 1.0,
            output_usd: 2.0,
        },
        128_000,
    );
    let response = provider
        .chat(ChatRequest {
            model: "mock-model".into(),
            messages: vec![Message::system("s"), Message::user("u")],
            tools: Vec::new(),
            max_output_tokens: 100,
        })
        .await
        .unwrap();
    assert_eq!(response.usage.input_tokens, 12);
    assert_eq!(response.message.tool_calls.len(), 1);
    assert_eq!(response.message.tool_calls[0].name, "read_file");
    server.await.unwrap();
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}
