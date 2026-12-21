// The two lists are independent: the first origin is current, the rest are aliases.
use super::{account, atomic_write, logger};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, Mutex, RwLock};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Routes {
    revision: u64,
    global: Vec<String>,
    mainland: Vec<String>,
    route_signature: String,
}

fn builtin() -> Routes {
    Routes {
        revision: 1,
        global: [
            "https://ai.api.tm",
            "https://api.apikey.fan",
            "https://api.apikey.fun",
        ]
        .map(String::from)
        .into(),
        mainland: [
            "https://slb.api.tm",
            "https://slb.apikey.fan",
            "https://slb.apikey.fun",
        ]
        .map(String::from)
        .into(),
        route_signature: String::new(),
    }
}

fn valid_origin(s: &str) -> bool {
    reqwest::Url::parse(s).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.domain().is_some()
            && u.origin().ascii_serialization() == s
    })
}

impl Routes {
    fn verified(&self) -> bool {
        let mut seen = std::collections::HashSet::new();
        if self.global.is_empty()
            || self.mainland.is_empty()
            || !self
                .global
                .iter()
                .chain(&self.mainland)
                .all(|s| valid_origin(s) && seen.insert(s))
        {
            return false;
        }
        let Ok(key) = STANDARD.decode(include_str!("relay-signing.pub").trim()) else {
            return false;
        };
        let Ok(signature) = STANDARD.decode(&self.route_signature) else {
            return false;
        };
        let message = serde_json::to_vec(&(
            "cockpit.apikey_fun.v1",
            self.revision,
            &self.global,
            &self.mainland,
        ))
        .unwrap();
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
            .verify(&message, &signature)
            .is_ok()
    }

    fn replaces(&self, previous: &Self) -> bool {
        self.revision > previous.revision
            && previous.global.iter().all(|s| self.global.contains(s))
            && previous.mainland.iter().all(|s| self.mainland.contains(s))
            && self.verified()
    }

    fn resolve(&self, raw: &str) -> Option<String> {
        let parsed = reqwest::Url::parse(raw.trim()).ok()?;
        if !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
            || !matches!(parsed.path(), "/" | "/v1" | "/v1/")
        {
            return None;
        }
        let origin = parsed.origin().ascii_serialization();
        let list = [&self.global, &self.mainland]
            .into_iter()
            .find(|list| list.contains(&origin))?;
        Some(format!(
            "{}{}",
            list[0],
            parsed.path().trim_end_matches('/')
        ))
    }
}
const CACHE: &str = "apikey-fun-routes.json";
static CURRENT: LazyLock<RwLock<Routes>> = LazyLock::new(|| {
    let base = builtin();
    let saved = account::get_data_dir()
        .ok()
        .and_then(|dir| std::fs::read(dir.join(CACHE)).ok())
        .and_then(|b| serde_json::from_slice::<Routes>(&b).ok());
    RwLock::new(saved.filter(|r| r.replaces(&base)).unwrap_or(base))
});
pub fn current() -> Routes {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone()
}
pub fn endpoint(mainland: bool) -> String {
    let r = CURRENT.read().unwrap_or_else(|e| e.into_inner());
    if mainland {
        r.mainland[0].clone()
    } else {
        r.global[0].clone()
    }
}
pub fn resolve(raw: &str) -> Option<String> {
    CURRENT
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .resolve(raw)
}
pub fn normalize_legacy_apikey_fun_url(raw: &str) -> Option<String> {
    if let Some(next) = resolve(raw) {
        return (next != raw.trim().trim_end_matches('/')).then_some(next);
    }
    None
}

pub fn normalize_legacy_website(raw: &str) -> Option<String> {
    let mut parsed = reqwest::Url::parse(raw.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str() != Some("apikey.fun") {
        return None;
    }
    parsed.set_host(Some("apikey.fan")).ok()?;
    Some(parsed.to_string().trim_end_matches('/').to_owned())
}

pub fn refresh(payload: Option<&serde_json::Value>) -> bool {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let result = (|| -> Result<bool, String> {
        let dir = account::get_data_dir()?;
        let mut active = current();
        if let Some(value) = payload.and_then(|p| p.get("apikey_fun")) {
            let next = serde_json::from_value::<Routes>(value.clone()).ok();
            match next {
                Some(r) if r.replaces(&active) => {
                    atomic_write::write_string_atomic(
                        &dir.join(CACHE),
                        &serde_json::to_string(&r).unwrap(),
                    )?;
                    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = r.clone();
                    active = r;
                }
                Some(r)
                    if r.revision == active.revision
                        && r.global == active.global
                        && r.mainland == active.mainland
                        && r.verified() => {}
                _ => logger::log_warn("[Relay] ignored invalid or outdated route manifest"),
            }
        }
        let marker = dir.join("apikey-fun-migration-version");
        let revision = active.revision.to_string();
        if std::fs::read_to_string(&marker).ok().as_ref() == Some(&revision) {
            return Ok(false);
        }
        super::sponsor_route_sync::sync_apikey_fun_routes()?;
        super::apikey_fun_migration::migrate_clients()?;
        atomic_write::write_string_atomic(&marker, &revision)?;
        Ok(true)
    })();
    result.unwrap_or_else(|e| {
        logger::log_warn(&format!("[Relay] migration pending: {e}"));
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verify_published_manifest_and_reject_tampering() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../../../remote-config.json")).unwrap();
        let mut r: Routes =
            serde_json::from_value(config["apiRelayProviders"]["apikey_fun"].clone()).unwrap();
        assert!(r.verified());
        assert!(!r.replaces(&r));
        r.global[0] = "https://changed.invalid".into();
        assert!(!r.verified());
        assert!(!valid_origin("http://example.org"));
        assert!(!valid_origin("https://user@example.org"));
    }
    #[test]
    fn signed_updates_cannot_change_lane_or_replay_a_revision() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../../../remote-config.json")).unwrap();
        let signed: Routes =
            serde_json::from_value(config["apiRelayProviders"]["apikey_fun"].clone()).unwrap();
        let mut previous = builtin();
        previous.revision = 0;
        assert!(signed.replaces(&previous));
        std::mem::swap(&mut previous.global, &mut previous.mainland);
        assert!(!signed.replaces(&previous));
        assert!(!signed.replaces(&signed));
    }

    #[test]
    fn migrate_per_route_only() {
        let r = builtin();
        for tld in ["fun", "fan"] {
            for path in ["", "/v1"] {
                for (old, new) in [("api", "ai"), ("slb", "slb")] {
                    assert_eq!(
                        r.resolve(&format!("https://{old}.apikey.{tld}{path}/")),
                        Some(format!("https://{new}.api.tm{path}"))
                    );
                }
            }
        }
        for s in [
            "https://api.apikey.fan/custom",
            "https://api.apikey.fan:8888",
            "https://api.apikey.fan?key=1",
            "https://fake.api.tm",
            "https://apikey.fan",
        ] {
            assert_eq!(r.resolve(s), None);
        }
    }
}
