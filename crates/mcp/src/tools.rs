use rmcp::ServerHandler;
use rmcp::model::{
    CacheScope, Implementation, ListToolsResult, PaginatedRequestParams, ServerCapabilities,
    ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer};

/// What a client talks to after its token was accepted.
///
/// There is no tool yet, and a client sees that in the empty list. T307 adds the first ones. Each of them finds the
/// [`Visitor`](tandem_runtime::Visitor) in the `http::request::Parts` of its request, and gives it to
/// [`AgentView::call`](tandem_runtime::AgentView::call).
#[derive(Clone)]
pub(crate) struct Tools;

impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        let can = ServerCapabilities::builder().enable_tools().build();
        ServerConfig::new(can)
            .with_server_info(Implementation::new("Tandem", env!("CARGO_PKG_VERSION")))
    }

    /// May not be kept: after an update of Tandem the same client has to find the new ones.
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::default()
            .with_ttl_ms(0)
            .with_cache_scope(CacheScope::Private))
    }
}
