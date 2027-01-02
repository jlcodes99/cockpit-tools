use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestMode {
    #[default]
    Benchmark,
    Fingerprint,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedImagePrompt {
    pub png_base64: String,
    pub caption: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedChallenge {
    pub index: usize,
    pub prompt: String,
    pub expected_count: usize,
    pub lang: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<PreparedImagePrompt>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintOptions {
    pub image: bool,
    pub tokenizer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared_challenges: Option<Vec<Vec<PreparedChallenge>>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFingerprintConfig {
    pub image: bool,
    pub tokenizer: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintSampleSummary {
    pub index: usize,
    pub status: String,
    pub expected_count: usize,
    pub accepted_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u64>,
    pub lang: String,
    pub image_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttft_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_per_second: Option<f64>,
    #[serde(default)]
    pub speed_estimated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintCandidate {
    pub model_id: String,
    pub name: String,
    pub family: String,
    pub score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenizerCandidateSummary {
    pub class_id: String,
    pub label: String,
    pub probability: f64,
    pub tokenizers: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenizerSummary {
    pub status: String,
    pub completed_probes: usize,
    pub total_probes: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_probability: Option<f64>,
    #[serde(default)]
    pub baseline_drift: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_start_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_end_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_match: Option<bool>,
    #[serde(default)]
    pub candidates: Vec<TokenizerCandidateSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintSummary {
    pub phase: String,
    pub image_mode: bool,
    pub tokenizer_enabled: bool,
    pub claimed_model: String,
    #[serde(default)]
    pub response_models: Vec<String>,
    #[serde(default)]
    pub samples: Vec<FingerprintSampleSummary>,
    pub used_outputs: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_verdict: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prediction_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prediction_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family_prediction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability_status: Option<String>,
    #[serde(default)]
    pub candidates: Vec<FingerprintCandidate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_ttft_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_tokens_per_second: Option<f64>,
    #[serde(default)]
    pub speed_estimated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detector_built_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detector_model_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokenizer: Option<TokenizerSummary>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintSampleArtifact {
    pub index: usize,
    pub lang: String,
    pub prompt: String,
    pub expected_count: usize,
    pub image_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_caption: Option<String>,
    pub accepted_count: usize,
    #[serde(default)]
    pub accepted_numbers: Vec<i32>,
    #[serde(default)]
    pub raw_reply: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttft_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_per_second: Option<f64>,
    #[serde(default)]
    pub speed_estimated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintArtifact {
    pub schema_version: u32,
    pub upstream_revision: String,
    pub detector_sha256: String,
    pub bank_built_at: String,
    pub model_count: usize,
    pub sample_count: usize,
    pub transport_profile: String,
    pub claimed_model: String,
    pub samples: Vec<FingerprintSampleArtifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokenizer_report: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintDataStatus {
    pub ready: bool,
    pub calibrated: bool,
    /// Requested model IDs understood by this exact detector, including its aliases.
    pub supported_models: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detector_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_count: Option<usize>,
    pub tokenizer_ready: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokenizer_class_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checked_at: Option<i64>,
    pub stale: bool,
    pub source_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
