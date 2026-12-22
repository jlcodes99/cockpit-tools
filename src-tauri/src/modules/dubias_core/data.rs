use super::ranker::Ranker;
use super::{codec, Calibration, Error};
use serde::Deserialize;
use serde_json::Value;
const DETECTOR_SCHEMA: &str = "shared-detector-v2";
pub(crate) struct Model {
    pub id: String,
    pub display_name: String,
    pub family: String,
    pub family_name: String,
}

/// The decoded bank and detector, ready for scoring.
pub(crate) struct ReferenceData {
    pub built_at: String,
    pub sample_count: usize,
    pub models: Vec<Model>,
    pub base_sha256: String,
    pub ranker: Ranker,
    pub rerank: Option<Vec<Vec<u32>>>,
    pub transitions: bool,
    /// The calibration output and its temperature, present only when its binding matches this detector.
    pub calibration: Option<(Calibration, f64)>,
}

#[derive(Deserialize)]
struct Bank {
    schema: String,
    detector_schema: String,
    #[serde(default)]
    built_at: Option<String>,
    #[serde(default)]
    models: Vec<BankModel>,
}

#[derive(Deserialize)]
struct BankModel {
    id: String,
    display_name: String,
    family: String,
    family_name: String,
    response_count: f64,
}

fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

fn strings(value: Option<&Value>) -> Option<Vec<&str>> {
    value?.as_array()?.iter().map(Value::as_str).collect()
}

/// The calibration head of `calibrateRanking`, checked once at load instead of on every call.
fn calibration(detector: &Value, model_ids: &[&str]) -> Option<(Calibration, f64)> {
    let head = detector.get("calibration")?;
    let binding = head.get("binding")?;
    let shortlist_tau = if detector["rerank_version"] == 2 {
        "transition_tau"
    } else {
        "rerank_tau"
    };
    let tau = head
        .get(if detector.get("rerank").is_some() {
            shortlist_tau
        } else {
            "tau"
        })?
        .as_f64()?;
    let valid = string(head, "schema") == Some("shared-confidence-v2")
        && string(head, "method") == Some("ranking-temperature")
        && tau.is_finite()
        && (0.001..=1000.0).contains(&tau)
        && string(binding, "base_sha256")
            .is_some_and(|s| Some(s) == string(detector, "base_sha256"))
        && string(binding, "reference_sha256")
            .is_some_and(|s| Some(s) == string(detector, "source_reference_sha256"))
        && strings(binding.get("model_ids")).is_some_and(|ids| ids == model_ids);
    valid.then(|| {
        let output = Calibration {
            method: "ranking-temperature".into(),
            run: string(head, "calibration_run").unwrap_or_default().into(),
            tau,
            sha256: string(detector, "calibration_sha256").map(Into::into),
        };
        (output, tau)
    })
}

/// Decodes and cross-checks the bank and the detector. Scoring reads only `built_at` and the model names and counts,
/// which `bundle.json` repeats at its top level, so it can stand in for `unified_bank.json`. The names appear in read
/// errors.
pub(super) fn decode_data(
    bank: &[u8],
    detector: &[u8],
    bank_name: &str,
    detector_name: &str,
) -> Result<ReferenceData, Error> {
    let bank: Bank = serde_json::from_slice(bank)
        .map_err(|_| Error::new(format!("Cannot read {bank_name}.")))?;
    let cannot_read_detector = || Error::new(format!("Cannot read {detector_name}."));
    let decoded = codec::decode(detector).ok_or_else(cannot_read_detector)?;
    let header = &decoded.header;
    let model_ids = strings(header.get("model_ids")).unwrap_or_default();
    let response_counts = header
        .get("response_counts")
        .and_then(|v| decoded.vec(v))
        .unwrap_or_default();
    let matches = bank.schema == "lmfpd-data-v1"
        && bank.detector_schema == DETECTOR_SCHEMA
        && bank.models.len() >= 2
        && model_ids
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            == model_ids.len()
        && matches!(
            header.get("rerank_version").map(Value::as_u64),
            None | Some(Some(1 | 2))
        )
        && string(header, "schema") == Some(DETECTOR_SCHEMA)
        && bank.built_at.as_ref().is_some_and(|s| !s.is_empty())
        && header["ranker"]["references"]
            .as_array()
            .is_some_and(|refs| {
                refs.len() == model_ids.len()
                    && refs
                        .iter()
                        .zip(&response_counts)
                        .all(|(v, n)| v.as_array().is_some_and(|rows| rows.len() as f64 == *n))
            })
        && bank.built_at.as_deref() == string(header, "bank_built_at")
        && bank.models.len() == model_ids.len()
        && response_counts.len() == model_ids.len()
        && bank
            .models
            .iter()
            .zip(&model_ids)
            .zip(&response_counts)
            .all(|((model, id), count)| {
                !id.is_empty()
                    && model.id == *id
                    && model.response_count == *count
                    && (1.0..=1_000_000.0).contains(count)
                    && count.fract() == 0.0
            });
    if !matches {
        return Err(Error::new(
            "The reference bank does not match its detector.",
        ));
    }
    let ranker = decoded
        .ranker(model_ids.len())
        .ok_or_else(cannot_read_detector)?;
    let calibration = calibration(header, &model_ids);
    let rerank = if let Some(value) = header.get("rerank") {
        let rows = value
            .as_array()
            .filter(|v| v.len() == model_ids.len())
            .ok_or_else(cannot_read_detector)?;
        let mut groups = Vec::with_capacity(rows.len());
        for row in rows {
            let numbers = decoded.vec(row).ok_or_else(cannot_read_detector)?;
            if numbers
                .iter()
                .any(|n| !(1.0..=355.0).contains(n) || n.fract() != 0.0)
            {
                return Err(cannot_read_detector());
            }
            let words: Vec<_> = numbers.into_iter().map(|x| x as u32).collect();
            let (&count, mut rest) = words.split_first().ok_or_else(cannot_read_detector)?;
            if count > 256 {
                return Err(cannot_read_detector());
            }
            for _ in 0..3 * count {
                let (&len, tail) = rest.split_first().ok_or_else(cannot_read_detector)?;
                if len < 80 {
                    return Err(cannot_read_detector());
                }
                rest = tail.get(len as usize..).ok_or_else(cannot_read_detector)?;
            }
            if !rest.is_empty() {
                return Err(cannot_read_detector());
            }
            groups.push(words);
        }
        Some(groups)
    } else {
        None
    };
    Ok(ReferenceData {
        sample_count: response_counts.iter().sum::<f64>() as usize,
        built_at: bank.built_at.unwrap_or_default(),
        base_sha256: string(header, "base_sha256")
            .ok_or_else(cannot_read_detector)?
            .into(),
        models: bank
            .models
            .into_iter()
            .map(|m| Model {
                id: m.id,
                display_name: m.display_name,
                family: m.family,
                family_name: m.family_name,
            })
            .collect(),
        ranker,
        rerank,
        transitions: header["rerank_version"] == 2,
        calibration,
    })
}
