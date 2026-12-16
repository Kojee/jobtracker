//! MCP over streamable HTTP: an rmcp `ServerHandler` that exposes the generic `mcp::Tool` registry and the
//! skill prompts. Tools run in `spawn_blocking` (the core is synchronous).

use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData, GetPromptRequestParams,
    GetPromptResponse, GetPromptResult, Implementation, ListPromptsResult, ListToolsResult, PaginatedRequestParams,
    PromptArgument, PromptMessage, Role, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{RoleServer, ServerHandler};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

const INSTRUCTIONS: &str = "Job application tracker. Tools read and write the local tracker database \
    (companies, positions, comments, saved answers, captures, profile, CVs): anything the app can do. The prompts \
    (scan, match, skills, profile, tailor, prep) describe the daily workflows step by step. Every write returns a \
    change_id: undo_change reverts it, list_changes shows recent ones. Deleted positions stay out of scans; for a \
    posting the user does not want, prefer status not_interested over deleting it.";

/// The MCP handler. Holds the tool and prompt lists so tests can inject their own.
#[derive(Clone)]
pub struct McpHandler {
    core: mcp::Core,
    tools: Arc<Vec<mcp::Tool>>,
    prompts: Arc<Vec<mcp::Prompt>>,
}

impl McpHandler {
    pub fn new(core: mcp::Core, tools: Vec<mcp::Tool>, prompts: Vec<mcp::Prompt>) -> Self {
        Self {
            core,
            tools: Arc::new(tools),
            prompts: Arc::new(prompts),
        }
    }

    /// Every registered tool and prompt (`mcp::tools()`, `mcp::prompts::prompts()`).
    pub fn with_registry(core: mcp::Core) -> Self {
        Self::new(core, mcp::tools(), mcp::prompts::prompts())
    }

    fn rmcp_tool(t: &mcp::Tool) -> rmcp::model::Tool {
        let schema = match &t.input_schema {
            Value::Object(m) => m.clone(),
            _ => {
                let mut m = serde_json::Map::new();
                m.insert("type".into(), Value::String("object".into()));
                m
            }
        };
        let tool = rmcp::model::Tool::new(t.name, t.description, schema);
        let mut hints = rmcp::model::ToolAnnotations::new();
        if t.hints.read_only {
            hints = hints.read_only(true);
        }
        if let Some(d) = t.hints.destructive {
            hints = hints.destructive(d);
        }
        if hints == rmcp::model::ToolAnnotations::new() {
            tool
        } else {
            tool.annotate(hints)
        }
    }

    fn rmcp_prompt(p: &mcp::Prompt) -> rmcp::model::Prompt {
        let args: Vec<PromptArgument> = p
            .arguments
            .iter()
            .map(|(name, description, required)| {
                PromptArgument::new(name.clone())
                    .with_description(description.clone())
                    .with_required(*required)
            })
            .collect();
        rmcp::model::Prompt::new(p.name, Some(p.description.clone()), (!args.is_empty()).then_some(args))
    }

    /// The streamable HTTP tower service to mount at `/mcp`. Stateless, JSON responses: every POST is answered
    /// on its own, so nothing breaks when the app restarts between agent calls.
    pub fn into_service(self, ct: CancellationToken) -> StreamableHttpService<McpHandler, NeverSessionManager> {
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_sse_keep_alive(None)
            .with_cancellation_token(ct);
        StreamableHttpService::new(
            move || Ok(self.clone()),
            Arc::new(NeverSessionManager::default()),
            config,
        )
    }
}

impl ServerHandler for McpHandler {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_prompts().build())
            .with_server_info(Implementation::new("jobtracker", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(
            self.tools.iter().map(Self::rmcp_tool).collect(),
        ))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let Some(tool) = self.tools.iter().find(|t| t.name == request.name).cloned() else {
            return Err(ErrorData::invalid_params(
                format!("unknown tool: {}", request.name),
                None,
            ));
        };
        let input = request.arguments.map(Value::Object).unwrap_or(Value::Null);
        let core = self.core.clone();
        let joined = tokio::task::spawn_blocking(move || (tool.handler)(&core, input)).await;
        let result = match joined {
            Ok(Ok(value)) => {
                let text = serde_json::to_string(&value)
                    .map_err(|e| ErrorData::internal_error(format!("serialising result: {e}"), None))?;
                CallToolResult::success(vec![ContentBlock::text(text)])
            }
            Ok(Err(e)) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(format!("tool {} failed: {e}", request.name))]),
        };
        Ok(result.into())
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        Ok(ListPromptsResult::with_all_items(
            self.prompts.iter().map(Self::rmcp_prompt).collect(),
        ))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        let Some(prompt) = self.prompts.iter().find(|p| p.name == request.name).cloned() else {
            return Err(ErrorData::invalid_params(
                format!("unknown prompt: {}", request.name),
                None,
            ));
        };
        let args = request.arguments.unwrap_or_default();
        let description = prompt.description.clone();
        let text = tokio::task::spawn_blocking(move || mcp::prompts::render(&prompt, &args))
            .await
            .map_err(|e| ErrorData::internal_error(format!("rendering prompt: {e}"), None))?;
        Ok(GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)])
            .with_description(description)
            .into())
    }
}
