use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(super) const BINDING: &str = "__cockpitSendPredictionChunks";
pub(super) const PATTERN: &str = "app://-/assets/async/*.js";
pub(super) const MESSAGE_LIMIT: usize = 64 * 1024 * 1024;
const SOURCE_LIMIT: usize = 24 * 1024 * 1024;

#[derive(Deserialize)]
struct Chunk {
    url: String,
    source: String,
}

#[derive(Deserialize)]
struct Batch {
    token: String,
    modules: Vec<Chunk>,
}

pub(super) struct Responses {
    frame: String,
    bodies: HashMap<String, String>,
}

fn chunk_id(url: &str) -> Option<&str> {
    let name = url
        .strip_prefix("app://-/assets/async/")?
        .strip_suffix(".js")?;
    let (id, hash) = name.split_once('.')?;
    (!id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
        && !hash.is_empty()
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then_some(id)
}

impl Responses {
    #[cfg(test)]
    fn parse(payload: &str, token: &str, frame: &str) -> Option<Self> {
        Self::parse_for_profile(payload, token, frame, true, None)
    }

    pub(super) fn parse_for_profile(
        payload: &str, token: &str, frame: &str, predictions: bool, ultra_chunk: Option<&str>,
    ) -> Option<Self> {
        let batch: Batch = serde_json::from_str(payload).ok()?;
        // 26.1212 has three copies of the settings factory. Do not accept
        // partial layouts or arbitrary extra scripts.
        const SPLIT: [&str; 6] = ["508658", "917589", "785732", "23815", "526419", "905476"];
        // The 26.1215 model selector and host share a single verified asset.
        // It can also contain a prediction factory, so count that URL only once.
        let mut prediction_ids = Vec::new();
        for module in &batch.modules {
            let ultra = module.source.contains("globalThis.__cockpitNativeFast.includeUltra(");
            let prediction = module.source.contains("window.__cockpitNativePredictions");
            if ultra && (Some(module.url.as_str()) != ultra_chunk
                || module.source.matches("globalThis.__cockpitNativeFast.includeUltra(").count() != 2)
                || prediction && !predictions || !prediction && !ultra {
                return None;
            }
            if prediction { prediction_ids.push(chunk_id(&module.url)); }
        }
        let ids = prediction_ids.iter().copied();
        let valid = if ids.clone().any(|id| id == Some(SPLIT[0])) {
            ids.eq(SPLIT.map(Some))
        } else {
            prediction_ids.len() == 4 || (prediction_ids.is_empty() && batch.modules.len() == 1)
        };
        if batch.token != token || !valid {
            return None;
        }
        let mut bodies = HashMap::new();
        for Chunk { url, source } in batch.modules {
            let id = chunk_id(&url)?;
            if source.len() > SOURCE_LIMIT
                || !(source.contains(&format!("export const __rspack_esm_ids=[{id}];"))
                    || source.contains(&format!("export const __rspack_esm_id={id};")))
            {
                return None;
            }
            let marked = format!("{source}\nexport const __cockpitPredictionChunk = true;\n");
            if bodies.insert(url, STANDARD.encode(marked)).is_some() {
                return None;
            }
        }
        Some(Self {
            frame: frame.into(),
            bodies,
        })
    }

    pub(super) fn command(&self, request: &Value) -> Option<Value> {
        if request["frameId"].as_str()? != self.frame
            || request["resourceType"].as_str()? != "Script"
            || request.pointer("/request/method")?.as_str()? != "GET"
        {
            return None;
        }
        let body = self
            .bodies
            .get(request.pointer("/request/url")?.as_str()?)?;
        Some(json!({
            "requestId": request["requestId"].as_str()?,
            "responseCode": 200,
            "responseHeaders": [
                {"name":"Content-Type","value":"application/javascript; charset=utf-8"},
                {"name":"Cache-Control","value":"no-store"}
            ],
            "body": body,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(urls: &[&str]) -> String {
        let modules: Vec<_> = urls.iter().map(|url| {
            let id = chunk_id(url).unwrap_or("11");
            json!({"url":url,"source":format!("export const __rspack_esm_ids=[{id}];\nwindow.__cockpitNativePredictions;")})
        }).collect();
        json!({"token":"owner","modules":modules}).to_string()
    }

    const URLS: &[&str] = &[
        "app://-/assets/async/11.a.js",
        "app://-/assets/async/22.b.js",
        "app://-/assets/async/33.c.js",
        "app://-/assets/async/44.d.js",
    ];

    #[test]
    fn regression_ultra_requires_exact_profile_asset_and_both_calls() {
        let url = URLS[0];
        let make = |count| json!({"token":"owner","modules":[{"url":url,
            "source":format!("export const __rspack_esm_ids=[11];{}", "globalThis.__cockpitNativeFast.includeUltra();".repeat(count))}]}).to_string();
        let parse = |count, asset| Responses::parse_for_profile(&make(count), "owner", "main", false, asset);
        assert!(parse(2, Some(url)).is_some());
        assert!(parse(1, Some(url)).is_none());
        assert!(parse(2, Some(URLS[1])).is_none());
        assert!(parse(2, None).is_none());
    }

    #[test]
    fn fulfills_only_selected_scripts_in_the_owner_frame() {
        let responses = Responses::parse(&payload(URLS), "owner", "main").unwrap();
        let mut request = json!({"requestId":"r","frameId":"main","resourceType":"Script",
            "request":{"method":"GET","url":URLS[0]}});
        let reply = responses.command(&request).unwrap();
        let decoded = STANDARD.decode(reply["body"].as_str().unwrap()).unwrap();
        let source = String::from_utf8(decoded).unwrap();
        assert!(source.contains("export const __cockpitPredictionChunk = true;"));
        request["frameId"] = json!("subframe");
        assert!(responses.command(&request).is_none());
        request["frameId"] = json!("main");
        request["resourceType"] = json!("XHR");
        assert!(responses.command(&request).is_none());
        request["resourceType"] = json!("Script");
        request["request"]["url"] = json!("app://-/assets/async/11.a.js?other");
        assert!(responses.command(&request).is_none());
    }

    #[test]
    fn split_settings_requires_all_three_routes() {
        let urls = ["508658", "917589", "785732", "23815", "526419", "905476"]
            .map(|id| format!("app://-/assets/async/{id}.abc.js"));
        let mut refs = urls.each_ref().map(String::as_str);
        assert!(Responses::parse(&payload(&refs), "owner", "main").is_some());
        assert!(Responses::parse(&payload(&refs[..4]), "owner", "main").is_none());
        refs[5] = URLS[0];
        assert!(Responses::parse(&payload(&refs), "owner", "main").is_none());
    }

    #[test]
    fn rejects_stale_partial_duplicate_and_nonlocal_batches() {
        assert!(Responses::parse(&payload(URLS), "revoked", "main").is_none());
        assert!(Responses::parse(&payload(&URLS[..3]), "owner", "main").is_none());
        let mut urls = URLS.to_vec();
        urls[3] = urls[0];
        assert!(Responses::parse(&payload(&urls), "owner", "main").is_none());
        urls[3] = "https://example.com/assets/async/44.d.js";
        assert!(Responses::parse(&payload(&urls), "owner", "main").is_none());
    }
}
