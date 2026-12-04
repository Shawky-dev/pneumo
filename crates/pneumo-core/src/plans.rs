//! Pressure plans: which models the floor runs on, and how many `verify`
//! runs a ticket gets. Built-in plans can be edited in
//! `~/.config/pneumo/plans.toml`; a project may pin a category in
//! `.pneumo/config.toml`, and a pin beats the plan.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::config::{Pins, ProjectConfig};
use crate::model::Pressure;
use crate::opencode::{ModelInfo, ModelRef};

const BUILT_IN: &str = r#"
default = "normal"

[low]
ops = "opencode-go/longcat-2.5"
worker = "opencode-go/deepseek-v4.1-flash#low"
worker-strong = "opencode-go/longcat-2.5"
runs = 3

[normal]
ops = "opencode-go/qwen4-max"
worker = "opencode-go/deepseek-v4.1-flash#high"
worker-strong = "opencode-go/step-5"
runs = 5

[high]
ops = "opencode-go/qwen4-max#high"
worker = "opencode-go/longcat-2.5"
worker-strong = "opencode-go/qwen4-max#high"
runs = 7

[max]
ops = "opencode-go/qwen4-max#xhigh"
worker = "opencode-go/step-5"
worker-strong = "opencode-go/qwen4-max#xhigh"
runs = 10
"#;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {message}")]
    File { path: PathBuf, message: String },
    #[error("{0}")]
    Refused(String),
}

/// One plan, or the fields a `plans.toml` table overrides.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct PlanFields {
    ops: Option<String>,
    worker: Option<String>,
    worker_strong: Option<String>,
    runs: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlansFile {
    default: Option<Pressure>,
    low: Option<PlanFields>,
    normal: Option<PlanFields>,
    high: Option<PlanFields>,
    max: Option<PlanFields>,
}

impl PlansFile {
    fn table(&self, pressure: Pressure) -> Option<&PlanFields> {
        match pressure {
            Pressure::Low => self.low.as_ref(),
            Pressure::Normal => self.normal.as_ref(),
            Pressure::High => self.high.as_ref(),
            Pressure::Max => self.max.as_ref(),
        }
    }
}

/// The built-in plans with `plans.toml`'s edits applied.
#[derive(Debug)]
pub struct Plans {
    built_in: PlansFile,
    edits: PlansFile,
}

impl Plans {
    pub fn path(config_home: &Path) -> PathBuf {
        config_home.join("pneumo").join("plans.toml")
    }

    /// The plans, with the edits in `path` when it exists.
    pub fn load(path: &Path) -> Result<Plans, Error> {
        let file = |message: String| Error::File {
            path: path.to_path_buf(),
            message,
        };
        let edits = match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|e| file(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => PlansFile::default(),
            Err(e) => return Err(file(e.to_string())),
        };
        let built_in = toml::from_str(BUILT_IN).expect("the built-in plans parse");
        Ok(Plans { built_in, edits })
    }

    pub fn default_pressure(&self) -> Pressure {
        self.edits
            .default
            .or(self.built_in.default)
            .unwrap_or(Pressure::Normal)
    }

    fn field<T: Clone>(&self, pressure: Pressure, get: impl Fn(&PlanFields) -> Option<T>) -> T {
        self.edits
            .table(pressure)
            .and_then(&get)
            .or_else(|| self.built_in.table(pressure).and_then(&get))
            .expect("every built-in plan sets every field")
    }
}

/// Where the pressure in force came from, narrowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressureSource {
    Flag,
    Spec,
    Project,
    Default,
}

impl PressureSource {
    pub fn as_str(self) -> &'static str {
        match self {
            PressureSource::Flag => "--pressure",
            PressureSource::Spec => "the spec",
            PressureSource::Project => ".pneumo/config.toml",
            PressureSource::Default => "the default",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub model: ModelRef,
    pub pinned: bool,
}

/// The floor's models and budget for one feature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub pressure: Pressure,
    pub source: PressureSource,
    pub ops: Choice,
    pub worker: Choice,
    pub worker_strong: Choice,
    pub runs: u32,
}

impl Resolved {
    pub fn choices(&self) -> [(&'static str, &Choice); 3] {
        [
            ("ops", &self.ops),
            ("worker", &self.worker),
            ("worker-strong", &self.worker_strong),
        ]
    }
}

/// Picks the pressure (the flag, else the spec, else the project, else the
/// plans' default) and the models for it, with the project's pins applied.
/// Refuses a model the policy forbids.
pub fn resolve(
    plans: &Plans,
    project: &ProjectConfig,
    spec: Option<Pressure>,
    flag: Option<Pressure>,
) -> Result<Resolved, Error> {
    let (pressure, source) = flag
        .map(|p| (p, PressureSource::Flag))
        .or(spec.map(|p| (p, PressureSource::Spec)))
        .or(project.pressure.map(|p| (p, PressureSource::Project)))
        .unwrap_or((plans.default_pressure(), PressureSource::Default));
    let Pins {
        ops,
        worker,
        worker_strong,
    } = &project.pins;
    let choose = |category: &str, pin: &Option<String>, planned: String| -> Result<Choice, Error> {
        let (text, pinned) = match pin {
            Some(pin) => (pin.clone(), true),
            None => (planned, false),
        };
        let model = check_name(&text).map_err(|why| {
            let from = if pinned {
                ".pneumo/config.toml's pin"
            } else {
                "the plan"
            };
            Error::Refused(format!("{category} model `{text}` from {from}: {why}"))
        })?;
        Ok(Choice { model, pinned })
    };
    Ok(Resolved {
        pressure,
        source,
        ops: choose("ops", ops, plans.field(pressure, |p| p.ops.clone()))?,
        worker: choose(
            "worker",
            worker,
            plans.field(pressure, |p| p.worker.clone()),
        )?,
        worker_strong: choose(
            "worker-strong",
            worker_strong,
            plans.field(pressure, |p| p.worker_strong.clone()),
        )?,
        runs: plans.field(pressure, |p| p.runs),
    })
}

/// The policy on a model's name: Go's paid models only. Free and
/// `-contributor` models train on prompts.
fn check_name(text: &str) -> Result<ModelRef, String> {
    let model =
        ModelRef::parse(text).ok_or("write it as provider/model or provider/model#variant")?;
    if model.provider_id != "opencode-go" {
        return Err("the floor runs on opencode-go models only".into());
    }
    if model.id.contains("contributor") || model.id.contains("free") {
        return Err("free and contributor models train on your prompts".into());
    }
    Ok(model)
}

/// Checks the chosen models against opencode's catalog: each must exist, be
/// paid, and offer the variant named. Returns what's wrong, if anything.
pub fn check_catalog(resolved: &Resolved, catalog: &[ModelInfo]) -> Vec<String> {
    let mut problems = Vec::new();
    for (category, choice) in resolved.choices() {
        let model = &choice.model;
        let Some(info) = catalog
            .iter()
            .find(|m| m.provider_id == model.provider_id && m.id == model.id)
        else {
            problems.push(format!("{category}: opencode has no model {model}"));
            continue;
        };
        if info.is_free() {
            problems.push(format!(
                "{category}: {model} is free, and free models train on your prompts"
            ));
        }
        if let Some(variant) = &model.variant
            && !info.variants.iter().any(|v| &v.id == variant)
        {
            let offered: Vec<&str> = info.variants.iter().map(|v| v.id.as_str()).collect();
            problems.push(format!(
                "{category}: {} has no variant `{variant}` (it offers: {})",
                model.id,
                if offered.is_empty() {
                    "none".into()
                } else {
                    offered.join(", ")
                }
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built_in() -> Plans {
        Plans::load(Path::new("/nonexistent/plans.toml")).unwrap()
    }

    #[test]
    fn the_built_in_plans_match_the_design() {
        let plans = built_in();
        let project = ProjectConfig::default();
        let at = |p| resolve(&plans, &project, Some(p), None).unwrap();
        let normal = at(Pressure::Normal);
        assert_eq!(normal.ops.model.to_string(), "opencode-go/qwen4-max");
        assert_eq!(
            normal.worker.model.to_string(),
            "opencode-go/deepseek-v4.1-flash#high"
        );
        assert_eq!(normal.worker_strong.model.to_string(), "opencode-go/step-5");
        assert_eq!(
            [
                Pressure::Low,
                Pressure::Normal,
                Pressure::High,
                Pressure::Max
            ]
            .map(|p| at(p).runs),
            [3, 5, 7, 10]
        );
        assert_eq!(
            at(Pressure::Max).ops.model.to_string(),
            "opencode-go/qwen4-max#xhigh"
        );
    }

    #[test]
    fn the_narrowest_pressure_wins() {
        let plans = built_in();
        let project = ProjectConfig {
            pressure: Some(Pressure::High),
            ..Default::default()
        };
        let pick = |spec, flag| {
            let r = resolve(&plans, &project, spec, flag).unwrap();
            (r.pressure, r.source)
        };
        assert_eq!(
            pick(Some(Pressure::Low), Some(Pressure::Max)),
            (Pressure::Max, PressureSource::Flag)
        );
        assert_eq!(
            pick(Some(Pressure::Low), None),
            (Pressure::Low, PressureSource::Spec)
        );
        assert_eq!(pick(None, None), (Pressure::High, PressureSource::Project));
        let r = resolve(&plans, &ProjectConfig::default(), None, None).unwrap();
        assert_eq!(
            (r.pressure, r.source),
            (Pressure::Normal, PressureSource::Default)
        );
    }

    #[test]
    fn plans_toml_edits_fields_and_pins_beat_the_plan() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plans.toml");
        fs::write(
            &path,
            "default = \"high\"\n[high]\nworker = \"opencode-go/step-5\"\nruns = 4\n",
        )
        .unwrap();
        let plans = Plans::load(&path).unwrap();
        let project = ProjectConfig {
            pins: Pins {
                ops: Some("opencode-go/longcat-2.5".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let r = resolve(&plans, &project, None, None).unwrap();
        assert_eq!(r.pressure, Pressure::High);
        assert_eq!(r.worker.model.to_string(), "opencode-go/step-5");
        assert_eq!(r.runs, 4);
        assert_eq!(
            r.worker_strong.model.to_string(),
            "opencode-go/qwen4-max#high"
        );
        assert_eq!(
            r.ops,
            Choice {
                model: ModelRef::parse("opencode-go/longcat-2.5").unwrap(),
                pinned: true
            }
        );
    }

    #[test]
    fn refuses_models_that_train_on_prompts_or_leave_go() {
        let plans = built_in();
        for (pin, why) in [
            ("opencode-go/beam-contributor", "train on your prompts"),
            (
                "opencode-go/iceman-contributor-free",
                "train on your prompts",
            ),
            ("anthropic/claude-sonnet-5-5", "opencode-go models only"),
            ("step-5", "provider/model"),
        ] {
            let project = ProjectConfig {
                pins: Pins {
                    worker: Some(pin.into()),
                    ..Default::default()
                },
                ..Default::default()
            };
            let err = resolve(&plans, &project, None, None)
                .unwrap_err()
                .to_string();
            assert!(err.contains(why) && err.contains("pin"), "{pin}: {err}");
        }
    }

    #[test]
    fn a_broken_plans_file_names_itself() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plans.toml");
        fs::write(&path, "[normal]\nwrker = \"x\"\n").unwrap();
        let err = Plans::load(&path).unwrap_err().to_string();
        assert!(err.contains("plans.toml") && err.contains("wrker"), "{err}");
    }

    #[test]
    fn the_catalog_check_catches_unknown_free_and_variantless_models() {
        let plans = built_in();
        let r = resolve(
            &plans,
            &ProjectConfig::default(),
            Some(Pressure::Normal),
            None,
        )
        .unwrap();
        let info = |id: &str, cost: f64, variants: &[&str]| -> ModelInfo {
            serde_json::from_value(serde_json::json!({
                "providerID": "opencode-go",
                "id": id,
                "cost": [{ "input": cost, "output": cost }],
                "variants": variants.iter().map(|v| serde_json::json!({ "id": v })).collect::<Vec<_>>(),
            }))
            .unwrap()
        };
        let catalog = [
            info("qwen4-max", 1.5, &["high", "xhigh"]),
            info("deepseek-v4.1-flash", 0.15, &["low", "max"]),
            info("step-5", 0.0, &[]),
        ];
        let problems = check_catalog(&r, &catalog);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("no variant `high`") && problems[0].contains("low, max"));
        assert!(problems[1].contains("step-5 is free"));
        assert!(check_catalog(&r, &catalog[..0]).len() == 3);
    }
}
