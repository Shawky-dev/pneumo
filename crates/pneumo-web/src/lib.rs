//! Pneumo's HTTP surface: JSON snapshots, commands, SSE and the built SPA.
//! Every operation delegates to `pneumo-core`.

use std::convert::Infallible;
use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::{Path, State};
use axum::http::{HeaderValue, Request, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use pneumo_core::commands::{self, Error as CoreError, Project};
use pneumo_core::model::Pressure;
use pneumo_core::opencode::Client;
use pneumo_core::view::{
    ActionReply, AnswerRequest, ApproveRequest, EventView, InboxRequest, TicketDetail,
    TicketRequest, dashboard, subscribe, ticket_detail,
};
use rust_embed::RustEmbed;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;

#[derive(RustEmbed)]
#[folder = "../../web/dist/"]
struct Assets;

#[derive(Clone)]
struct AppState {
    project: Project,
    slug: String,
    pressure: Option<Pressure>,
    dev: bool,
}

struct ApiError(String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (StatusCode::BAD_REQUEST, self.0).into_response()
    }
}

impl From<CoreError> for ApiError {
    fn from(error: CoreError) -> Self {
        Self(error.to_string())
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

pub fn serve(
    project: Project,
    slug: String,
    pressure: Option<Pressure>,
    port: u16,
    dev: bool,
) -> Result<(), String> {
    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    runtime.block_on(async move {
        let app = router(AppState {
            project,
            slug,
            pressure,
            dev,
        });
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = tokio::net::TcpListener::bind(address)
            .await
            .map_err(|e| format!("view at http://{address}: {e}"))?;
        axum::serve(listener, app).await.map_err(|e| e.to_string())
    })
}

fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/status", get(status))
        .route("/api/approve", post(approve))
        .route("/api/answer", post(answer))
        .route("/api/forward", post(forward))
        .route("/api/retriage", post(retriage))
        .route("/api/resume", post(resume))
        .route("/api/events", get(events))
        .route("/api/ticket/{number}", get(ticket))
        .fallback(static_or_proxy)
        .layer(middleware::from_fn(local_host_only))
        .with_state(state)
}

/// Refuses requests whose `Host` isn't this machine's loopback, so a page on
/// another site can't reach the view's commands through DNS rebinding.
async fn local_host_only(request: Request<Body>, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    if matches!(name, "127.0.0.1" | "localhost" | "[::1]") {
        next.run(request).await
    } else {
        (
            StatusCode::FORBIDDEN,
            "pneumo view answers on localhost only",
        )
            .into_response()
    }
}

async fn ticket(State(state): State<AppState>, Path(number): Path<u32>) -> ApiResult<TicketDetail> {
    Ok(Json(ticket_detail(&state.project, &state.slug, number)?))
}

async fn status(State(state): State<AppState>) -> ApiResult<pneumo_core::view::Dashboard> {
    Ok(Json(dashboard(
        &state.project,
        &state.slug,
        state.pressure,
    )?))
}

async fn approve(
    State(state): State<AppState>,
    Json(request): Json<ApproveRequest>,
) -> ApiResult<ActionReply> {
    let approved = commands::approve(&state.project, &state.slug, &request.tickets)?;
    let client = Client::connect().map_err(|e| ApiError(e.to_string()))?;
    let session = commands::handoff(
        &state.project,
        &state.slug,
        &approved,
        state.pressure,
        &client,
    )?;
    Ok(Json(ActionReply {
        message: if session.is_some() {
            "approved and handed to the floor".into()
        } else {
            "approved; no floor tickets".into()
        },
        approved,
        session,
    }))
}

async fn answer(
    State(state): State<AppState>,
    Json(request): Json<AnswerRequest>,
) -> ApiResult<ActionReply> {
    let client = Client::connect().map_err(|e| ApiError(e.to_string()))?;
    commands::answer(
        &state.project,
        &state.slug,
        &request.inbox,
        &request.text,
        &client,
    )?;
    Ok(Json(ActionReply {
        message: format!("answered inbox {}", request.inbox),
        approved: Vec::new(),
        session: None,
    }))
}

async fn forward(
    State(state): State<AppState>,
    Json(request): Json<InboxRequest>,
) -> ApiResult<ActionReply> {
    commands::forward(&state.project, &state.slug, &request.inbox)?;
    Ok(Json(ActionReply {
        message: format!("forwarded inbox {}", request.inbox),
        approved: Vec::new(),
        session: None,
    }))
}

async fn retriage(
    State(state): State<AppState>,
    Json(request): Json<TicketRequest>,
) -> ApiResult<ActionReply> {
    commands::retriage(&state.project, &state.slug, request.ticket)?;
    Ok(Json(ActionReply {
        message: format!("ticket {:02} needs triage", request.ticket),
        approved: Vec::new(),
        session: None,
    }))
}

async fn resume(State(state): State<AppState>) -> ApiResult<ActionReply> {
    let client = Client::connect().map_err(|e| ApiError(e.to_string()))?;
    let session = commands::resume(&state.project, &state.slug, state.pressure, &client)?;
    Ok(Json(ActionReply {
        message: "ops resumed".into(),
        approved: Vec::new(),
        session: Some(session),
    }))
}

async fn events(
    State(state): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<SseEvent, Infallible>>> {
    let subscription = subscribe(&state.project, &state.slug, state.pressure);
    let (sender, receiver) = tokio::sync::mpsc::channel::<EventView>(32);
    std::thread::spawn(move || {
        while let Ok(event) = subscription.recv() {
            if sender.blocking_send(event).is_err() {
                break;
            }
        }
    });
    let stream = ReceiverStream::new(receiver).map(|event| {
        Ok(SseEvent::default()
            .json_data(event)
            .expect("event views serialize"))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn static_or_proxy(State(state): State<AppState>, request: Request<Body>) -> Response {
    if state.dev {
        dev_proxy(request).await
    } else {
        static_asset(request.uri()).await
    }
}

async fn static_asset(uri: &Uri) -> Response {
    let requested = uri.path().trim_start_matches('/');
    let path = if requested.is_empty() {
        "index.html"
    } else {
        requested
    };
    let asset = Assets::get(path).or_else(|| Assets::get("index.html"));
    let Some(asset) = asset else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "the Pneumo web build is missing; run `just build-ui`",
        )
            .into_response();
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut response = asset.data.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime.as_ref()).expect("valid mime type"),
    );
    response
}

/// shortcut: forwards HTTP only; Vite HMR's websocket connects directly to 5173.
async fn dev_proxy(request: Request<Body>) -> Response {
    let target =
        std::env::var("PNEUMO_VITE_URL").unwrap_or_else(|_| "http://127.0.0.1:5173".into());
    let (parts, body) = request.into_parts();
    let body = match to_bytes(body, 2 * 1024 * 1024).await {
        Ok(body) => body,
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };
    let path = parts.uri.path_and_query().map_or("/", |path| path.as_str());
    let url = format!("{}{path}", target.trim_end_matches('/'));
    let result = tokio::task::spawn_blocking(move || {
        let mut builder = ureq::http::Request::builder().method(parts.method).uri(url);
        for (name, value) in &parts.headers {
            if name != header::HOST && name != header::CONTENT_LENGTH {
                builder = builder.header(name, value);
            }
        }
        let request = builder.body(body.to_vec()).map_err(|e| e.to_string())?;
        ureq::Agent::new_with_defaults()
            .run(request)
            .map_err(|e| e.to_string())
    })
    .await;
    match result {
        Ok(Ok(mut response)) => {
            let status = response.status();
            let headers = response.headers().clone();
            let body = match response.body_mut().read_to_vec() {
                Ok(body) => body,
                Err(e) => return (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
            };
            let mut out = Response::new(Body::from(body));
            *out.status_mut() = status;
            for (name, value) in &headers {
                if name != header::CONTENT_LENGTH && name != header::TRANSFER_ENCODING {
                    out.headers_mut().insert(name, value.clone());
                }
            }
            out
        }
        Ok(Err(e)) => (StatusCode::BAD_GATEWAY, e).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    }
}
