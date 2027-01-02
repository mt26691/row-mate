//! The clients that people use, as far as a test can: the one of `rmcp`, and the words of the protocol.

use rmcp::ClientLifecycleMode::{self, Discover, Initialize};
use rmcp::ClientServiceExt;
use rmcp::model::{ClientConfig, Implementation, ProtocolVersion};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;

use crate::support::{Heard, ask, good, open, request};

fn client(version: ProtocolVersion) -> ClientConfig {
    let mut client = ClientConfig::default();
    client.protocol_version = version;
    client.client_info = Implementation::new("a client", "1");
    client
}

#[tokio::test]
async fn a_client_of_either_version_is_answered() {
    let (_tandem, server, token) = open();
    let new = ProtocolVersion::V_2026_07_28;
    let versions: [(_, ClientLifecycleMode); 2] = [
        (ProtocolVersion::V_2025_11_25, Initialize),
        (
            new.clone(),
            Discover {
                preferred_versions: vec![new],
            },
        ),
    ];
    for (version, lifecycle) in versions {
        let address = format!("http://127.0.0.1:{}/mcp", server.port());
        let config = StreamableHttpClientTransportConfig::with_uri(address);
        let transport =
            StreamableHttpClientTransport::from_config(config.auth_header(token.expose()));
        let client = client(version.clone())
            .serve_with_lifecycle(transport, lifecycle)
            .await
            .unwrap();
        let about = client.peer_info().unwrap();
        assert_eq!(about.protocol_version, version);
        assert_eq!(about.server_info.as_ref().unwrap().name, "Tandem");
        // None is built, and a client must not be offered one that only refuses.
        assert_eq!(client.list_all_tools().await.unwrap(), []);
        client.cancel().await.unwrap();
    }
}

fn has_tools(heard: &Heard) -> bool {
    heard.status == 200 && heard.body.contains(r#""tools":[]"#)
}

/// Somebody who has not updated their client for a while. Nothing of an earlier request is needed, so a restart of Tandem
/// is not noticed.
#[tokio::test]
async fn older_versions_are_answered_without_a_session() {
    let (_tandem, server, token) = open();
    let port = server.port();
    for version in ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"] {
        let usual = good(port, &token);
        let begin = format!(
            r#"{{"jsonrpc":"2.0","id":0,"method":"initialize","params":{{"protocolVersion":"{version}","capabilities":{{}},"clientInfo":{{"name":"old","version":"1"}}}}}}"#
        );
        let (head, body) = usual.split_once("\r\n\r\n").unwrap();
        let length = |body: &str| format!("Content-Length: {}", body.len());
        let head = head.replace(&length(body), &length(&begin));
        let begun = ask(port, &format!("{head}\r\n\r\n{begin}")).await;
        assert_eq!(begun.status, 200, "{}", begun.body);
        let agreed = format!(r#""protocolVersion":"{version}""#);
        assert!(begun.body.contains(&agreed), "{}", begun.body);
        let has_session = |line: &String| line.starts_with("mcp-session-id");
        assert!(!begun.head.iter().any(has_session));

        let with_version = format!("MCP-Protocol-Version: {version}\r\nAccept");
        let heard = ask(port, &usual.replacen("Accept", &with_version, 1)).await;
        assert!(has_tools(&heard), "{version}: {heard:?}");
    }
    // Before there was such a line.
    assert!(has_tools(&ask(port, &good(port, &token)).await));
}

/// A known client that does something wrong learns what.
#[tokio::test]
async fn a_known_client_learns_what_is_wrong() {
    let (_tandem, server, token) = open();
    let port = server.port();
    let good = good(port, &token);
    let version = |version: &str| format!("MCP-Protocol-Version: {version}\r\nAccept");
    for (from, to, status) in [
        ("POST /mcp", "POST /".to_owned(), 404),
        ("POST /mcp", "POST /mcp/other".to_owned(), 404),
        ("POST", "GET".to_owned(), 405),
        ("POST", "DELETE".to_owned(), 405),
        ("POST", "OPTIONS".to_owned(), 405),
        ("POST", "TRACE".to_owned(), 405),
        (
            "application/json, text/event-stream",
            "text/html".to_owned(),
            406,
        ),
        (
            "Content-Type: application/json",
            "Content-Type: text/plain".to_owned(),
            415,
        ),
        ("Accept", version("1999-01-01"), 400),
        (r#"{"jsonrpc""#, r#"["jsonrpc""#.to_owned(), 400),
    ] {
        let heard = ask(port, &good.replacen(from, &to, 1)).await;
        assert_eq!(heard.status, status, "{to}: {heard:?}");
        assert!(!heard.body.is_empty() || status == 405, "{to}: {heard:?}");
    }
    let unknown = ask(port, &good.replacen("tools/list", "tools/lisp", 1)).await;
    assert!(unknown.body.contains("-32601"), "{unknown:?}");
    // And none of that has closed the port for anybody.
    assert_eq!(ask(port, &good).await.status, 200);
    assert_eq!(ask(port, &request(port, "")).await.status, 401);
}
