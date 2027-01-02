//! The clients that people use, as far as a test can: the one of `rmcp`, and the words of the protocol.

use rmcp::ClientLifecycleMode::{self, Discover, Initialize};
use rmcp::ClientServiceExt;
use rmcp::model::{ClientConfig, Implementation, ProtocolVersion};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;

use crate::support::open;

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
