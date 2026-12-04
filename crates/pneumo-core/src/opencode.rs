//! The one module that talks to opencode: its shared background server, over
//! HTTP. The endpoints here are checked against a recorded copy of the
//! installed version's API (`tests/fixtures/opencode-api-*.json`), so an
//! opencode upgrade that moves them fails a test instead of the floor.

use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "opencode's server isn't running ({path}: {source}); start it with `opencode service start`"
    )]
    NotRunning {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {message}")]
    ServiceFile { path: PathBuf, message: String },
    #[error("opencode has nothing at {path}")]
    NotFound { path: String },
    #[error("opencode {method} {path}: {message}")]
    Http {
        method: &'static str,
        path: String,
        message: String,
    },
}

/// The endpoints Pneumo calls, as `(method, path)`.
pub const ENDPOINTS: &[(&str, &str)] = &[
    ("POST", "/api/session"),
    ("GET", "/api/session"),
    ("GET", "/api/session/{sessionID}"),
    ("POST", "/api/session/{sessionID}/prompt"),
    ("POST", "/api/session/{sessionID}/interrupt"),
    ("GET", "/api/session/active"),
    ("GET", "/api/agent/{agentID}"),
    ("DELETE", "/api/debug/location"),
    ("GET", "/api/session/{sessionID}/message"),
    ("GET", "/api/experimental/session/{sessionID}/log"),
    ("GET", "/api/experimental/usage/limits"),
    ("GET", "/api/model"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRef {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

impl ModelRef {
    /// Parses `provider/id` or `provider/id#variant`, opencode's spelling.
    pub fn parse(text: &str) -> Option<ModelRef> {
        let (model, variant) = match text.split_once('#') {
            Some((model, variant)) => (model, Some(variant.to_string())),
            None => (text, None),
        };
        let (provider_id, id) = model.split_once('/')?;
        Some(ModelRef {
            provider_id: provider_id.into(),
            id: id.into(),
            variant,
        })
    }
}

impl ModelRef {
    /// opencode records an unspecified variant as `#default` in sessions.
    pub fn equivalent_to(&self, other: &ModelRef) -> bool {
        fn variant(model: &ModelRef) -> Option<&str> {
            model
                .variant
                .as_deref()
                .filter(|variant| *variant != "default")
        }
        self.provider_id == other.provider_id
            && self.id == other.id
            && variant(self) == variant(other)
    }
}

impl std::fmt::Display for ModelRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.provider_id, self.id)?;
        match &self.variant {
            Some(variant) => write!(f, "#{variant}"),
            None => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TokenUsage {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub reasoning: u64,
    #[serde(default)]
    pub cache: TokenCache,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TokenCache {
    #[serde(default)]
    pub read: u64,
    #[serde(default)]
    pub write: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    #[serde(rename = "parentID")]
    pub parent_id: Option<String>,
    pub agent: Option<String>,
    pub model: Option<ModelRef>,
    /// US dollars as reported by opencode; often zero for Go sessions.
    pub cost: f64,
    #[serde(default)]
    pub tokens: TokenUsage,
    pub title: Option<String>,
    /// `succeeded`, `failed` or `interrupted`, once a run ends.
    pub outcome: Option<String>,
}

/// One permission rule, as opencode spells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRule {
    pub action: String,
    pub resource: String,
    pub effect: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UsageLimits {
    pub go: Option<GoUsage>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GoUsage {
    pub rolling: AllowanceWindow,
    pub weekly: AllowanceWindow,
    pub monthly: AllowanceWindow,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AllowanceWindow {
    pub percent: f64,
    pub limited: bool,
    #[serde(rename = "resetsAt")]
    pub resets_at: i64,
}

/// An agent as opencode resolves it for one directory: global and project
/// definitions merged.
#[derive(Debug, Clone, Deserialize)]
pub struct AgentInfo {
    pub id: String,
    pub model: Option<ModelRef>,
    pub steps: Option<u32>,
    pub permissions: Vec<PermissionRule>,
}

/// A model in opencode's catalog.
#[derive(Debug, Clone, Deserialize)]
pub struct ModelInfo {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub id: String,
    /// US dollars per million tokens; the first entry is the base price.
    #[serde(default)]
    pub cost: Vec<ModelCost>,
    #[serde(default)]
    pub variants: Vec<ModelVariant>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ModelCost {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
    #[serde(default)]
    pub cache: TokenCacheCost,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TokenCacheCost {
    #[serde(default)]
    pub read: f64,
    #[serde(default)]
    pub write: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelVariant {
    pub id: String,
}

impl ModelInfo {
    /// Free, or with no price at all.
    pub fn is_free(&self) -> bool {
        self.cost
            .first()
            .is_none_or(|c| c.input == 0.0 && c.output == 0.0)
    }

    /// US dollars for a session's token usage at this model's base rate.
    pub fn cost_of(&self, usage: &TokenUsage) -> f64 {
        let Some(price) = self.cost.first() else {
            return 0.0;
        };
        let per_million = |tokens: u64, rate: f64| tokens as f64 * rate / 1_000_000.0;
        per_million(usage.input, price.input)
            + per_million(usage.output + usage.reasoning, price.output)
            + per_million(usage.cache.read, price.cache.read)
            + per_million(usage.cache.write, price.cache.write)
    }
}

pub struct NewSession<'a> {
    pub agent: &'a str,
    pub model: Option<ModelRef>,
    pub directory: &'a Path,
    pub title: String,
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

#[derive(Deserialize)]
struct ServiceFile {
    url: String,
    password: String,
}

/// A connection to opencode's shared server.
pub struct Client {
    http: ureq::Agent,
    base: String,
    auth: String,
}

impl Client {
    /// Connects to the server the opencode service is running.
    pub fn connect() -> Result<Client, Error> {
        Client::from_service_file(&service_file())
    }

    pub fn from_service_file(path: &Path) -> Result<Client, Error> {
        let text = std::fs::read_to_string(path).map_err(|source| Error::NotRunning {
            path: path.to_path_buf(),
            source,
        })?;
        let service: ServiceFile = serde_json::from_str(&text).map_err(|e| Error::ServiceFile {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        let credentials = format!("opencode:{}", service.password);
        Ok(Client {
            http: ureq::Agent::new_with_defaults(),
            base: service.url.trim_end_matches('/').to_string(),
            auth: format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(credentials)
            ),
        })
    }

    pub fn create_session(&self, new: &NewSession) -> Result<SessionInfo, Error> {
        let body = json!({
            "agent": new.agent,
            "model": new.model,
            "location": { "directory": new.directory },
            "title": new.title,
        });
        self.post("/api/session", &body)
    }

    /// Queues `text` as a user message; the session runs it when it's free.
    pub fn prompt(&self, session: &str, text: &str) -> Result<(), Error> {
        let body = json!({ "text": text, "delivery": "queue" });
        self.post::<serde_json::Value>(&format!("/api/session/{session}/prompt"), &body)
            .map(drop)
    }

    pub fn session(&self, session: &str) -> Result<SessionInfo, Error> {
        self.get(&format!("/api/session/{session}"), &[])
    }

    /// A session's `limit` most recent messages, newest first, as opencode
    /// spells them: the view summarises their tool calls into activity.
    pub fn messages(&self, session: &str, limit: usize) -> Result<Vec<serde_json::Value>, Error> {
        let limit = limit.to_string();
        self.get(
            &format!("/api/session/{session}/message"),
            &[("limit", limit.as_str())],
        )
    }

    /// The sessions `parent` started: for ops, its workers.
    pub fn children(&self, parent: &str) -> Result<Vec<SessionInfo>, Error> {
        self.get("/api/session", &[("parentID", parent), ("limit", "500")])
    }

    /// Every model opencode can run.
    pub fn models(&self) -> Result<Vec<ModelInfo>, Error> {
        self.get("/api/model", &[])
    }

    /// Go allowance percentages for the rolling, weekly and monthly windows.
    pub fn usage_limits(&self) -> Result<UsageLimits, Error> {
        self.get("/api/experimental/usage/limits", &[])
    }

    /// Ids of the sessions running right now.
    pub fn active(&self) -> Result<Vec<String>, Error> {
        let active: serde_json::Map<String, serde_json::Value> =
            self.get("/api/session/active", &[])?;
        Ok(active.keys().cloned().collect())
    }

    /// `name` as opencode resolves it in `directory`, or `None` when no such
    /// agent exists there. A directory the server hasn't loaded yet answers
    /// 404 for a moment while it loads, so a 404 is retried for a few seconds
    /// before it counts.
    pub fn agent(&self, name: &str, directory: &Path) -> Result<Option<AgentInfo>, Error> {
        let directory = directory.to_string_lossy();
        let path = format!("/api/agent/{name}");
        for _ in 0..12 {
            match self.get(&path, &[("location[directory]", &directory)]) {
                Ok(agent) => return Ok(Some(agent)),
                Err(Error::NotFound { .. }) => std::thread::sleep(Duration::from_millis(250)),
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Drops what the server loaded for `directory`. Call it before deleting
    /// the directory: the server keeps every location it has loaded, and one
    /// whose directory is gone makes its config reload fail for every project.
    pub fn forget(&self, directory: &Path) -> Result<(), Error> {
        let path = "/api/debug/location";
        self.http
            .delete(format!("{}{path}", self.base))
            .header("Authorization", &self.auth)
            .query("location[directory]", directory.to_string_lossy())
            .call()
            .map_err(|e| Error::Http {
                method: "DELETE",
                path: path.to_string(),
                message: e.to_string(),
            })
            .map(drop)
    }

    /// opencode 2.4.2 answers `{"interrupted": true}`, without the usual
    /// `data` wrapper, so the body is not read.
    pub fn interrupt(&self, session: &str) -> Result<(), Error> {
        let path = format!("/api/session/{session}/interrupt");
        self.http
            .post(format!("{}{path}", self.base))
            .header("Authorization", &self.auth)
            .send_json(json!({}))
            .map_err(|e| Error::Http {
                method: "POST",
                path,
                message: e.to_string(),
            })
            .map(drop)
    }

    /// One replay pass over a session's durable log. `after` is an exclusive
    /// sequence cursor, so callers can poll without repeating events.
    pub fn session_log(
        &self,
        session: &str,
        after: Option<u64>,
    ) -> Result<Vec<serde_json::Value>, Error> {
        let path = format!("/api/experimental/session/{session}/log");
        let error = |message: String| Error::Http {
            method: "GET",
            path: path.clone(),
            message,
        };
        let mut request = self
            .http
            .get(format!("{}{path}", self.base))
            .header("Authorization", &self.auth)
            .query("follow", "false");
        if let Some(after) = after {
            request = request.query("after", after.to_string());
        }
        let mut response = request.call().map_err(|e| match e {
            ureq::Error::StatusCode(404) => Error::NotFound { path: path.clone() },
            e => error(e.to_string()),
        })?;
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|e| error(e.to_string()))?;
        Ok(parse_log(&text))
    }

    fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, Error> {
        let error = |message: String| Error::Http {
            method: "GET",
            path: path.to_string(),
            message,
        };
        let mut request = self
            .http
            .get(format!("{}{path}", self.base))
            .header("Authorization", &self.auth);
        for (key, value) in query {
            request = request.query(*key, *value);
        }
        let mut response = request.call().map_err(|e| match e {
            ureq::Error::StatusCode(404) => Error::NotFound {
                path: path.to_string(),
            },
            e => error(e.to_string()),
        })?;
        let data: Data<T> = response
            .body_mut()
            .read_json()
            .map_err(|e| error(e.to_string()))?;
        Ok(data.data)
    }

    fn post<T: DeserializeOwned>(&self, path: &str, body: &serde_json::Value) -> Result<T, Error> {
        let error = |message: String| Error::Http {
            method: "POST",
            path: path.to_string(),
            message,
        };
        let mut response = self
            .http
            .post(format!("{}{path}", self.base))
            .header("Authorization", &self.auth)
            .send_json(body)
            .map_err(|e| error(e.to_string()))?;
        let data: Data<T> = response
            .body_mut()
            .read_json()
            .map_err(|e| error(e.to_string()))?;
        Ok(data.data)
    }
}

fn parse_log(text: &str) -> Vec<serde_json::Value> {
    text.lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .filter_map(|data| serde_json::from_str(data.trim()).ok())
        .collect()
}

/// `$XDG_STATE_HOME/opencode/service.json`, where the service records its
/// address and password.
fn service_file() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .unwrap_or_default();
    state.join("opencode").join("service.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Fixture {
        endpoints: Vec<Endpoint>,
        #[serde(rename = "Session.Info")]
        session_info: Schema,
    }

    #[derive(Deserialize)]
    struct Endpoint {
        method: String,
        path: String,
        query: Vec<String>,
        body: Option<Schema>,
    }

    #[derive(Deserialize)]
    struct Schema {
        properties: Vec<String>,
        required: Vec<String>,
    }

    fn fixture() -> Fixture {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/opencode-api-2.4.2.json"
        );
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn every_endpoint_exists_in_the_recorded_api() {
        let fixture = fixture();
        for (method, path) in ENDPOINTS {
            assert!(
                fixture
                    .endpoints
                    .iter()
                    .any(|e| e.method == *method && e.path == *path),
                "{method} {path} isn't in the recorded opencode API"
            );
        }
    }

    #[test]
    fn request_fields_exist_in_the_recorded_api() {
        let fixture = fixture();
        let endpoint = |method: &str, path: &str| {
            fixture
                .endpoints
                .iter()
                .find(|e| e.method == method && e.path == path)
                .unwrap()
        };
        let create = endpoint("POST", "/api/session").body.as_ref().unwrap();
        for field in ["agent", "model", "location", "title"] {
            assert!(
                create.properties.contains(&field.to_string()),
                "session.create lacks {field}"
            );
        }
        let prompt = endpoint("POST", "/api/session/{sessionID}/prompt")
            .body
            .as_ref()
            .unwrap();
        assert!(prompt.properties.contains(&"delivery".to_string()));
        assert_eq!(prompt.required, vec!["text"]);
        let list = endpoint("GET", "/api/session");
        assert!(
            list.query.contains(&"parentID".to_string())
                && list.query.contains(&"limit".to_string())
        );
    }

    #[test]
    fn session_info_fields_exist_in_the_recorded_api() {
        let info = fixture().session_info;
        for field in [
            "id", "parentID", "agent", "model", "cost", "title", "outcome",
        ] {
            assert!(
                info.properties.contains(&field.to_string()),
                "Session.Info lacks {field}"
            );
        }
        assert!(info.required.contains(&"cost".to_string()));
    }

    #[test]
    fn agent_info_fields_exist_in_the_recorded_api() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/opencode-api-2.4.2.json"
        );
        let fixture: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let properties = &fixture["Agent.Info"]["properties"];
        for field in ["id", "model", "steps", "permissions"] {
            assert!(
                properties.as_array().unwrap().iter().any(|p| p == field),
                "Agent.Info lacks {field}"
            );
        }
    }

    #[test]
    fn model_info_fields_exist_in_the_recorded_api() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/opencode-api-2.4.2.json"
        );
        let fixture: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let required = fixture["Model.Info"]["required"].as_array().unwrap();
        for field in ["providerID", "id", "cost", "variants"] {
            assert!(
                required.iter().any(|p| p == field),
                "Model.Info lacks {field}"
            );
        }
    }

    #[test]
    fn parses_session_log_sse() {
        let events = parse_log(
            "data: {\"type\":\"log.synced\",\"seq\":3}\n\n\
             data: {\"type\":\"message.updated\",\"seq\":4,\"text\":\"hi\"}\n\n\
             : keep-alive\n",
        );
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["type"], "log.synced");
        assert_eq!(events[1]["seq"], 4);
    }

    #[test]
    fn reads_go_usage_windows() {
        let limits: UsageLimits = serde_json::from_value(serde_json::json!({
            "go": {
                "rolling": {"percent": 75, "limited": false, "resetsAt": 1000},
                "weekly": {"percent": 30, "limited": false, "resetsAt": 2000},
                "monthly": {"percent": 15, "limited": false, "resetsAt": 3000}
            }
        }))
        .unwrap();
        let go = limits.go.unwrap();
        assert_eq!(go.rolling.percent, 75.0);
        assert_eq!(go.weekly.resets_at, 2000);
    }

    #[test]
    fn prices_usage_from_the_catalog() {
        let info: ModelInfo = serde_json::from_value(serde_json::json!({
            "providerID": "opencode-go",
            "id": "test",
            "cost": [{
                "input": 0.15,
                "output": 0.6,
                "cache": { "read": 0.003, "write": 0.0 }
            }],
            "variants": []
        }))
        .unwrap();
        let usage = TokenUsage {
            input: 1_000_000,
            output: 500_000,
            reasoning: 500_000,
            cache: TokenCache {
                read: 1_000_000,
                write: 0,
            },
        };
        assert!((info.cost_of(&usage) - 0.753).abs() < 1e-9);
    }

    #[test]
    fn parses_model_refs() {
        let m = ModelRef::parse("opencode-go/deepseek-v4.1-flash#high").unwrap();
        assert_eq!(
            (m.provider_id.as_str(), m.id.as_str(), m.variant.as_deref()),
            ("opencode-go", "deepseek-v4.1-flash", Some("high"))
        );
        assert_eq!(m.to_string(), "opencode-go/deepseek-v4.1-flash#high");
        assert_eq!(ModelRef::parse("opencode-go/step-5").unwrap().variant, None);
        assert!(ModelRef::parse("no-provider").is_none());
    }

    #[test]
    fn a_missing_service_file_says_how_to_start_the_server() {
        let err = Client::from_service_file(Path::new("/nonexistent/service.json"))
            .err()
            .unwrap();
        assert!(err.to_string().contains("opencode service start"));
    }

    /// Creates an unprompted session (no model runs), reads it back, then
    /// deletes it. Talks to the real server: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn live_session_round_trip() {
        let client = Client::connect().unwrap();
        let dir = std::env::temp_dir();
        let created = client
            .create_session(&NewSession {
                agent: "build",
                model: None,
                directory: &dir,
                title: "pneumo live test".into(),
            })
            .unwrap();
        let fetched = client.session(&created.id).unwrap();
        assert_eq!(fetched.title.as_deref(), Some("pneumo live test"));
        assert_eq!(fetched.cost, 0.0);
        assert!(client.children(&created.id).unwrap().is_empty());
        assert!(!client.active().unwrap().contains(&created.id));
        client
            .http
            .delete(format!("{}/api/session/{}", client.base, created.id))
            .header("Authorization", &client.auth)
            .call()
            .unwrap();
    }

    /// Talks to the real server: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn live_server_answers() {
        let client = Client::connect().unwrap();
        client.active().unwrap();
        let catalog = client.models().unwrap();
        let plans = crate::plans::Plans::load(Path::new("/nonexistent")).unwrap();
        for pressure in crate::model::Pressure::ALL {
            let resolved =
                crate::plans::resolve(&plans, &Default::default(), Some(pressure), None).unwrap();
            let problems = crate::plans::check_catalog(&resolved, &catalog);
            assert!(problems.is_empty(), "{pressure}: {problems:?}");
        }
        let build = client
            .agent("build", &std::env::temp_dir())
            .unwrap()
            .unwrap();
        assert!(!build.permissions.is_empty());
        assert!(
            client
                .agent("pneumo-no-such-agent", &std::env::temp_dir())
                .unwrap()
                .is_none()
        );
    }
}
