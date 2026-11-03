//! Extension API: the JSON routes the Chrome extension (`extension/popup.js`) calls. Ported from
//! `backend/tracker/views.py` (`CaptureViewSet.create`, `autofill`, `_document_payload`, `DocumentViewSet.pdf`,
//! `PositionViewSet.ready` / `perform_update`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use types::domain::{Document, DocumentKind, DocumentStatus, Id, PositionStatus};
use types::Error;

use crate::AppState;

/// Error response: `{"error": "..."}` with the status matching the `types::Error` variant.
pub(crate) struct ApiError(StatusCode, String);

impl ApiError {
    fn new(status: StatusCode, msg: impl Into<String>) -> Self {
        Self(status, msg.into())
    }
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        let status = match e {
            Error::NotFound(_) => StatusCode::NOT_FOUND,
            Error::Invalid(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self(status, e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type ApiResult<T> = Result<T, ApiError>;

/// Run synchronous core code off the async workers.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> types::Result<T> + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(ApiError::from)
}

fn to_json<T: serde::Serialize>(v: &T) -> types::Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::Other(e.to_string()))
}

// ------------------------------------------------------------------------------------------------ health

pub(crate) async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }))
}

// ---------------------------------------------------------------------------------------------- captures

#[derive(Debug, Default, Deserialize)]
pub(crate) struct CaptureIn {
    #[serde(default)]
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    html: String,
    #[serde(default)]
    text: Option<String>,
}

/// `services.write_snapshot_files`: `<data_dir>/snapshots/<yyyymmdd>/<slug>-<yyyymmdd-HHMMSS>.{html,txt}`.
fn write_snapshot_files(data_dir: &Path, prefix: &str, html: &str, text: &str) -> types::Result<(String, String)> {
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let dir = data_dir.join("snapshots").join(&ts[..8]);
    std::fs::create_dir_all(&dir)?;
    let slug: String = squash(&prefix.to_lowercase(), '-', |c| {
        c.is_ascii_lowercase() || c.is_ascii_digit()
    })
    .chars()
    .take(60)
    .collect();
    let hp = dir.join(format!("{slug}-{ts}.html"));
    let tp = dir.join(format!("{slug}-{ts}.txt"));
    std::fs::write(&hp, html)?;
    std::fs::write(&tp, text)?;
    let abs = |p: PathBuf| std::path::absolute(&p).unwrap_or(p).to_string_lossy().into_owned();
    Ok((abs(hp), abs(tp)))
}

/// Capture as `CaptureSerializer` returned it (`company` is the company id).
fn capture_json(item: &model::captures::CaptureItem) -> types::Result<Value> {
    let mut v = to_json(item)?;
    if let Value::Object(m) = &mut v {
        m.insert("company".into(), json!(item.capture.company_id));
    }
    Ok(v)
}

pub(crate) async fn create_capture(
    State(st): State<AppState>,
    body: Option<Json<CaptureIn>>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let input = body.map(|Json(b)| b).unwrap_or_default();
    let text = match input.text.as_deref() {
        Some(t) if !t.is_empty() => t.to_string(),
        _ => scrape::html_to_text(&input.html, &input.url, scrape::MAX_TEXT_CHARS),
    };
    if input.url.is_empty() || (input.html.is_empty() && text.is_empty()) {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "url and html/text required"));
    }
    let core = st.core.clone();
    let value = blocking(move || {
        let host = input
            .url
            .rsplit("//")
            .next()
            .unwrap_or("")
            .split('/')
            .next()
            .unwrap_or("");
        let (html_path, text_path) =
            write_snapshot_files(&core.data_dir, &format!("capture-{host}"), &input.html, &text)?;
        let cap = model::captures::create(
            &core.db,
            &model::captures::NewCapture {
                url: input.url,
                title: input.title,
                html_path,
                text_path,
            },
        )?;
        capture_json(&model::captures::get(&core.db, cap.id)?)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(value)))
}

// ---------------------------------------------------------------------------------------------- autofill

/// `_document_payload`: a compiled document's PDF link and upload filename; `None` when there is no PDF.
fn document_payload(core: &mcp::Core, doc: Option<&Document>, candidate: &str) -> Value {
    let Some(doc) = doc else { return Value::Null };
    if doc.status != DocumentStatus::Ok || !docs::pdf_path(&core.data_dir, doc.id).is_file() {
        return Value::Null;
    }
    let name: String = candidate.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let name = if name.is_empty() { "Candidate".to_string() } else { name };
    let kind = if doc.kind == DocumentKind::Cv {
        "CV"
    } else {
        "CoverLetter"
    };
    json!({
        "id": doc.id,
        "pdf_url": format!("/api/documents/{}/pdf/", doc.id),
        "filename": format!("{name}{kind}.pdf"),
        "text": (doc.kind == DocumentKind::CoverLetter).then(|| doc.source.clone()),
    })
}

fn autofill_payload(core: &mcp::Core, params: &HashMap<String, String>) -> types::Result<Value> {
    let db = &core.db;
    let position = match (params.get("position"), params.get("url")) {
        (Some(id), _) if !id.is_empty() => match id.trim().parse::<Id>() {
            Ok(id) => match model::positions::get_item(db, id) {
                Ok(p) => Some(p),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            Err(_) => None,
        },
        (_, Some(url)) if !url.is_empty() => model::services::find_position_by_url(db, url)?,
        _ => None,
    };
    let saved = model::answers::list(db)?
        .into_iter()
        .map(|a| json!({ "question": a.question, "answer": a.answer, "source": "saved" }));
    let (candidate, _) = model::services::candidate_contact(db)?;
    let documents = core.documents();
    let base_cv = documents.get_base_cv(false)?;

    let (position_json, answers, docs_json) = match &position {
        Some(item) => {
            let p = &item.position;
            let pos_docs = model::documents::for_position(db, p.id)?;
            let cv = pos_docs.iter().find(|d| d.kind == DocumentKind::Cv);
            let letter = pos_docs.iter().find(|d| d.kind == DocumentKind::CoverLetter);
            let answers: Vec<Value> = p
                .prep_answers
                .iter()
                .map(|a| json!({ "question": a.question, "answer": a.answer, "source": "position" }))
                .chain(saved)
                .collect();
            let docs_json = json!({
                "cv": document_payload(core, cv.or(base_cv.as_ref()), &candidate),
                "cover_letter": document_payload(core, letter, &candidate),
            });
            let position_json = json!({
                "id": p.id,
                "company": item.company_name,
                "title": p.title,
                "status": p.status,
                "url": p.url,
                "prepared": p.prepared_at.is_some(),
                "tailored_cv": cv.is_some(),
            });
            (position_json, answers, docs_json)
        }
        None => (
            Value::Null,
            saved.collect(),
            json!({ "cv": document_payload(core, base_cv.as_ref(), &candidate), "cover_letter": null }),
        ),
    };
    Ok(json!({
        "position": position_json,
        "fields": model::services::application_fields(db)?,
        "answers": answers,
        "documents": docs_json,
    }))
}

pub(crate) async fn autofill(
    State(st): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    let core = st.core.clone();
    Ok(Json(blocking(move || autofill_payload(&core, &params)).await?))
}

// --------------------------------------------------------------------------------------------- documents

fn download_name(core: &mcp::Core, doc: &Document) -> types::Result<String> {
    let (name, _) = model::services::candidate_contact(&core.db)?;
    let kind = if doc.kind == DocumentKind::Cv {
        "CV"
    } else {
        "Cover_Letter"
    };
    let target = match doc.position_id {
        Some(pid) if !doc.is_base => {
            let item = model::positions::get_item(&core.db, pid)?;
            format!("{}_{}", item.company_name, item.position.title)
        }
        _ => "base".to_string(),
    };
    Ok(format!("{}.pdf", filename(&format!("{name}_{kind}_{target}"))))
}

/// Replace every run of characters failing `keep` with `sep`, trimming `sep` at both ends (`re.sub(...).strip`).
fn squash(text: &str, sep: char, keep: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in text.chars() {
        if keep(c) {
            if gap && !out.is_empty() {
                out.push(sep);
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    out
}

/// `views._filename`: runs of non-alphanumerics become `_`, trimmed, at most 80 characters.
fn filename(text: &str) -> String {
    let out: String = squash(text, '_', |c| c.is_ascii_alphanumeric())
        .chars()
        .take(80)
        .collect();
    if out.is_empty() {
        "document".into()
    } else {
        out
    }
}

pub(crate) async fn document_pdf(
    State(st): State<AppState>,
    UrlPath(id): UrlPath<Id>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let core = st.core.clone();
    let (bytes, name) = blocking(move || {
        let doc = model::documents::get(&core.db, id)?;
        let path = docs::pdf_path(&core.data_dir, id);
        if !path.is_file() {
            return Err(Error::NotFound("not compiled yet".into()));
        }
        let bytes = std::fs::read(&path)?;
        Ok((bytes, download_name(&core, &doc)?))
    })
    .await?;
    let disposition = if params.get("download").is_some_and(|v| !v.is_empty()) {
        "attachment"
    } else {
        "inline"
    };
    let disposition = HeaderValue::from_str(&format!("{disposition}; filename=\"{name}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("inline"));
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("application/pdf")),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        Body::from(bytes),
    )
        .into_response())
}

// --------------------------------------------------------------------------------------------- positions

pub(crate) async fn position_by_url(
    State(st): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    let url = params.get("url").cloned().unwrap_or_default();
    let core = st.core.clone();
    let found = blocking(move || model::services::find_position_by_url(&core.db, &url)).await?;
    match found {
        Some(item) => Ok(Json(to_json(&item)?)),
        None => Err(ApiError::new(StatusCode::NOT_FOUND, "no position for this url")),
    }
}

pub(crate) async fn ready_positions(State(st): State<AppState>) -> ApiResult<Json<Value>> {
    let core = st.core.clone();
    let items = blocking(move || model::positions::ready_queue(&core.db)).await?;
    let rows: Vec<Value> = items
        .iter()
        .map(|i| json!({ "id": i.position.id, "company_name": i.company_name, "title": i.position.title }))
        .collect();
    Ok(Json(Value::Array(rows)))
}

/// Parse a PATCH body into a `PositionPatch`. Accepts Django's `company` (id) as an alias of `company_id`.
fn parse_patch(body: Value) -> types::Result<model::positions::PositionPatch> {
    let mut obj: Map<String, Value> = match body {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        _ => return Err(Error::Invalid("expected a JSON object".into())),
    };
    if let Some(company) = obj.remove("company") {
        obj.entry("company_id").or_insert(company);
    }
    if let Some(Value::String(s)) = obj.get("status") {
        if PositionStatus::parse(s).is_none() {
            return Err(Error::Invalid(format!("invalid status: {s}")));
        }
    }
    serde_json::from_value(Value::Object(obj)).map_err(|e| Error::Invalid(format!("position: {e}")))
}

pub(crate) async fn update_position(
    State(st): State<AppState>,
    UrlPath(id): UrlPath<Id>,
    body: Option<Json<Value>>,
) -> ApiResult<Json<Value>> {
    let body = body.map(|Json(v)| v).unwrap_or(Value::Null);
    let core = st.core.clone();
    let item = blocking(move || {
        let patch = parse_patch(body)?;
        let update = model::positions::update(&core.db, id, &patch)?;
        if update.became_applied {
            // Freeze the CV and cover letter exactly as they were sent.
            let documents = core.documents();
            for doc in model::documents::for_position(&core.db, id)? {
                documents.snapshot_sent(doc.id, "sent with application")?;
            }
        }
        model::positions::get_item(&core.db, id)
    })
    .await?;
    Ok(Json(to_json(&item)?))
}

#[cfg(test)]
mod tests {
    use super::filename;

    #[test]
    fn filename_matches_django() {
        assert_eq!(
            filename("Marco Filippozzi_CV_Acme, Inc._Senior  Engineer"),
            "Marco_Filippozzi_CV_Acme_Inc_Senior_Engineer"
        );
        assert_eq!(filename("  --  "), "document");
        assert_eq!(filename("-a-"), "a");
    }
}
