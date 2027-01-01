//! Dubias scoring engine. See UPSTREAM.md and LICENSE.
mod analysis;
mod challenge;
mod codec;
mod data;
mod error;
mod features;
mod numeric;
mod ranker;
mod rerank;

pub use challenge::generate_challenges;
pub use error::Error as DubiasError;
use error::Error;
pub use features::parse_numbers;
pub(crate) use features::{minimum_numbers, NumberCounter};
use serde::{Deserialize, Serialize};
/// One model reply and the number count its challenge asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    pub text: String,
    pub expected_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challenge {
    pub lang: String,
    pub id: String,
    pub expected_count: u64,
    pub prompt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Scored,
    Partial,
    Unscorable,
    NotModel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbabilityStatus {
    Unavailable,
    ReferenceCalibrated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisResult {
    pub model: String,
    pub display_name: String,
    pub family: String,
    pub family_name: String,
    pub score: f64,
    pub probability: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub method: String,
    pub run: String,
    pub tau: f64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub index: usize,
    pub parsed_numbers: usize,
    pub minimum_numbers: u64,
    pub accepted: bool,
    pub raw_out_of_range_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    pub autocorrelation: f64,
    pub small_step_share: f64,
    pub model_like: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelVersion {
    pub base_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub insufficient: bool,
    pub label: String,
    pub reason: String,
    /// Always `None`; kept for the shared analysis shape.
    pub threshold: Option<f64>,
    pub method: String,
}

/// The scoring result. Every field is always present, so the shape matches the TS, Go, and Python SDKs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub decision: Decision,
    pub prediction: String,
    pub prediction_name: String,
    pub family_prediction: String,
    pub family_prediction_name: String,
    /// Candidates by ranking score, best first. Empty unless the decision is `Scored` or `Partial`.
    pub results: Vec<AnalysisResult>,
    pub ranking_score: Option<f64>,
    /// Closed-set probability of the top candidate within the reference bank.
    pub probability: Option<f64>,
    pub probability_status: ProbabilityStatus,
    pub probability_scope: Option<String>,
    pub calibration: Option<Calibration>,
    pub used_outputs: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub sequence: Option<Sequence>,
    pub method: String,
    pub model_version: ModelVersion,
    pub evidence: Evidence,
}

pub const REVISION: &str = "9db0f219503bbad738f98d26624992486e47108a";
/// shared/tokenizer-posterior.ts normalizeModel
pub fn normalize_model(model: &str) -> String {
    model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

pub struct Detector {
    data: data::ReferenceData,
}
impl Detector {
    pub fn from_bytes(bundle_json: &[u8], detector_bin: &[u8]) -> Result<Self, DubiasError> {
        Ok(Self {
            data: data::decode_data(
                bundle_json,
                detector_bin,
                "bundle.json",
                "shared_detector.bin",
            )?,
        })
    }
    pub fn built_at(&self) -> &str {
        &self.data.built_at
    }
    pub fn model_count(&self) -> usize {
        self.data.models.len()
    }
    pub(crate) fn has_calibration(&self) -> bool {
        self.data.calibration.is_some()
    }
    pub fn sample_count(&self) -> usize {
        self.data.sample_count
    }
    pub fn match_model(&self, name: &str) -> Option<(&str, &str)> {
        let id = normalize_model(name);
        self.data
            .models
            .iter()
            .find(|m| normalize_model(&m.id) == id || normalize_model(&m.display_name) == id)
            .map(|m| (m.id.as_str(), m.family.as_str()))
    }
    pub fn analyze(&self, outputs: &[Output], strict: bool) -> Analysis {
        analysis::analyze_outputs(outputs, &self.data, strict).unwrap_or_else(|err| {
            let mut missing =
                analysis::score(&[], &self.data, true).expect("empty input is unscorable");
            missing.evidence.reason = err.to_string();
            missing
        })
    }
}

#[cfg(test)]
mod conformance;
