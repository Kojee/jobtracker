use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use reqwest::blocking::Client;
use reqwest::StatusCode;
use serde_json::{json, Value};
use types::domain::{DocumentKind, QuestionAnswer};

use super::*;

const TOKEN: &str = "test-token";

struct Fixture {
    handle: ServerHandle,
    core: mcp::Core,
    data_dir: PathBuf,
    client: Client,
}

impl Fixture {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let data_dir = std::env::temp_dir().join(format!(
            "jobtracker-server-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        let core = mcp::Core::with_http(
            model::Db::open_in_memory().unwrap(),
            data_dir.clone(),
            Arc::new(mcp::NoHttp),
        );
        let handler = McpHandler::new(core.clone(), vec![echo_tool()], vec![sample_prompt()]);
        let handle = Server::start_with(core.clone(), 0, TOKEN.into(), handler).unwrap();
        Fixture {
            handle,
            core,
            data_dir,
            client: Client::new(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.handle.base_url())
    }

    fn get(&self, path: &str) -> reqwest::blocking::Response {
        self.client.get(self.url(path)).bearer_auth(TOKEN).send().unwrap()
    }

    fn json(&self, method: reqwest::Method, path: &str, body: Value) -> (StatusCode, Value) {
        let r = self
            .client
            .request(method, self.url(path))
            .bearer_auth(TOKEN)
            .json(&body)
            .send()
            .unwrap();
        let status = r.status();
        (status, r.json().unwrap_or(Value::Null))
    }

    fn rpc(&self, id: u64, method: &str, params: Value) -> Value {
        let r = self
            .client
            .post(self.url("/mcp"))
            .bearer_auth(TOKEN)
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-06-18")
            .json(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .send()
            .unwrap();
        let status = r.status();
        let body = r.text().unwrap();
        assert_eq!(status, StatusCode::OK, "{method}: {body}");
        // JSON response mode; tolerate an SSE frame just in case.
        let payload = body
            .lines()
            .find_map(|l| l.strip_prefix("data:"))
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .unwrap_or(body.trim());
        let v: Value = serde_json::from_str(payload).unwrap_or_else(|e| panic!("{method}: {e}: {body}"));
        assert_eq!(v["id"], id, "{v}");
        v
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data_dir);
    }
}

fn echo_tool() -> mcp::Tool {
    let handler: mcp::Handler = Arc::new(|_core, input| {
        if input.get("fail").and_then(Value::as_bool).unwrap_or(false) {
            return Err(types::Error::Invalid("asked to fail".into()));
        }
        Ok(json!({ "echo": input }))
    });
    mcp::Tool {
        name: "echo",
        description: "Echo the input back",
        input_schema: json!({ "type": "object", "properties": { "fail": { "type": "boolean" } } }),
        handler,
        hints: mcp::Hints::default(),
    }
}

fn sample_prompt() -> mcp::Prompt {
    mcp::Prompt {
        name: "tailor",
        description: "Tailor the CV".into(),
        arguments: vec![("position_id".into(), "Position id".into(), true)],
        text: "Tailor {{position_id}}".into(),
    }
}

fn company_and_position(core: &mcp::Core, url: &str) -> types::domain::Id {
    let co = model::companies::create(
        &core.db,
        &model::companies::NewCompany {
            name: "Acme".into(),
            ..Default::default()
        },
    )
    .unwrap();
    model::positions::create(
        &core.db,
        &model::positions::NewPosition {
            company_id: co.id,
            title: "Backend Engineer".into(),
            url: url.into(),
            ..Default::default()
        },
    )
    .unwrap()
    .id
}

fn cover_letter(core: &mcp::Core, position_id: types::domain::Id) -> types::domain::Document {
    model::documents::create(
        &core.db,
        &model::documents::NewDocument {
            kind: DocumentKind::CoverLetter,
            position_id: Some(position_id),
            is_base: false,
            based_on_id: None,
            source: "Dear Acme".into(),
        },
    )
    .unwrap()
}

#[test]
fn health_needs_no_token_everything_else_does() {
    let f = Fixture::new();
    let r = f.client.get(f.url("/health")).send().unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let v: Value = r.json().unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));

    for path in ["/api/positions/ready/", "/api/autofill/", "/api/documents/1/pdf/"] {
        let r = f.client.get(f.url(path)).send().unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{path}");
        let r = f.client.get(f.url(path)).bearer_auth("wrong").send().unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    let r = f.client.post(f.url("/mcp")).json(&json!({})).send().unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn cors_preflight_allows_the_extension() {
    let f = Fixture::new();
    let r = f
        .client
        .request(reqwest::Method::OPTIONS, f.url("/api/autofill/"))
        .header("Origin", "chrome-extension://abcdef")
        .header("Access-Control-Request-Method", "GET")
        .header("Access-Control-Request-Headers", "authorization")
        .send()
        .unwrap();
    assert!(r.status().is_success(), "{}", r.status());
    assert_eq!(
        r.headers()["access-control-allow-origin"].to_str().unwrap(),
        "chrome-extension://abcdef"
    );
    let r = f
        .client
        .request(reqwest::Method::OPTIONS, f.url("/api/autofill/"))
        .header("Origin", "https://evil.example")
        .header("Access-Control-Request-Method", "GET")
        .send()
        .unwrap();
    assert!(r.headers().get("access-control-allow-origin").is_none());
    assert!(is_local_origin("http://localhost:5173"));
    assert!(!is_local_origin("http://localhost.evil.com"));
}

#[test]
fn capture_post_writes_files_and_a_row() {
    let f = Fixture::new();
    let (status, v) = f.json(
        reqwest::Method::POST,
        "/api/captures/",
        json!({
            "url": "https://jobs.acme.test/careers/123",
            "title": "Careers",
            "html": "<html><body><h1>Backend Engineer</h1><p>Join us</p></body></html>",
        }),
    );
    assert_eq!(status, StatusCode::CREATED, "{v}");
    assert_eq!(v["status"], "pending");
    assert_eq!(v["url"], "https://jobs.acme.test/careers/123");
    assert!(v["company"].is_null());
    let html_path = PathBuf::from(v["html_path"].as_str().unwrap());
    let text_path = PathBuf::from(v["text_path"].as_str().unwrap());
    assert!(html_path.starts_with(f.data_dir.join("snapshots")), "{html_path:?}");
    let name = html_path.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("capture-jobs-acme-test-"), "{name}");
    assert!(std::fs::read_to_string(&html_path).unwrap().contains("<h1>"));
    assert!(std::fs::read_to_string(&text_path)
        .unwrap()
        .contains("Backend Engineer"));
    let rows = model::captures::list(&f.core.db, None).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].capture.id, v["id"].as_i64().unwrap());

    // Given text wins over the html conversion.
    let (status, v) = f.json(
        reqwest::Method::POST,
        "/api/captures/",
        json!({ "url": "https://x.test/", "html": "", "text": "plain text" }),
    );
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        std::fs::read_to_string(v["text_path"].as_str().unwrap()).unwrap(),
        "plain text"
    );

    let (status, v) = f.json(reqwest::Method::POST, "/api/captures/", json!({ "html": "<p>x</p>" }));
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(v["error"], "url and html/text required");
}

#[test]
fn autofill_without_a_match_returns_fields_and_no_documents() {
    let f = Fixture::new();
    model::answers::create(&f.core.db, "Why us?", "Because.").unwrap();
    let r = f.get("/api/autofill/?url=https%3A%2F%2Fnowhere.test%2Fjob");
    assert_eq!(r.status(), StatusCode::OK);
    let v: Value = r.json().unwrap();
    assert!(v["position"].is_null());
    assert!(v["fields"].is_object());
    assert!(v["fields"].get("email").is_some());
    assert!(v["fields"].get("full_name").is_some());
    assert_eq!(
        v["answers"],
        json!([{ "question": "Why us?", "answer": "Because.", "source": "saved" }])
    );
    assert!(v["documents"]["cv"].is_null());
    assert!(v["documents"]["cover_letter"].is_null());
}

#[test]
fn autofill_with_a_position_puts_its_answers_first_and_serves_the_pdf() {
    let f = Fixture::new();
    let pid = company_and_position(&f.core, "https://jobs.acme.test/backend");
    model::answers::create(&f.core.db, "Why us?", "Because.").unwrap();
    let answers = [QuestionAnswer {
        question: "Notice period?".into(),
        answer: "One month".into(),
    }];
    model::positions::mark_prepared(&f.core.db, pid, Some(&answers), None).unwrap();
    let letter = cover_letter(&f.core, pid);

    let v: Value = f.get(&format!("/api/autofill/?position={pid}")).json().unwrap();
    assert_eq!(v["position"]["id"], pid);
    assert_eq!(v["position"]["company"], "Acme");
    assert_eq!(v["position"]["prepared"], true);
    assert_eq!(v["position"]["tailored_cv"], false);
    assert_eq!(v["answers"][0]["source"], "position");
    assert_eq!(v["answers"][0]["question"], "Notice period?");
    assert_eq!(v["answers"][1]["source"], "saved");
    // Not compiled: no payload.
    assert!(v["documents"]["cover_letter"].is_null());

    // Same position found by its URL.
    let v: Value = f
        .get("/api/autofill/?url=https%3A%2F%2Fjobs.acme.test%2Fbackend")
        .json()
        .unwrap();
    assert_eq!(v["position"]["id"], pid);

    // PDF route: 404 until there is a PDF, then the file.
    let pdf_route = format!("/api/documents/{}/pdf/", letter.id);
    assert_eq!(f.get(&pdf_route).status(), StatusCode::NOT_FOUND);
    assert_eq!(f.get("/api/documents/9999/pdf/").status(), StatusCode::NOT_FOUND);
    let pdf = docs::pdf_path(&f.data_dir, letter.id);
    std::fs::create_dir_all(pdf.parent().unwrap()).unwrap();
    std::fs::write(&pdf, b"%PDF-1.4 fake").unwrap();
    let r = f.get(&pdf_route);
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["content-type"], "application/pdf");
    let disposition = r.headers()["content-disposition"].to_str().unwrap().to_string();
    assert!(disposition.starts_with("inline; filename=\""), "{disposition}");
    assert!(
        disposition.contains("Cover_Letter_Acme_Backend_Engineer.pdf"),
        "{disposition}"
    );
    assert_eq!(r.bytes().unwrap().as_ref(), b"%PDF-1.4 fake");
}

#[test]
fn positions_by_url_and_ready_queue() {
    let f = Fixture::new();
    let pid = company_and_position(&f.core, "https://jobs.acme.test/backend");
    let ready: Value = f.get("/api/positions/ready/").json().unwrap();
    assert_eq!(ready, json!([]));
    model::positions::mark_prepared(&f.core.db, pid, None, None).unwrap();
    let ready: Value = f.get("/api/positions/ready/").json().unwrap();
    assert_eq!(
        ready,
        json!([{ "id": pid, "company_name": "Acme", "title": "Backend Engineer" }])
    );

    let r = f.get("/api/positions/by-url/?url=https%3A%2F%2Fjobs.acme.test%2Fbackend");
    assert_eq!(r.status(), StatusCode::OK);
    let v: Value = r.json().unwrap();
    assert_eq!(v["id"], pid);
    assert_eq!(v["company_name"], "Acme");
    let r = f.get("/api/positions/by-url/?url=https%3A%2F%2Fother.test%2F");
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
}

#[test]
fn patch_to_applied_stamps_the_date_and_snapshots_documents() {
    let f = Fixture::new();
    let pid = company_and_position(&f.core, "https://jobs.acme.test/backend");
    let letter = cover_letter(&f.core, pid);
    let (status, v) = f.json(
        reqwest::Method::PATCH,
        &format!("/api/positions/{pid}/"),
        json!({ "status": "applied" }),
    );
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["status"], "applied");
    let today = chrono::Local::now().date_naive().format("%Y-%m-%d").to_string();
    assert_eq!(v["applied_at"], today);
    let revs = model::documents::list_revisions(&f.core.db, letter.id).unwrap();
    assert!(
        revs.iter().any(|r| r.sent && r.note == "sent with application"),
        "{revs:?}"
    );

    let (status, _) = f.json(
        reqwest::Method::PATCH,
        &format!("/api/positions/{pid}/"),
        json!({ "status": "nonsense" }),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = f.json(
        reqwest::Method::PATCH,
        "/api/positions/9999/",
        json!({ "status": "applied" }),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn mcp_round_trip_over_streamable_http() {
    let f = Fixture::new();
    let init = f.rpc(
        1,
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "0" },
        }),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "jobtracker", "{init}");
    assert_eq!(init["result"]["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(init["result"]["capabilities"]["tools"].is_object());
    assert!(init["result"]["capabilities"]["prompts"].is_object());

    // Clients send this notification right after initialize; it must be accepted without a body.
    let r = f
        .client
        .post(f.url("/mcp"))
        .bearer_auth(TOKEN)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-06-18")
        .json(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .send()
        .unwrap();
    assert!(r.status().is_success(), "{}", r.status());

    let list = f.rpc(2, "tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1, "{list}");
    assert_eq!(tools[0]["name"], "echo");
    assert_eq!(tools[0]["inputSchema"]["properties"]["fail"]["type"], "boolean");

    let call = f.rpc(3, "tools/call", json!({ "name": "echo", "arguments": { "x": 1 } }));
    let result = &call["result"];
    assert_ne!(result["isError"], true, "{call}");
    let text = result["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap(),
        json!({ "echo": { "x": 1 } })
    );

    let call = f.rpc(
        4,
        "tools/call",
        json!({ "name": "echo", "arguments": { "fail": true } }),
    );
    assert_eq!(call["result"]["isError"], true, "{call}");
    assert_eq!(call["result"]["content"][0]["text"], "invalid input: asked to fail");

    let unknown = f.rpc(5, "tools/call", json!({ "name": "nope", "arguments": {} }));
    assert!(unknown["error"].is_object(), "{unknown}");

    let prompts = f.rpc(6, "prompts/list", json!({}));
    let p = &prompts["result"]["prompts"][0];
    assert_eq!(p["name"], "tailor", "{prompts}");
    assert_eq!(p["description"], "Tailor the CV");
    assert_eq!(p["arguments"][0]["name"], "position_id");
    assert_eq!(p["arguments"][0]["required"], true);
}

#[test]
fn settings_are_created_once_and_stop_releases_the_port() {
    let db = model::Db::open_in_memory().unwrap();
    let (port, token) = ensure_settings(&db).unwrap();
    assert_eq!(port, DEFAULT_PORT);
    assert_eq!(token.len(), 64);
    assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(ensure_settings(&db).unwrap(), (port, token.clone()));
    assert_ne!(generate_token().unwrap(), token);

    model::settings::set(&db, PORT_SETTING, "0").unwrap();
    let core = mcp::Core::with_http(db, std::env::temp_dir(), Arc::new(mcp::NoHttp));
    let handle = Server::start_from_settings(core).unwrap();
    assert_eq!(handle.token, token);
    let addr = handle.addr;
    let health = Client::new().get(format!("http://{addr}/health")).send().unwrap();
    assert_eq!(health.status(), StatusCode::OK);
    Server::stop(handle);
    assert!(Client::new().get(format!("http://{addr}/health")).send().is_err());
}

#[test]
fn handle_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<ServerHandle>();
}
