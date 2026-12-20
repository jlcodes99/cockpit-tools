//! Dubias shared/tokenizer-{bank,posterior,usage,probe}.ts (see dubias_core/LICENSE).
use super::{
    stream::{Api, Reply},
    TokenizerCandidateSummary, TokenizerSummary,
};
use crate::modules::dubias_core::normalize_model;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub(super) const MAX: usize = 20;
const FLOOR: f64 = 1e-6;
const KNOWN: [(f64, f64); 3] = [(0.02, 0.4), (0.06, 0.4), (0.15, 0.2)];
const RELATED: [(f64, f64); 3] = [(0.2, 0.3), (0.4, 0.4), (0.7, 0.3)];
pub(super) const NO_USAGE: &str = "No input token count in usage.";

struct Pattern {
    base: Regex,
    except: Option<Regex>,
}
impl Pattern {
    // The bank uses terminal negative lookahead after a fixed model prefix.
    fn new(pattern: &str) -> Result<Self, String> {
        let compile = |s: &str| {
            regex::RegexBuilder::new(s)
                .case_insensitive(true)
                .size_limit(256 * 1024)
                .build()
                .map_err(|e| e.to_string())
        };
        let (base, except) = match pattern.split_once("(?!") {
            None => (pattern, None),
            Some((base, rest)) => {
                let suffix = rest
                    .strip_suffix(')')
                    .ok_or("Unsupported tokenizer assertion")?;
                (base, Some(compile(&format!("^(?:{suffix})"))?))
            }
        };
        Ok(Self {
            base: compile(base)?,
            except,
        })
    }
    fn matches(&self, name: &str) -> bool {
        self.base.find(name).is_some_and(|m| {
            !self
                .except
                .as_ref()
                .is_some_and(|r| r.is_match(&name[m.end()..]))
        })
    }
}

#[derive(Deserialize)]
struct Wrapper {
    prefix: String,
    suffix: String,
}
#[derive(Deserialize)]
struct Probe {
    id: String,
    text: String,
}
#[derive(Deserialize)]
struct Class {
    id: String,
    lab: String,
    lab_name: String,
    series: String,
    members: Vec<String>,
    aliases: Vec<String>,
    counts: Vec<i32>,
    #[serde(default)]
    alternatives: HashMap<usize, Vec<i32>>,
    #[serde(skip)]
    patterns: Vec<Pattern>,
}
impl Class {
    fn allowed(&self, j: usize) -> &[i32] {
        self.alternatives
            .get(&j)
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(&self.counts[j]))
    }
    fn residual(&self, row: &Observation, offset: i64) -> f64 {
        let delta = row.tokens as i64 - offset;
        match row.index {
            None => delta.abs() as f64,
            Some(j) => self
                .allowed(j)
                .iter()
                .map(|&n| (delta - n as i64).abs())
                .min()
                .unwrap() as f64,
        }
    }
}
#[derive(Deserialize)]
struct Vendor {
    pattern: String,
    vendor: String,
    class: Option<String>,
}
#[derive(Deserialize)]
pub(super) struct TokenizerBank {
    schema: String,
    generated_at: String,
    source: Value,
    wrapper: Wrapper,
    probes: Vec<Probe>,
    classes: Vec<Class>,
    api_models: Vec<Vendor>,
    #[serde(skip)]
    vendor_patterns: Vec<Pattern>,
    #[serde(skip)]
    scales: Vec<f64>,
}
impl TokenizerBank {
    pub fn parse(raw: &[u8]) -> Result<Self, String> {
        let mut bank: Self = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
        let n = bank.probes.len();
        if bank.schema != "tokenizer-bank-v1"
            || !(4..=256).contains(&n)
            || !(2..=256).contains(&bank.classes.len())
            || bank
                .probes
                .iter()
                .map(|p| &p.id)
                .collect::<HashSet<_>>()
                .len()
                != n
        {
            return Err("Invalid tokenizer bank".into());
        }
        let mut ids = HashSet::new();
        for c in &mut bank.classes {
            if !ids.insert(c.id.clone())
                || c.counts.len() != n
                || c.counts.iter().any(|v| v.unsigned_abs() > 2048)
                || c.alternatives.iter().any(|(&i, a)| {
                    i >= n || a.is_empty() || a.iter().any(|v| v.unsigned_abs() > 2048)
                })
            {
                return Err("Invalid tokenizer counts".into());
            }
            c.patterns = c
                .aliases
                .iter()
                .map(|s| Pattern::new(s))
                .collect::<Result<_, _>>()?;
        }
        for v in &bank.api_models {
            if v.class.as_ref().is_some_and(|id| !ids.contains(id)) {
                return Err("Unknown tokenizer class".into());
            }
            bank.vendor_patterns.push(Pattern::new(&v.pattern)?);
        }
        bank.scales = (0..n)
            .map(|j| {
                let mut values: Vec<_> = bank.classes.iter().map(|c| c.counts[j]).collect();
                values.sort_unstable();
                (-1.0 / 1.5_f64.max(0.15 * values[values.len() / 2] as f64)).exp()
            })
            .collect();
        Ok(bank)
    }
    pub fn class_count(&self) -> usize {
        self.classes.len()
    }
    fn wrap(&self, index: Option<usize>) -> String {
        format!(
            "{}{}{}",
            self.wrapper.prefix,
            index.map_or("", |j| &self.probes[j].text),
            self.wrapper.suffix
        )
    }
    fn expected(&self, model: &str) -> Option<(Vec<&str>, &str, bool)> {
        let id = normalize_model(model);
        if id.is_empty() {
            return None;
        }
        for (v, pattern) in self.api_models.iter().zip(&self.vendor_patterns) {
            if pattern.matches(&id) {
                return Some((v.class.as_deref().into_iter().collect(), &v.vendor, true));
            }
        }
        let classes: Vec<_> = self
            .classes
            .iter()
            .filter(|c| c.patterns.iter().any(|p| p.matches(&id)))
            .collect();
        Some((
            classes.iter().map(|c| c.id.as_str()).collect(),
            &classes.first()?.lab_name,
            false,
        ))
    }
}

pub(super) fn input_tokens(api: Api, usage: &Value) -> Option<u64> {
    let count = |key: &str| usage[key].as_u64().filter(|v| *v < 1 << 53);
    let base = count(if api == Api::Chat {
        "prompt_tokens"
    } else {
        "input_tokens"
    })?;
    if api != Api::Anthropic {
        return Some(base);
    }
    Some(
        base + count("cache_creation_input_tokens").unwrap_or_default()
            + count("cache_read_input_tokens").unwrap_or_default(),
    )
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Observation {
    #[serde(skip)]
    index: Option<usize>,
    probe: Option<String>,
    tokens: u64,
    response_model: Option<String>,
}
#[derive(Serialize)]
struct Score {
    #[serde(skip)]
    c: usize,
    id: String,
    exact: f64,
    related: f64,
    matched: usize,
    compared: usize,
    overhead: i64,
}
#[derive(Serialize)]
struct Lab {
    lab: String,
    lab_name: String,
    total: f64,
}
struct Posterior {
    classes: Vec<Score>,
    labs: Vec<Lab>,
    alien: f64,
    unknown: f64,
    answered: usize,
}

fn log_sum(logs: &[f64]) -> f64 {
    let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    max + logs.iter().map(|v| (v - max).exp()).sum::<f64>().ln()
}
fn geometric(dist: f64, p: f64) -> f64 {
    ((1. - p) / (1. + p)).ln() + dist.abs() * p.ln()
}
fn residual(dist: f64, rate: f64) -> f64 {
    log_sum(&[
        (1. - rate).ln() + geometric(dist, 0.02),
        rate.ln() + geometric(dist, 0.85),
        FLOOR.ln(),
    ])
}
fn evidence(c: &Class, rows: &[Observation], grid: &[(f64, f64)], baseline: i64) -> (f64, i64) {
    let mut terms = Vec::with_capacity(21);
    let mut best = (f64::NEG_INFINITY, baseline);
    for offset in baseline - 3..=baseline + 3 {
        for &(rate, weight) in grid {
            let log = rows
                .iter()
                .map(|r| {
                    residual(
                        c.residual(r, offset),
                        if r.index.is_none() { 0.02 } else { rate },
                    )
                })
                .sum::<f64>();
            terms.push(-7_f64.ln() + weight.ln() + log);
            if log > best.0 {
                best = (log, offset)
            }
        }
    }
    (log_sum(&terms), best.1)
}
impl TokenizerBank {
    fn posterior(&self, rows: &[Observation]) -> Posterior {
        let baseline = rows[0].tokens as i64;
        let size = self.classes.len() as f64;
        let known: Vec<_> = self
            .classes
            .iter()
            .map(|c| evidence(c, rows, &KNOWN, baseline))
            .collect();
        let mut logs: Vec<_> = known.iter().map(|(v, _)| (0.8 / size).ln() + v).collect();
        logs.extend(
            self.classes
                .iter()
                .map(|c| (0.1 / size).ln() + evidence(c, rows, &RELATED, baseline).0),
        );
        let terms: Vec<_> = (baseline - 3..=baseline + 3)
            .map(|offset| {
                -7_f64.ln()
                    + rows
                        .iter()
                        .map(|r| {
                            let Some(j) = r.index else {
                                return residual(r.tokens as f64 - offset as f64, 0.02);
                            };
                            let density = self
                                .classes
                                .iter()
                                .map(|c| geometric(c.residual(r, offset), self.scales[j]).exp())
                                .sum::<f64>()
                                / size;
                            (density + FLOOR).ln()
                        })
                        .sum::<f64>()
            })
            .collect();
        logs.push(0.1_f64.ln() + log_sum(&terms));
        let norm = log_sum(&logs);
        let alien = (logs.last().unwrap() - norm).exp();
        let answered = rows.iter().filter(|r| r.index.is_some()).count();
        let mut labs: Vec<Lab> = vec![];
        let mut classes: Vec<_> = self
            .classes
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let exact = (logs[i] - norm).exp();
                let related = (logs[i + self.classes.len()] - norm).exp();
                let overhead = known[i].1;
                let matched = rows
                    .iter()
                    .filter(|r| r.index.is_some() && c.residual(r, overhead) == 0.)
                    .count();
                if let Some(lab) = labs.iter_mut().find(|l| l.lab == c.lab) {
                    lab.total += exact + related;
                } else {
                    labs.push(Lab {
                        lab: c.lab.clone(),
                        lab_name: c.lab_name.clone(),
                        total: exact + related,
                    });
                }
                Score {
                    c: i,
                    id: c.id.clone(),
                    exact,
                    related,
                    matched,
                    compared: answered,
                    overhead,
                }
            })
            .collect();
        classes.sort_by(|a, b| (b.exact + b.related).total_cmp(&(a.exact + a.related)));
        labs.sort_by(|a, b| b.total.total_cmp(&a.total));
        let unknown = alien + classes.iter().map(|c| c.related).sum::<f64>();
        Posterior {
            classes,
            labs,
            answered,
            alien,
            unknown,
        }
    }

    // Greedy pairwise Bhattacharyya bound, with relatives and alien in a single group.
    fn plan(&self, p: &Posterior, asked: &HashSet<usize>) -> Vec<usize> {
        if p.answered >= MAX || (p.answered >= 4 && p.classes[0].exact.max(p.unknown) >= 0.99) {
            return vec![];
        }
        struct Atom {
            class: Option<usize>,
            known: bool,
            weight: f64,
        }
        let mut atoms = vec![];
        for score in p.classes.iter().take(24) {
            atoms.push(Atom {
                class: Some(score.c),
                known: true,
                weight: score.exact,
            });
            if score.related > 0. {
                atoms.push(Atom {
                    class: Some(score.c),
                    known: false,
                    weight: score.related,
                });
            }
        }
        if p.alien > 0. {
            atoms.push(Atom {
                class: None,
                known: false,
                weight: p.alien,
            });
        }
        let total = atoms.iter().map(|a| a.weight).sum::<f64>();
        let mut pairs = vec![];
        for (i, a) in atoms.iter().enumerate() {
            for (j, b) in atoms.iter().enumerate().skip(i + 1) {
                if a.known || b.known {
                    pairs.push((i, j, (a.weight * b.weight).sqrt() / total));
                }
            }
        }
        let mut candidates = vec![];
        for j in (0..self.probes.len()).filter(|j| !asked.contains(j)) {
            let values: Vec<_> = self.classes.iter().map(|c| c.allowed(j)[0]).collect();
            let range = values.iter().min().unwrap() - 24..=values.iter().max().unwrap() + 24;
            let roots: Vec<_> = atoms
                .iter()
                .map(|a| {
                    let mut v: Vec<f64> = range
                        .clone()
                        .map(|y| match a.class {
                            Some(c) => residual(
                                (y - values[c]).abs().min(2047) as f64,
                                if a.known { 0.06 } else { 0.4 },
                            )
                            .exp(),
                            None => values
                                .iter()
                                .map(|x| geometric((y - x) as f64, self.scales[j]).exp())
                                .sum(),
                        })
                        .collect();
                    let norm = v.iter().sum::<f64>();
                    v.iter_mut().for_each(|x| *x = (*x / norm).sqrt());
                    v
                })
                .collect();
            let coefficients: Vec<f64> = pairs
                .iter()
                .map(|&(a, b, _)| roots[a].iter().zip(&roots[b]).map(|(x, y)| x * y).sum())
                .collect();
            candidates.push((j, coefficients));
        }
        let mut remaining = vec![1.; pairs.len()];
        let mut chosen = vec![];
        while chosen.len() < (MAX - p.answered).min(4) {
            let mut best = None;
            for (j, bc) in &candidates {
                if chosen.contains(j) {
                    continue;
                }
                let gain = pairs
                    .iter()
                    .enumerate()
                    .map(|(t, pair)| pair.2 * remaining[t] * (1. - bc[t]))
                    .sum::<f64>();
                if best.as_ref().is_none_or(|&(_, _, prev)| gain > prev) {
                    best = Some((*j, bc, gain));
                }
            }
            let Some((j, bc, gain)) = best else { break };
            if gain < 1e-4 && p.answered + chosen.len() >= 4 {
                break;
            }
            chosen.push(j);
            for (x, y) in remaining.iter_mut().zip(bc) {
                *x *= y;
            }
        }
        chosen
    }
}

impl TokenizerBank {
    fn verdict(&self, p: &Posterior, model: &str, summary: &mut TokenizerSummary) -> Value {
        let first = &p.classes[0];
        let exact = p
            .classes
            .iter()
            .fold(first, |a, b| if b.exact > a.exact { b } else { a });
        let related = p
            .classes
            .iter()
            .fold(first, |a, b| if b.related > a.related { b } else { a });
        let (kind, top, confidence) = if exact.exact >= p.unknown {
            ("exact", exact, exact.exact)
        } else if related.related >= p.alien {
            ("related", related, related.related)
        } else {
            ("unknown", first, p.unknown)
        };
        let claim=self.expected(model).map(|(ids,vendor,official)|{
            let prob=if ids.is_empty(){p.unknown}else{p.classes.iter().filter(|s|ids.contains(&s.id.as_str())).map(|s|s.exact+if official{0.}else{s.related}).sum()};
            summary.claimed_match=if prob>=0.9{Some(true)}else if prob<=0.1{Some(false)}else{None};
            let status=match summary.claimed_match{Some(true)=>"consistent",Some(false)=>"inconsistent",None=>"uncertain"};
            json!({"expected":ids,"vendor":vendor,"firstParty":official,"probability":prob,"status":status})
        });
        summary.top_label = Some(match kind {
            "unknown" => "unknown".to_owned(),
            "related" => format!("{} (related)", self.classes[top.c].series),
            _ => self.classes[top.c].series.clone(),
        });
        summary.top_probability = Some(confidence);
        summary.candidates = p
            .classes
            .iter()
            .take(5)
            .map(|s| {
                let c = &self.classes[s.c];
                TokenizerCandidateSummary {
                    class_id: c.id.clone(),
                    label: c.series.clone(),
                    probability: s.exact,
                    tokenizers: c.members.clone(),
                }
            })
            .collect();
        json!({"kind":kind,"top":top,"confidence":confidence,"claim":claim})
    }
}

pub(super) async fn run<F: std::future::Future<Output = Result<Reply, String>>>(
    bank: Arc<TokenizerBank>,
    model: &str,
    api: Api,
    ask: impl Fn(String) -> F,
    mut stop: tokio::sync::watch::Receiver<bool>,
    mut cancel: tokio::sync::watch::Receiver<bool>,
    progress: impl Fn(&TokenizerSummary),
) -> (TokenizerSummary, Value) {
    use futures::{stream::FuturesUnordered, StreamExt};
    let mut summary = TokenizerSummary {
        status: "running".into(),
        total_probes: MAX,
        ..Default::default()
    };
    let mut rows = vec![];
    let mut steps = vec![];
    let mut asked = HashSet::new();
    let mut batch = vec![None];
    let mut ending = false;
    let mut posterior = None;
    let created = chrono::Utc::now().to_rfc3339();
    progress(&summary);
    'session: loop {
        if *stop.borrow() || *cancel.borrow() {
            summary.status = "stopped".into();
            break;
        }
        let mut pending = FuturesUnordered::new();
        for index in batch {
            if let Some(j) = index {
                asked.insert(j);
            }
            let probe = index.map(|j: usize| bank.probes[j].id.clone());
            let step = steps.len();
            steps.push(json!({"probe":probe,"state":"requesting"}));
            let request = ask(bank.wrap(index));
            pending.push(async move { (index, step, probe, request.await) });
        }
        loop {
            let next = tokio::select! {
                biased;
                _=stop.changed()=>{summary.status="stopped".into();break 'session},
                _=cancel.changed()=>{summary.status="stopped".into();break 'session},
                next=pending.next()=>next
            };
            let Some((index, step, probe, answer)) = next else {
                break;
            };
            let result = answer.and_then(|reply| {
                if let Some(e) = reply.error {
                    return Err(e);
                }
                let tokens = reply
                    .usage
                    .as_ref()
                    .and_then(|u| input_tokens(api, u))
                    .ok_or(NO_USAGE)?;
                Ok((tokens, reply.model))
            });
            match result {
                Ok((tokens, response_model)) => {
                    if index.is_some() {
                        summary.completed_probes += 1;
                    } else if ending {
                        summary.baseline_end_tokens = Some(tokens);
                        summary.baseline_drift = summary.baseline_start_tokens != Some(tokens);
                    } else {
                        summary.baseline_start_tokens = Some(tokens);
                    }
                    steps[step] = json!({"probe":probe,"state":"done","tokens":tokens,"responseModel":response_model});
                    rows.push(Observation {
                        index,
                        probe,
                        tokens,
                        response_model,
                    });
                    progress(&summary);
                }
                Err(err) => {
                    steps[step] = json!({"probe":probe,"state":"failed","error":err});
                    summary.status = if err == NO_USAGE {
                        "unavailable"
                    } else {
                        "failed"
                    }
                    .into();
                    summary.error = Some(err);
                    break 'session;
                }
            }
        }
        let (data, observed, seen) = (bank.clone(), rows.clone(), asked.clone());
        let planned = tokio::task::spawn_blocking(move || {
            let p = data.posterior(&observed);
            let next = if ending { vec![] } else { data.plan(&p, &seen) };
            (p, next)
        })
        .await;
        let Ok((p, next)) = planned else {
            summary.status = "failed".into();
            summary.error = Some("Tokenizer scoring failed".into());
            break;
        };
        posterior = Some(p);
        if ending {
            summary.status = "completed".into();
            break;
        }
        ending = next.is_empty();
        batch = if ending {
            vec![None]
        } else {
            next.into_iter().map(Some).collect()
        };
    }
    if summary.status != "completed" && !rows.is_empty() {
        let (data, observed) = (bank.clone(), rows.clone());
        posterior = tokio::task::spawn_blocking(move || data.posterior(&observed))
            .await
            .ok();
    }
    let mut report = json!({"schema":"fpd-tokenizer-v1","created_at":created,"model":model,
        "bank":{"generated_at":bank.generated_at,"classes":bank.classes.len(),"probes":bank.probes.len(),"archive_manifest_sha256":bank.source["archive_manifest_sha256"]},
        "cancelled":summary.status=="stopped","baseline_drift":summary.baseline_drift,"steps":steps,"observations":rows,"error":summary.error});
    if let Some(p) = posterior {
        if p.answered > 0 {
            report["verdict"] = bank.verdict(&p, model, &mut summary);
        }
        report["classes"] = json!(p.classes.iter().take(10).collect::<Vec<_>>());
        report["labs"] = json!(p.labs.iter().take(5).collect::<Vec<_>>());
        report["unknown"] = json!(p.unknown);
    }
    (summary, report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lookaheads_and_usage() {
        for (pattern, yes, no) in [
            (
                r"^deepseek-r1(?!-distill)",
                "deepseek-R1",
                "deepseek-r1-distill",
            ),
            (r"^step-?3(?!-?vl)", "step3", "step-3-vl"),
            (r"^deepseek-v2(?!\d)", "deepseek-v2.5", "deepseek-v23"),
            (r"^glm-4(?!\.7-flash)", "glm-4", "glm-4.7-flash"),
        ] {
            let p = Pattern::new(pattern).unwrap();
            assert!(p.matches(yes));
            assert!(!p.matches(no));
        }
        let u = json!({"input_tokens":5,"prompt_tokens":7,"cache_creation_input_tokens":10,"cache_read_input_tokens":3});
        assert_eq!(input_tokens(Api::Anthropic, &u), Some(18));
        assert_eq!(input_tokens(Api::Chat, &u), Some(7));
        assert_eq!(input_tokens(Api::Responses, &u), Some(5));
        assert_eq!(input_tokens(Api::Responses, &json!({})), None);
    }

    #[tokio::test]
    #[ignore = "requires DUBIAS_REF"]
    async fn official_tokenizers() {
        let file = std::path::PathBuf::from(std::env::var_os("DUBIAS_REF").unwrap())
            .join("data/tokenizer_bank.json");
        let bank = Arc::new(TokenizerBank::parse(&std::fs::read(file).unwrap()).unwrap());
        assert_eq!(bank.wrap(None), "Reply with OK.\n<<<\n\n>>>");
        assert_eq!((bank.class_count(), bank.probes.len()), (62, 72));
        let patterns = bank.vendor_patterns.len()
            + bank.classes.iter().map(|c| c.patterns.len()).sum::<usize>();
        assert_eq!(patterns, 167);
        // SHA-256 over row-major JS RegExp(pattern, "i").test(input) bytes.
        // Every alias and first-party pattern is run on the same 424 model strings.
        use sha2::{Digest, Sha256};
        let mut inputs = vec![];
        for c in &bank.classes {
            inputs.extend([c.id.as_str(), c.series.as_str()]);
            inputs.extend(c.members.iter().map(|v| v.rsplit('/').next().unwrap()));
        }
        inputs.extend([
            "deepseek-r1",
            "deepseek-r1-distill",
            "step-3vl",
            "step3",
            "deepseek-v23",
            "deepseek-v2",
            "glm-4.7-flash",
            "glm-4",
            "claude-sonnet-4.6",
            "GPT-5.4",
        ]);
        let mut hash = Sha256::new();
        for pattern in bank
            .vendor_patterns
            .iter()
            .chain(bank.classes.iter().flat_map(|c| c.patterns.iter()))
        {
            for model in &inputs {
                hash.update([pattern.matches(model) as u8]);
            }
        }
        assert_eq!(
            format!("{:x}", hash.finalize()),
            "7f525f66923433e3ecf462a456688c62d805336453b5301a5100f40eaba34d00"
        );
        // Oracle from tokenizer-posterior.ts with overhead=8 and o200k answers.
        let mut rows = vec![Observation {
            index: None,
            probe: None,
            tokens: 8,
            response_model: None,
        }];
        let mut seen = HashSet::new();
        let mut max = 0f64;
        for (ids, exact) in [
            (
                ["my-prose", "ko-casual", "pa-prose", "ws-tabs"],
                0.9692878433782093,
            ),
            (
                ["bo-prose", "ta-prose", "th-prose", "zh-chemistry"],
                0.986938229331146,
            ),
            (
                ["gen-han-3", "zh-rare-chars", "zh-surnames", "emoji-hearts"],
                0.9937237744742434,
            ),
        ] {
            let picks = bank.plan(&bank.posterior(&rows), &seen);
            assert_eq!(
                picks
                    .iter()
                    .map(|&j| bank.probes[j].id.as_str())
                    .collect::<Vec<_>>(),
                ids
            );
            for j in picks {
                seen.insert(j);
                rows.push(Observation {
                    index: Some(j),
                    probe: Some(bank.probes[j].id.clone()),
                    tokens: (8 + bank.classes[0].counts[j]) as u64,
                    response_model: None,
                });
            }
            max = max.max((bank.posterior(&rows).classes[0].exact - exact).abs());
        }
        // JS tokenizerPosterior for all classes, all 72 counts, overhead 8 at both ends.
        let oracle = [
            0.9999998422543026,
            0.9999998141387194,
            0.9999734960807589,
            0.9999998422543026,
            0.9999734960807589,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998422543026,
            0.9999998141387194,
        ];
        for (class, expected) in bank.classes.iter().zip(oracle) {
            let base = Observation {
                index: None,
                probe: None,
                tokens: 8,
                response_model: None,
            };
            let mut rows = vec![base.clone()];
            for (j, &n) in class.counts.iter().enumerate() {
                rows.push(Observation {
                    index: Some(j),
                    probe: Some(bank.probes[j].id.clone()),
                    tokens: (8 + n) as u64,
                    response_model: None,
                });
            }
            rows.push(base);
            let actual = bank.posterior(&rows);
            assert_eq!(actual.classes[0].id, class.id);
            assert_eq!(actual.classes[0].matched, 72);
            max = max.max((actual.classes[0].exact - expected).abs());
        }
        assert!(max <= 1e-9);
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let (summary, _) = run(
            bank.clone(),
            "gpt-5",
            Api::Responses,
            |_| async { Ok(Reply::default()) },
            rx.clone(),
            rx.clone(),
            |_| {},
        )
        .await;
        assert_eq!(summary.status, "unavailable");
        let baseline = std::cell::Cell::new(7);
        let (summary, _) = run(
            bank.clone(),
            "gpt-5",
            Api::Responses,
            |text| {
                let tokens = if text == bank.wrap(None) {
                    baseline.set(baseline.get() + 1);
                    baseline.get()
                } else {
                    let j = (0..bank.probes.len())
                        .find(|&j| bank.wrap(Some(j)) == text)
                        .unwrap();
                    8 + bank.classes[0].counts[j]
                };
                async move {
                    let mut r = Reply::default();
                    r.usage = Some(json!({"input_tokens":tokens}));
                    Ok(r)
                }
            },
            rx.clone(),
            rx,
            |_| {},
        )
        .await;
        assert_eq!(summary.completed_probes, 12);
        assert!(summary.baseline_drift);
        println!("classes=62 probes=72 patterns={patterns} posterior max_abs={max:e}");
    }
}
