//! Pelican fingerprint attempts. Runtime-only images, credentials and stop controls.
use super::stream::{Api, Reply};
use super::*;
use crate::modules::{
    codex_local_access::{self as access, PelicanQuotaSnapshot},
    dubias_core::{self as core, Analysis, Decision},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

#[path = "codex_pelican_fingerprint_image.rs"]
mod prompt_image;

static HTTP: Semaphore = Semaphore::const_new(12);
const IMAGE_REQUIRED: &str = "pelican.error.fingerprintImageRequired";
const IMAGE_FAILED: &str = "pelican.error.fingerprintImageFailed";
const INVALID: &str = "pelican.error.invalidRequest";

pub fn prepare_challenges(target_count: usize) -> Result<Vec<Vec<PreparedChallenge>>, String> {
    if !(1..=MAX_BATCH_ACCOUNTS).contains(&target_count) {
        return Err(INVALID.into());
    }
    Ok((0..target_count)
        .map(|_| {
            core::generate_challenges(3)
                .into_iter()
                .enumerate()
                .map(|(index, c)| PreparedChallenge {
                    index,
                    prompt: c.prompt,
                    expected_count: c.expected_count as usize,
                    lang: c.lang,
                    image: None,
                })
                .collect()
        })
        .collect())
}
fn valid_png(image: &PreparedImagePrompt) -> bool {
    if image.caption.trim().is_empty()
        || image.caption.len() > 4096
        || image.png_base64.len() > 8 * 1024 * 1024
    {
        return false;
    }
    let Ok(bytes) = STANDARD.decode(&image.png_base64) else {
        return false;
    };
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        || bytes.len() < 57
        || !bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
    {
        return false;
    }
    let dimension =
        |offset: usize| u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
    (1..=8192).contains(&dimension(16))
        && (1..=8192).contains(&dimension(20))
        && u64::from(dimension(16)) * u64::from(dimension(20)) <= 16_777_216
        && tauri::image::Image::from_bytes(&bytes).is_ok()
}
fn groups(
    config: &BatchFingerprintConfig,
    count: usize,
    prepared: Option<Vec<Vec<PreparedChallenge>>>,
) -> Result<Vec<Vec<PreparedChallenge>>, String> {
    let invalid = if config.image {
        IMAGE_REQUIRED
    } else {
        INVALID
    };
    let groups = match prepared {
        Some(groups) => groups,
        None if config.image => {
            let mut groups = prepare_challenges(count)?;
            for group in &mut groups {
                for challenge in group {
                    challenge.image = Some(
                        prompt_image::render_prompt_image(&challenge.prompt)
                            .map_err(|_| IMAGE_FAILED.to_string())?,
                    );
                }
            }
            groups
        }
        None => return prepare_challenges(count),
    };
    if groups.len() != count {
        return Err(invalid.into());
    }
    for group in &groups {
        let mut lengths = HashSet::new();
        if group.len() != 3 {
            return Err(invalid.into());
        }
        for (i, c) in group.iter().enumerate() {
            if c.index != i
                || !(292..=332).contains(&c.expected_count)
                || !lengths.insert(c.expected_count)
                || c.lang.is_empty()
                || c.lang.len() > 32
                || c.prompt.trim().is_empty()
                || c.prompt.len() > 16384
                || c.image.is_some() != config.image
                || c.image.as_ref().is_some_and(|v| !valid_png(v))
            {
                return Err(invalid.into());
            }
        }
    }
    Ok(groups)
}

pub(super) struct Runtime {
    data: cache::Reference,
    challenges: Vec<Mutex<Vec<PreparedChallenge>>>,
    stops: Vec<watch::Sender<bool>>,
}
impl Runtime {
    pub async fn prepare(
        batch: &mut Batch,
        prepared: Option<Vec<Vec<PreparedChallenge>>>,
        retry: Option<usize>,
    ) -> Result<Option<Self>, String> {
        if batch.mode != TestMode::Fingerprint {
            return Ok(None);
        }
        let config = batch.fingerprint.clone().ok_or(INVALID)?;
        let count = if retry.is_some() {
            1
        } else {
            batch.items.len()
        };
        let tokenizer = config.tokenizer;
        let data = cache::pin_for_manual(tokenizer).await?;
        let groups = tokio::task::spawn_blocking(move || groups(&config, count, prepared))
            .await
            .map_err(|_| INVALID)??;
        let runtime = Self {
            data,
            challenges: (0..batch.items.len())
                .map(|_| Mutex::new(Vec::new()))
                .collect(),
            stops: (0..batch.items.len())
                .map(|_| watch::channel(false).0)
                .collect(),
        };
        for (i, group) in groups.into_iter().enumerate() {
            runtime.queue(batch, retry.unwrap_or(i), group)?;
        }
        Ok(Some(runtime))
    }
    pub async fn retry_group(
        config: BatchFingerprintConfig,
        prepared: Option<Vec<PreparedChallenge>>,
    ) -> Result<Vec<PreparedChallenge>, String> {
        tokio::task::spawn_blocking(move || groups(&config, 1, prepared.map(|p| vec![p])))
            .await
            .map_err(|_| INVALID)??
            .pop()
            .ok_or_else(|| INVALID.into())
    }
    pub fn queue(
        &self,
        batch: &mut Batch,
        index: usize,
        group: Vec<PreparedChallenge>,
    ) -> Result<(), String> {
        let config = batch.fingerprint.as_ref().ok_or(INVALID)?;
        let item = &mut batch.items[index];
        let claimed = item
            .provider
            .as_ref()
            .map(|s| s.target.model.clone())
            .unwrap_or_else(|| batch.model.trim().to_owned());
        item.fingerprint = Some(FingerprintSummary {
            phase: "preparing".into(),
            image_mode: config.image,
            tokenizer_enabled: config.tokenizer,
            claimed_model: claimed,
            detector_built_at: Some(self.data.detector.built_at().into()),
            detector_model_count: Some(self.data.detector.model_count()),
            samples: group
                .iter()
                .map(|c| FingerprintSampleSummary {
                    index: c.index,
                    expected_count: c.expected_count,
                    lang: c.lang.clone(),
                    image_mode: config.image,
                    status: "queued".into(),
                    ..Default::default()
                })
                .collect(),
            tokenizer: config.tokenizer.then(|| TokenizerSummary {
                status: "pending".into(),
                total_probes: tokenizer::MAX,
                ..Default::default()
            }),
            ..Default::default()
        });
        *self.challenges[index].lock().map_err(|_| lock_error())? = group;
        self.stops[index].send_replace(false);
        Ok(())
    }
    pub fn release(&self, index: usize) {
        if let Ok(mut v) = self.challenges[index].lock() {
            v.clear();
        }
    }
}

pub fn stop_probe(batch_id: String, item_id: Option<String>) -> Result<Batch, String> {
    let job = find_active(&batch_id)?.ok_or("pelican.error.historyMissing")?;
    let runtime = job.fingerprint.as_ref().ok_or(INVALID)?;
    if let Some(id) = &item_id {
        if !job.snapshot()?.items.iter().any(|i| i.id == *id) {
            return Err("pelican.error.artifactMissing".into());
        }
    }
    job.update(|batch| {
        for (i, item) in batch.items.iter_mut().enumerate() {
            if item_id.as_ref().is_some_and(|id| id != &item.id) {
                continue;
            }
            if let Some(t) = item.fingerprint.as_mut().and_then(|f| f.tokenizer.as_mut()) {
                if matches!(t.status.as_str(), "running" | "pending") {
                    runtime.stops[i].send_replace(true);
                    t.status = "stopped".into();
                }
            }
        }
    })
}

fn body(
    api: Api,
    official: bool,
    model: &str,
    prompt: &str,
    image: Option<&PreparedImagePrompt>,
    probe: bool,
    effort: Option<&str>,
) -> Value {
    let text = image.map_or(prompt, |i| i.caption.as_str());
    let png = |i: &PreparedImagePrompt| format!("data:image/png;base64,{}", i.png_base64);
    let effort = if probe {
        None
    } else {
        effort
            .map(str::trim)
            .filter(|e| !e.is_empty() && *e != "default")
    };
    match api {
        Api::Responses => {
            let mut content = vec![json!({"type":"input_text","text":text})];
            if let Some(i) = image {
                content.push(json!({"type":"input_image","image_url":png(i)}));
            }
            let mut b = json!({"model":model,"input":[{"type":"message","role":"user","content":content}],"stream":true,"store":false});
            if official {
                b["instructions"] = json!("");
            }
            if let Some(e) = effort {
                b["reasoning"] = json!({"effort": e});
            }
            b
        }
        Api::Chat => {
            let content = if let Some(i) = image {
                json!([{"type":"text","text":text},{"type":"image_url","image_url":{"url":png(i)}}])
            } else {
                json!(text)
            };
            let mut b = json!({"model":model,"messages":[{"role":"user","content":content}],"stream":true,"stream_options":{"include_usage":true}});
            if let Some(e) = effort {
                b["reasoning_effort"] = json!(e);
            }
            b
        }
        Api::Anthropic => {
            let content = if let Some(i) = image {
                json!([{"type":"text","text":text},{"type":"image","source":{"type":"base64","media_type":"image/png","data":i.png_base64}}])
            } else {
                json!(text)
            };
            let mut b = json!({"model":model,"messages":[{"role":"user","content":content}],"stream":true,"max_tokens":if probe{16}else{8192}});
            if let Some(e) = effort {
                if e == "none" {
                    b["thinking"] = json!({"type": "disabled"});
                } else {
                    b["thinking"] = json!({"type": "adaptive"});
                    b["output_config"] = json!({"effort": e});
                }
            }
            b
        }
    }
}

struct Provider {
    client: reqwest::Client,
    url: String,
    api_key: String,
    wire: String,
    scheme: Option<String>,
}
enum Route {
    Account(Box<access::PelicanFingerprintAccount>),
    Provider(Provider),
}
struct Target {
    route: Route,
    api: Api,
    model: String,
    effort: Option<String>,
    profile: String,
    quota: Mutex<Option<PelicanQuotaSnapshot>>,
}
impl Target {
    async fn account(id: &str, model: String, effort: Option<String>) -> Result<Self, String> {
        let account = access::prepare_pelican_fingerprint(id).await?;
        let profile = if account.independent() {
            "official-authorization"
        } else {
            "official-oauth"
        };
        Ok(Self {
            route: Route::Account(Box::new(account)),
            api: Api::Responses,
            model,
            effort,
            profile: profile.into(),
            quota: Mutex::new(None),
        })
    }

    async fn prepare(
        item: &Item,
        batch_id: &str,
        model: String,
        effort: Option<String>,
    ) -> Result<Self, String> {
        let (route, api, profile) = if let Some(source) = &item.provider {
            let cfg = provider::request(source, batch_id, "").await?;
            let base = cfg.base_url.trim_end_matches('/');
            let endpoint = |suffix: &str| {
                if base.ends_with(suffix) {
                    base.to_owned()
                } else {
                    format!("{base}{suffix}")
                }
            };
            let (api, url) = match cfg.wire_api.as_str() {
                "anthropic" => (
                    Api::Anthropic,
                    crate::modules::codex_native_api::anthropic::endpoint(base, "messages")
                        .map_err(|_| INVALID)?,
                ),
                "chat_completions" => (Api::Chat, endpoint("/chat/completions")),
                "responses" => (Api::Responses, endpoint("/responses")),
                _ => return Err(INVALID.into()),
            };
            let client = crate::utils::http::platform_client_builder("codex")?
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .connect_timeout(Duration::from_secs(30))
                .build()
                .map_err(|_| "PELICAN_NETWORK")?;
            let profile = format!("provider-{}", cfg.wire_api);
            (
                Route::Provider(Provider {
                    client,
                    url,
                    api_key: cfg.api_key,
                    wire: cfg.wire_api,
                    scheme: cfg.auth_scheme,
                }),
                api,
                profile,
            )
        } else {
            return Self::account(&item.account_id, model, effort).await;
        };
        Ok(Self {
            route,
            api,
            model,
            effort,
            profile,
            quota: Mutex::new(None),
        })
    }
    fn oauth(&self) -> bool {
        matches!(&self.route,Route::Account(a) if !a.independent())
    }
    fn header_quota(&self) -> Option<PelicanQuotaSnapshot> {
        self.quota.lock().ok()?.clone()
    }
    async fn request(
        &self,
        text: &str,
        image: Option<&PreparedImagePrompt>,
        expected: Option<usize>,
        progress: impl Fn(usize),
    ) -> Result<Reply, String> {
        let _permit = HTTP.acquire().await.map_err(|_| lock_error())?;
        let body = body(
            self.api,
            matches!(self.route, Route::Account(_)),
            &self.model,
            text,
            image,
            expected.is_none(),
            self.effort.as_deref(),
        );
        let call = async {
            let (response, start, key) = match &self.route {
                Route::Account(a) => {
                    let (response, start) = Box::pin(a.send(&body)).await?;
                    if let Some(snapshot) = a.quota(&response) {
                        *self.quota.lock().map_err(|_| lock_error())? = Some(snapshot);
                    }
                    (response, start, "")
                }
                Route::Provider(p) => {
                    let builder =
                        crate::modules::codex_provider_protocol::authenticate_provider_request(
                            p.client.post(&p.url).header("accept", "text/event-stream"),
                            &p.wire,
                            p.scheme.as_deref(),
                            &p.api_key,
                        )
                        .json(&body);
                    let start = Instant::now();
                    let response = builder.send().await.map_err(|_| "PELICAN_NETWORK")?;
                    (response, start, p.api_key.as_str())
                }
            };
            Ok::<_, String>((response, start, key))
        };
        let (response, start, key) = tokio::time::timeout(Duration::from_secs(120), call)
            .await
            .map_err(|_| "PELICAN_TIMEOUT")??;
        Ok(stream::consume(response, self.api, expected, start, key, progress).await)
    }
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        None
    } else {
        Some((v[(n - 1) / 2] + v[n / 2]) / 2.)
    }
}

fn model_verdict(
    claimed: (&str, &str),
    prediction: &str,
    family: &str,
    probability: f64,
    minimum: u8,
) -> &'static str {
    if probability < f64::from(minimum) / 100.0 {
        "low_confidence"
    } else if prediction == claimed.0 {
        "match"
    } else if family == claimed.1 {
        "same_family"
    } else {
        "mismatch"
    }
}

// Scheduled checks never register an ActiveBatch or store prompts, replies or credentials.
// A partial or uncalibrated ranking is informative in the manual view only.
#[derive(Debug)]
pub(super) struct Reading {
    pub verdict: String,
    pub prediction: Option<String>,
    pub probability: Option<f64>,
}

impl Reading {
    pub fn skipped(reason: &str) -> Self {
        Self {
            verdict: reason.into(),
            prediction: None,
            probability: None,
        }
    }

    fn scored(claimed: (&str, &str), analysis: &Analysis, minimum: u8) -> Self {
        if analysis.decision == Decision::NotModel {
            return Self::skipped("not_model");
        }
        if analysis.decision != Decision::Scored
            || analysis.used_outputs != 3
            || analysis.prediction.trim().is_empty()
        {
            return Self::skipped("unscorable");
        }
        let Some(probability) = analysis.probability.filter(|p| {
            (0.0..=1.0).contains(p)
                && analysis.probability_status == core::ProbabilityStatus::ReferenceCalibrated
        }) else {
            return Self::skipped("uncalibrated");
        };
        Self {
            verdict: model_verdict(
                claimed,
                &analysis.prediction,
                &analysis.family_prediction,
                probability,
                minimum,
            )
            .into(),
            prediction: Some(analysis.prediction.clone()),
            probability: Some(probability),
        }
    }
}

pub(super) async fn scheduled(
    id: &str,
    model: &str,
    effort: &str,
    minimum: u8,
) -> Result<Reading, String> {
    let Ok(data) = cache::pin(false).await else {
        return Ok(Reading::skipped("reference_unavailable"));
    };
    if !data.detector.has_calibration() {
        return Ok(Reading::skipped("uncalibrated"));
    }
    let Some(claimed) = data.detector.match_model(model) else {
        // No comparison is possible. Avoid billing three probes for an unlisted model.
        return Ok(Reading::skipped("unlisted"));
    };
    if !monitor::model_is_available(model).await {
        return Ok(Reading::skipped("preset_unavailable"));
    }
    let challenges = prepare_challenges(1)?.pop().ok_or(INVALID)?;
    let target = Box::pin(Target::account(id, model.into(), Some(effort.into()))).await?;
    let replies = futures::future::join_all(
        challenges
            .iter()
            .map(|c| target.request(&c.prompt, None, Some(c.expected_count), |_| {})),
    )
    .await;
    let mut outputs = Vec::with_capacity(3);
    for (challenge, reply) in challenges.iter().zip(replies) {
        let reply = reply?;
        if reply.error.is_some() {
            return Ok(Reading::skipped("failed"));
        }
        outputs.push(core::Output {
            text: reply.accepted_text,
            expected_count: challenge.expected_count as u64,
        });
    }
    let detector = data.detector.clone();
    let analysis = tokio::task::spawn_blocking(move || detector.analyze(&outputs, true))
        .await
        .map_err(|_| "pelican.error.workerFailed")?;
    Ok(Reading::scored(claimed, &analysis, minimum))
}

fn summarize(
    summary: &mut FingerprintSummary,
    analysis: &Analysis,
    detector: &core::Detector,
) -> Value {
    let candidates: Vec<_> = analysis
        .results
        .iter()
        .map(|r| FingerprintCandidate {
            model_id: r.model.clone(),
            name: r.display_name.clone(),
            family: r.family.clone(),
            score: r.score,
            probability: r.probability,
        })
        .collect();
    summary.candidates = candidates.iter().take(5).cloned().collect();
    summary.used_outputs = analysis.used_outputs;
    summary.decision = json!(analysis.decision).as_str().map(str::to_owned);
    summary.probability_status = json!(analysis.probability_status)
        .as_str()
        .map(str::to_owned);
    summary.probability = analysis.probability;
    if !candidates.is_empty() {
        summary.prediction_id = Some(analysis.prediction.clone());
        summary.prediction_name = Some(analysis.prediction_name.clone());
        summary.family_prediction = Some(analysis.family_prediction.clone());
    }
    for sample in &summary.samples {
        if let Some(m) = &sample.response_model {
            if !summary.response_models.contains(m) {
                summary.response_models.push(m.clone());
            }
        }
    }
    let claimed = detector.match_model(&summary.claimed_model);
    if summary.response_models.len() > 1 {
        summary.warnings.push("response_model_changed".into());
    }
    if claimed.is_none() {
        summary.warnings.push("claimed_model_unlisted".into());
    }
    if analysis.used_outputs < 3 {
        summary.warnings.push("partial_samples".into());
    }
    if analysis.decision == Decision::Scored && analysis.probability.is_none() {
        summary.warnings.push("calibration_unavailable".into());
    }
    // The closed-set top candidate must have a majority before claiming a match or mismatch.
    let verdict = match (analysis.decision, claimed) {
        (Decision::NotModel, _) => {
            summary.warnings.push("sequence_rejected".into());
            "not_model"
        }
        (Decision::Unscorable, _) => "unscorable",
        (_, None) => "unlisted",
        (_, Some(expected)) => model_verdict(
            expected,
            &analysis.prediction,
            &analysis.family_prediction,
            analysis.probability.unwrap_or_default(),
            75,
        ),
    };
    if verdict == "low_confidence" {
        summary.warnings.push("low_confidence".into());
    }
    summary.match_verdict = Some(verdict.into());
    summary.median_ttft_ms = median(
        summary
            .samples
            .iter()
            .filter_map(|s| s.ttft_ms.map(|n| n as f64))
            .collect(),
    )
    .map(|n| n.round() as u64);
    summary.median_tokens_per_second = median(
        summary
            .samples
            .iter()
            .filter_map(|s| s.tokens_per_second)
            .collect(),
    );
    summary.speed_estimated = summary.samples.iter().any(|s| s.speed_estimated);
    let mut value = json!(analysis);
    value["candidates"] = json!(candidates);
    value
}

// Only the numbered challenges belong in the fingerprint reasoning metric.
// Later tokenizer probes contribute to billing, but are not challenge samples.
fn sample_reasoning_tokens(usage: &Value) -> Option<u64> {
    [usage, &usage["output_tokens_details"], &usage["completion_tokens_details"]]
        .into_iter()
        .find_map(|part| {
            part["reasoning_tokens"].as_u64().or_else(|| part["reasoningTokens"].as_u64())
        })
}

#[derive(Default)]
struct Usage {
    input: Option<u64>,
    output: Option<u64>,
}
impl Usage {
    fn add(&mut self, api: Api, raw: Option<&Value>) {
        let Some(u) = raw else { return };
        let add = |sum: &mut Option<u64>, v: Option<u64>| {
            if let Some(n) = v {
                *sum = Some(sum.unwrap_or_default().saturating_add(n))
            }
        };
        add(&mut self.input, tokenizer::input_tokens(api, u));
        add(
            &mut self.output,
            u[if api == Api::Chat {
                "completion_tokens"
            } else {
                "output_tokens"
            }]
            .as_u64(),
        );
    }
    fn value(&self) -> Option<Value> {
        let mut usage = json!({});
        if let Some(n) = self.input {
            usage["input_tokens"] = json!(n);
        }
        if let Some(n) = self.output {
            usage["output_tokens"] = json!(n);
        }
        if let (Some(i), Some(o)) = (self.input, self.output) {
            usage["total_tokens"] = json!(i.saturating_add(o));
        }
        (self.input.is_some() || self.output.is_some()).then_some(usage)
    }
}

async fn quota(id: &str) -> Option<PelicanQuotaSnapshot> {
    let _permit = HTTP.acquire().await.ok()?;
    let q = tokio::time::timeout(
        Duration::from_secs(15),
        crate::modules::codex_quota::refresh_account_quota(id),
    )
    .await
    .ok()?
    .ok()?;
    access::pelican_quota_snapshot_from_codex_quota(&q)
}
fn sample_artifact(c: &PreparedChallenge, r: Reply) -> FingerprintSampleArtifact {
    let numbers = core::parse_numbers(&r.accepted_text);
    FingerprintSampleArtifact {
        index: c.index,
        lang: c.lang.clone(),
        prompt: c.prompt.clone(),
        expected_count: c.expected_count,
        image_mode: c.image.is_some(),
        image_caption: c.image.as_ref().map(|i| i.caption.clone()),
        accepted_count: r.count,
        accepted_numbers: numbers
            .into_iter()
            .take(r.count)
            .map(|x| x as i32)
            .collect(),
        raw_reply: r.raw,
        response_model: r.model,
        response_id: r.id,
        ttft_ms: r.ttft,
        tokens_per_second: r.speed,
        speed_estimated: r.estimated,
        usage: r.usage,
        error: r.error,
    }
}
async fn save(batch_id: &str, item_id: &str, artifact: FingerprintArtifact) -> Result<(), String> {
    store::save_artifact(
        batch_id.into(),
        item_id.into(),
        Artifact {
            raw_reply: String::new(),
            html: None,
            fingerprint: Some(artifact),
        },
    )
    .await
}

pub(super) async fn run(job: &ActiveBatch, index: usize, batch: &Batch) -> Result<(), String> {
    let runtime = job.fingerprint.as_ref().ok_or(INVALID)?;
    let item = &batch.items[index];
    let claimed = item
        .fingerprint
        .as_ref()
        .ok_or(INVALID)?
        .claimed_model
        .clone();
    let group = std::mem::take(&mut *runtime.challenges[index].lock().map_err(|_| lock_error())?);
    let effort = (!batch.effort.trim().is_empty()).then(|| batch.effort.trim().to_owned());
    let target = Box::pin(Target::prepare(item, &batch.id, claimed.clone(), effort)).await?;
    let before = if target.oauth() {
        quota(&item.account_id).await
    } else {
        None
    };
    job.update(|b| {
        if let Some(fp) = b.items[index].fingerprint.as_mut() {
            fp.phase = "sampling".into();
            for s in &mut fp.samples {
                s.status = "running".into();
            }
        }
    })?;
    let mut usage = Usage::default();
    let mut outputs = vec![];
    let mut samples = vec![];
    let target_ref = &target;
    let replies = futures::future::join_all(group.iter().map(|c| async move {
        let result = target_ref
            .request(&c.prompt, c.image.as_ref(), Some(c.expected_count), |n| {
                let _ = job.update_stream(index, |item| {
                    if let Some(fp) = item.fingerprint.as_mut() {
                        fp.samples[c.index].accepted_count = n;
                    }
                });
            })
            .await;
        let r = result.unwrap_or_else(|error| {
            let mut r = Reply::default();
            r.error = Some(error);
            r
        });
        let _ = job.update(|b| {
            if let Some(fp) = b.items[index].fingerprint.as_mut() {
                let s = &mut fp.samples[c.index];
                s.reasoning_tokens = r.usage.as_ref().and_then(sample_reasoning_tokens);
                s.accepted_count = r.count;
                s.status = if r.error.is_none() {
                    "completed"
                } else {
                    "failed"
                }
                .into();
                s.response_model = r.model.clone();
                s.ttft_ms = r.ttft;
                s.tokens_per_second = r.speed;
                s.speed_estimated = r.estimated;
                s.error = r.error.clone();
            }
        });
        r
    }))
    .await;
    for (c, reply) in group.iter().zip(replies) {
        usage.add(target.api, reply.usage.as_ref());
        let text = if reply.error.is_none() {
            reply.accepted_text.clone()
        } else {
            String::new()
        };
        samples.push(sample_artifact(c, reply));
        outputs.push(core::Output {
            text,
            expected_count: c.expected_count as u64,
        });
    }
    drop(group);
    let snapshot = job.update(|b| {
        if let Some(fp) = b.items[index].fingerprint.as_mut() {
            fp.phase = "scoring".into();
        }
    })?;
    let mut fp = snapshot.items[index].fingerprint.clone().ok_or(INVALID)?;
    let detector = runtime.data.detector.clone();
    let analysis = tokio::task::spawn_blocking(move || detector.analyze(&outputs, false))
        .await
        .map_err(|_| "pelican.error.workerFailed")?;
    let full = summarize(&mut fp, &analysis, &runtime.data.detector);
    let mut artifact = FingerprintArtifact {
        schema_version: 1,
        upstream_revision: core::REVISION.into(),
        detector_sha256: runtime.data.sha.clone(),
        bank_built_at: runtime.data.detector.built_at().into(),
        model_count: runtime.data.detector.model_count(),
        sample_count: runtime.data.detector.sample_count(),
        transport_profile: target.profile.clone(),
        claimed_model: claimed.clone(),
        samples,
        analysis: Some(full),
        tokenizer_report: None,
    };
    let failed = fp.samples.iter().all(|s| s.status == "failed");
    let stopped = *runtime.stops[index].borrow();
    let probe = fp.tokenizer_enabled && !stopped && !failed;
    fp.phase = if probe { "probing" } else { "finished" }.into();
    if let Some(t) = fp.tokenizer.as_mut() {
        t.status = if stopped {
            "stopped"
        } else if failed {
            "unavailable"
        } else {
            "running"
        }
        .into();
    }
    job.update(|b| {
        let i = &mut b.items[index];
        i.usage = usage.value();
        i.response_model = fp.response_models.first().cloned();
        i.response_id = artifact.samples.iter().find_map(|s| s.response_id.clone());
        i.quota = pelican_quota_usage(before.as_ref(), target.header_quota().as_ref());
        i.fingerprint = Some(fp.clone());
    })?;
    if probe {
        save(&batch.id, &item.id, artifact.clone()).await?;
        persist(job).await?;
        let bank = runtime
            .data
            .bank
            .clone()
            .ok_or("pelican.error.fingerprintDataUnavailable")?;
        let probe_usage = Mutex::new(usage);
        let totals = &probe_usage;
        let (summary, report) = tokenizer::run(
            bank,
            &claimed,
            target.api,
            |text| async move {
                let reply = tokio::time::timeout(
                    Duration::from_secs(90),
                    target_ref.request(&text, None, None, |_| {}),
                )
                .await
                .map_err(|_| "PELICAN_TIMEOUT")??;
                totals
                    .lock()
                    .map_err(|_| lock_error())?
                    .add(target_ref.api, reply.usage.as_ref());
                Ok(reply)
            },
            runtime.stops[index].subscribe(),
            job.cancel.subscribe(),
            |t| {
                let _ = job.update_stream(index, |i| {
                    if let Some(f) = i.fingerprint.as_mut() {
                        if !*runtime.stops[index].borrow() {
                            f.tokenizer = Some(t.clone());
                        }
                    }
                });
            },
        )
        .await;
        usage = probe_usage.into_inner().map_err(|_| lock_error())?;
        if summary.baseline_drift {
            fp.warnings.push("baseline_drift".into());
        }
        fp.tokenizer = Some(summary);
        artifact.tokenizer_report = Some(report);
    }
    let after = if target.oauth() {
        quota(&item.account_id)
            .await
            .or_else(|| target.header_quota())
    } else {
        None
    };
    fp.phase = "finished".into();
    let error = failed.then(|| {
        fp.samples
            .iter()
            .find_map(|s| s.error.clone())
            .unwrap_or_else(|| "pelican.error.workerFailed".into())
    });
    save(&batch.id, &item.id, artifact).await?;
    job.update(|b| {
        let i = &mut b.items[index];
        i.quota = pelican_quota_usage(before.as_ref(), after.as_ref());
        i.usage = usage.value();
        i.fingerprint = Some(fp);
        i.status = if failed { "failed" } else { "completed" }.into();
        i.error = error;
        i.finished_at = Some(now());
    })?;
    if let Err(error) = persist(job).await {
        job.storage_error(error);
    }
    Ok(())
}

pub(super) fn interrupt(item: &mut Item, status: &str) {
    if let Some(fp) = item.fingerprint.as_mut() {
        fp.phase = "finished".into();
        for s in &mut fp.samples {
            if matches!(s.status.as_str(), "running" | "queued") {
                s.status = status.into();
            }
        }
        if let Some(t) = fp.tokenizer.as_mut() {
            if matches!(t.status.as_str(), "running" | "pending") {
                t.status = "stopped".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires DUBIAS_REF and DUBIAS_DATA"]
    fn scheduled_strict_scoring_with_official_outputs() {
        use std::{fs, path::PathBuf};
        let data = PathBuf::from(std::env::var_os("DUBIAS_DATA").unwrap());
        let upstream = PathBuf::from(std::env::var_os("DUBIAS_REF").unwrap());
        let detector = core::Detector::from_bytes(
            &fs::read(data.join("bundle.json")).unwrap(),
            &fs::read(data.join("shared_detector.bin")).unwrap(),
        )
        .unwrap();
        let cases: Value = serde_json::from_slice(
            &fs::read(upstream.join("sdk/conformance/analyze.json")).unwrap(),
        )
        .unwrap();
        let mut scored = 0;
        let mut skipped = 0;
        for case in cases["cases"].as_array().unwrap() {
            let outputs: Vec<core::Output> =
                serde_json::from_value(case["outputs"].clone()).unwrap();
            let analysis = detector.analyze(&outputs, true);
            let other = detector.match_model("gpt-5.5").unwrap();
            let reading = Reading::scored(other, &analysis, 75);
            if case["expected"]["decision"] != "scored" {
                assert!(reading.probability.is_none());
                assert!(reading.prediction.is_none());
                skipped += 1;
                continue;
            }
            let expected = case["expected"]["prediction"].as_str().unwrap();
            let claimed = detector.match_model(expected).unwrap();
            assert_eq!(reading.prediction.as_deref(), Some(expected));
            assert_eq!(reading.verdict, "mismatch");
            assert_eq!(Reading::scored(claimed, &analysis, 75).verdict, "match");
            assert_eq!(
                Reading::scored(claimed, &analysis, 100).verdict,
                "low_confidence"
            );
            scored += 1;
        }
        assert!(scored > 0 && skipped > 0);
    }

    #[test]
    fn scheduled_fingerprint_requires_complete_calibrated_evidence() {
        let mut analysis: Analysis = serde_json::from_value(json!({
            "decision":"scored", "prediction":"model", "prediction_name":"Model",
            "family_prediction":"family", "family_prediction_name":"Family",
            "results":[], "probability":0.75, "probability_status":"reference_calibrated",
            "used_outputs":3, "diagnostics":[], "method":"test",
            "model_version":{"base_sha256":"fixture"},
            "evidence":{"insufficient":false,"label":"","reason":"","method":"test"}
        }))
        .unwrap();
        let classify = |a: &Analysis, limit| Reading::scored(("model", "family"), a, limit).verdict;
        assert_eq!(classify(&analysis, 75), "match");
        assert_eq!(classify(&analysis, 76), "low_confidence");
        analysis.prediction = "other".into();
        assert_eq!(classify(&analysis, 75), "same_family");
        analysis.family_prediction = "elsewhere".into();
        assert_eq!(classify(&analysis, 75), "mismatch");
        for p in [None, Some(f64::NAN), Some(-0.1), Some(1.01)] {
            analysis.probability = p;
            assert_eq!(classify(&analysis, 75), "uncalibrated");
        }
        analysis.probability = Some(0.12);
        analysis.probability_status = core::ProbabilityStatus::Unavailable;
        assert_eq!(classify(&analysis, 75), "uncalibrated");
        analysis.probability_status = core::ProbabilityStatus::ReferenceCalibrated;
        analysis.used_outputs = 2;
        assert_eq!(classify(&analysis, 75), "unscorable");
        analysis.used_outputs = 3;
        for decision in [Decision::Partial, Decision::Unscorable, Decision::NotModel] {
            analysis.decision = decision;
            assert!(Reading::scored(("model", "family"), &analysis, 75)
                .probability
                .is_none());
        }
    }

    #[test]
    fn no_benchmark_defaults_or_images_in_snapshots() {
        let old: StartRequest = serde_json::from_value(json!({"accountIds":["test"]})).unwrap();
        assert_eq!(old.mode, TestMode::Benchmark);
        let artifact: Artifact = serde_json::from_value(json!({})).unwrap();
        assert!(artifact.raw_reply.is_empty() && artifact.fingerprint.is_none());
        let old:Batch=serde_json::from_value(json!({
            "id":"test","revision":1,"createdAt":0,"status":"completed","prompt":"","model":"","effort":"low",
            "concurrency":3,"transport":"direct-chat","deliveryInstructions":"","items":[]
        })).unwrap();
        assert_eq!(old.mode, TestMode::Benchmark);
        assert!(old.fingerprint.is_none());
        let request:StartRequest=serde_json::from_value(json!({
            "mode":"fingerprint","fingerprint":{"image":true,"tokenizer":true},
            "accountIds":["a"],"providerTargets":[{"providerId":"p","apiKeyId":"k","model":"other"}],"model":"model"
        })).unwrap();
        assert_eq!(request.mode, TestMode::Fingerprint);
        assert!(request.fingerprint.unwrap().tokenizer);
        assert_eq!(
            json!(BatchFingerprintConfig {
                image: true,
                tokenizer: true
            }),
            json!({"image":true,"tokenizer":true})
        );
    }

    #[test]
    fn prepared_group_validation() {
        assert!(prepare_challenges(0).is_err() && prepare_challenges(201).is_err());
        let mut data = prepare_challenges(2).unwrap();
        assert!(groups(&Default::default(), 2, Some(data.clone())).is_ok());
        let config = BatchFingerprintConfig {
            image: true,
            tokenizer: false,
        };
        let generated = groups(&config, 2, None).unwrap();
        assert_eq!(generated.len(), 2);
        assert!(generated
            .iter()
            .flatten()
            .all(|challenge| challenge.image.as_ref().is_some_and(valid_png)));
        assert_eq!(
            groups(&config, 2, Some(data.clone())).unwrap_err(),
            IMAGE_REQUIRED
        );
        for c in data.iter_mut().flatten() {
            c.image=Some(PreparedImagePrompt{caption:"caption".into(),png_base64:"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".into()});
        }
        assert!(groups(&config, 2, Some(data.clone())).is_ok());
        assert!(groups(&config, 1, Some(data.clone())).is_err());
        data[0][2].image.as_mut().unwrap().png_base64 = "AAAA".into();
        assert!(groups(&config, 2, Some(data)).is_err());
    }

    #[test]
    fn clean_wire_contract() {
        let image = PreparedImagePrompt {
            caption: "read".into(),
            png_base64: "abc".into(),
        };
        let official = body(Api::Responses, true, "x", "probe", None, true, Some("high"));
        assert_eq!(
            official,
            json!({"model":"x","stream":true,"store":false,"instructions":"",
            "input":[{"type":"message","role":"user","content":[{"type":"input_text","text":"probe"}]}]})
        );
        for api in [Api::Responses, Api::Chat, Api::Anthropic] {
            let b = body(api, false, "x", "hidden prompt", Some(&image), false, None);
            assert!(!b.to_string().contains("hidden prompt"));
            for key in [
                "system",
                "instructions",
                "tools",
                "reasoning",
                "reasoning_effort",
                "thinking",
                "output_config",
                "tool_choice",
                "max_output_tokens",
                "seed",
                "temperature",
                "top_p",
                "logprobs",
                "previous_response_id",
            ] {
                assert!(b.get(key).is_none());
            }
            assert_eq!(b["stream"], true);
            match api {
                Api::Responses => assert_eq!(
                    b["input"][0]["content"][1],
                    json!({"type":"input_image","image_url":"data:image/png;base64,abc"})
                ),
                Api::Chat => {
                    assert_eq!(b["stream_options"]["include_usage"], true);
                    assert_eq!(
                        b["messages"][0]["content"][1]["image_url"]["url"],
                        "data:image/png;base64,abc"
                    );
                }
                Api::Anthropic => {
                    assert_eq!(b["max_tokens"], 8192);
                    assert_eq!(
                        b["messages"][0]["content"][1]["source"],
                        json!({"type":"base64","media_type":"image/png","data":"abc"})
                    );
                    assert_eq!(
                        body(api, false, "x", "probe", None, true, Some("low"))["max_tokens"],
                        16
                    );
                }
            }
        }
        assert_eq!(
            body(Api::Responses, true, "x", "p", None, false, Some("low"))["reasoning"],
            json!({"effort": "low"})
        );
        assert_eq!(
            body(Api::Chat, false, "x", "p", None, false, Some("medium"))["reasoning_effort"],
            json!("medium")
        );
        let anth_high = body(Api::Anthropic, false, "x", "p", None, false, Some("high"));
        assert_eq!(anth_high["thinking"], json!({"type": "adaptive"}));
        assert_eq!(anth_high["output_config"], json!({"effort": "high"}));
        let anth_none = body(Api::Anthropic, false, "x", "p", None, false, Some("none"));
        assert_eq!(anth_none["thinking"], json!({"type": "disabled"}));
        assert!(anth_none.get("output_config").is_none());
    }
    #[test]
    fn fingerprint_sample_reasoning_distinguishes_missing_zero_and_reported_counts() {
        let mut sample: FingerprintSampleSummary = serde_json::from_value(json!({
            "index": 0, "lang": "zh", "expectedCount": 300, "acceptedCount": 268,
            "imageMode": false, "status": "completed"
        })).unwrap();
        assert_eq!(sample.reasoning_tokens, None);
        assert!(json!(&sample).get("reasoningTokens").is_none());
        for (usage, count) in [
            (json!({"output_tokens_details":{"reasoning_tokens":0}}), Some(0)),
            (json!({"completion_tokens_details":{"reasoning_tokens":42}}), Some(42)),
            (json!({"reasoning_tokens":31}), Some(31)),
            (json!({"reasoningTokens":18}), Some(18)),
            (json!({"output_tokens":400}), None),
            (json!({"reasoning_tokens":-1}), None),
        ] {
            sample.reasoning_tokens = sample_reasoning_tokens(&usage);
            assert_eq!(json!(&sample)["reasoningTokens"].as_u64(), count);
        }
    }

    #[test]
    fn missing_usage_stays_missing() {
        let mut usage = Usage::default();
        usage.add(Api::Chat, None);
        assert_eq!(usage.value(), None);
        usage.add(Api::Chat, Some(&json!({"prompt_tokens":23})));
        assert_eq!(usage.value(), Some(json!({"input_tokens":23})));
        assert_eq!(median(vec![5., 2., 3., 9.]), Some(4.));
    }
}
