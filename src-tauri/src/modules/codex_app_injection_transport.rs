//! A CDP session belongs to the polling loop and its currently visible targets.
//! Renderer source is installed lazily when a document has no matching updater.
use super::*;
use std::sync::Arc;
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Default)]
pub(super) struct Transport {
    connections: HashMap<String, Connection>,
}

struct Connection {
    socket: Socket,
    early_scripts: HashSet<&'static str>,
    sent: HashMap<&'static str, SentState>,
}

struct SentState {
    configuration_key: String,
    payload: Arc<Value>,
}

pub(super) struct RendererUpdate<'a> {
    pub kind: &'static str,
    pub definition: &'a str,
    pub configuration_key: &'a str,
    pub configuration: &'a Value,
    pub payload: Arc<Value>,
    pub install_before_document: bool,
}

impl RendererUpdate<'_> {
    const REGISTRY: &'static str = "globalThis.__cockpitCodexRenderers";

    fn call(&self, unchanged: bool) -> String {
        let payload = if unchanged {
            &Value::Null
        } else {
            self.payload.as_ref()
        };
        format!(
            "{}?.[{:?}]?.({}, {}) ?? null",
            Self::REGISTRY,
            self.kind,
            payload,
            json!(self.configuration_key)
        )
    }

    fn install(&self, early: bool) -> String {
        let key = serde_json::to_string(self.configuration_key).expect("serialize string");
        let registry = Self::REGISTRY;
        let kind = self.kind;
        let definition = self.definition;
        let configuration = self.configuration;
        // Hooks need the launch catalog before native scripts run. Do not
        // treat that catalog as the current host state after a navigation.
        let call = if early {
            format!("update({}, configuration)", self.payload)
        } else {
            self.call(false)
        };
        format!(
            r#"(() => {{
                if (location.protocol !== "app:" || location.host !== "-") return null;
                const update = {definition};
                const configuration = {configuration};
                let latest = null;
                ({registry} ||= Object.create(null))[{kind:?}] = (payload, version) => {{
                    if (version !== {key}) return null;
                    if (payload !== null) latest = payload;
                    return latest === null ? null : update(latest, configuration);
                }};
                return {call};
            }})()"#
        )
    }
}

impl Transport {
    pub async fn targets<'a>(
        &mut self,
        client: &Client,
        port: u16,
        polled: &'a mut Option<Vec<CdpTarget>>,
    ) -> &'a [CdpTarget] {
        if polled.is_none() {
            let targets: Vec<_> = query_targets(client, port)
                .await
                .into_iter()
                .filter(is_codex_app_target)
                .collect();
            self.reconcile(&targets);
            *polled = Some(targets);
        }
        polled.as_deref().unwrap_or_default()
    }
    pub fn reconcile(&mut self, targets: &[CdpTarget]) {
        self.connections.retain(|url, _| {
            targets
                .iter()
                .any(|target| target.websocket_url.as_ref() == Some(url))
        });
    }

    async fn connect(&mut self, url: &str) -> Option<&mut Connection> {
        if !self.connections.contains_key(url) {
            let (socket, _) = timeout(CDP_CONNECT_TIMEOUT, connect_async(url))
                .await
                .ok()?
                .ok()?;
            self.connections.insert(
                url.to_owned(),
                Connection {
                    socket,
                    early_scripts: HashSet::new(),
                    sent: HashMap::new(),
                },
            );
        }
        self.connections.get_mut(url)
    }

    pub async fn update(
        &mut self,
        target: &CdpTarget,
        update: &RendererUpdate<'_>,
    ) -> Option<InjectionEvalResult> {
        let url = renderer_url(target)?;
        let connection = self.connect(url).await?;
        let value = timeout(CDP_CONNECT_TIMEOUT, connection.update(update))
            .await
            .ok()
            .flatten();
        if value.is_none() {
            self.connections.remove(url);
        }
        value.as_ref().map(InjectionEvalResult::from_cdp)
    }

    pub async fn voice(&mut self, target: &CdpTarget, install: &str) -> bool {
        let Some(url) = renderer_url(target) else {
            return false;
        };
        let Some(connection) = self.connect(url).await else {
            return false;
        };
        let value = timeout(CDP_CONNECT_TIMEOUT, connection.voice(install))
            .await
            .ok()
            .flatten();
        if value.is_none() {
            self.connections.remove(url);
        }
        value == Some(true)
    }
}

fn renderer_url(target: &CdpTarget) -> Option<&str> {
    // Limit persistent connections and document scripts to the official app.
    is_codex_app_target(target)
        .then_some(target.websocket_url.as_deref())
        .flatten()
}

impl Connection {
    async fn reply(&mut self, id: u64, method: &str, params: Value) -> Option<Value> {
        self.socket
            .send(Message::Text(
                json!({ "id": id, "method": method, "params": params })
                    .to_string()
                    .into(),
            ))
            .await
            .ok()?;
        while let Some(message) = self.socket.next().await {
            match message.ok()? {
                Message::Text(text) => {
                    let Ok(value) = serde_json::from_str::<Value>(&text) else {
                        continue;
                    };
                    if value["id"].as_u64() == Some(id) {
                        return (value.get("error").is_none()).then_some(value);
                    }
                }
                Message::Close(_) => return None,
                _ => {}
            }
        }
        None
    }

    async fn evaluate(&mut self, expression: String) -> Option<Value> {
        let reply = self
            .reply(
                2,
                "Runtime.evaluate",
                json!({
                    "expression": expression, "returnByValue": true, "awaitPromise": false
                }),
            )
            .await?;
        reply
            .pointer("/result/exceptionDetails")
            .is_none()
            .then_some(reply)
    }

    async fn install_on_new_document(&mut self, kind: &'static str, source: &str) -> Option<()> {
        if !self.early_scripts.contains(kind) {
            if self.early_scripts.is_empty() {
                self.reply(0, "Page.enable", json!({})).await?;
            }
            let response = self
                .reply(
                    1,
                    "Page.addScriptToEvaluateOnNewDocument",
                    json!({ "source": source }),
                )
                .await?;
            response
                .pointer("/result/identifier")?
                .as_str()
                .filter(|value| !value.is_empty())?;
            self.early_scripts.insert(kind);
        }
        Some(())
    }

    async fn update(&mut self, script: &RendererUpdate<'_>) -> Option<Value> {
        let unchanged = self.sent.get(script.kind).is_some_and(|state| {
            state.configuration_key == script.configuration_key && state.payload == script.payload
        });
        if script.install_before_document && !self.early_scripts.contains(script.kind) {
            self.install_on_new_document(script.kind, &script.install(true))
                .await?;
        }
        let reply = self.evaluate(script.call(unchanged)).await?;
        let reply = if reply.pointer("/result/result/value")?.is_null() {
            // Navigation resets the execution context even when the target
            // URL is unchanged. Restore the latest state in the new document.
            self.evaluate(script.install(false)).await?
        } else {
            reply
        };
        if !reply.pointer("/result/result/value")?.is_object() {
            return None;
        }
        if !unchanged {
            self.sent.insert(
                script.kind,
                SentState {
                    configuration_key: script.configuration_key.to_owned(),
                    payload: script.payload.clone(),
                },
            );
        }
        Some(reply)
    }

    async fn voice(&mut self, install: &str) -> Option<bool> {
        self.install_on_new_document(VOICE_SCRIPT_KIND, install)
            .await?;
        let check = "(() => { const wrapper = globalThis[Symbol.for('cockpit.voice.transport')]; return Boolean(wrapper && typeof MessagePort !== 'undefined' && MessagePort.prototype.postMessage === wrapper); })()";
        let reply = self.evaluate(check.to_string()).await?;
        if reply.pointer("/result/result/value")?.as_bool()? {
            return Some(true);
        }
        self.evaluate(install.to_string())
            .await?
            .pointer("/result/result/value")?
            .as_bool()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn renderer_sends_only_state_until_document_reloads() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
            for (sequence, install, model) in [
                (0, false, None),
                (1, true, Some("first")),
                (2, false, Some("first")),
                (3, false, Some("changed")),
                (4, false, None),
                (5, true, Some("reloaded")),
            ] {
                let request = socket.next().await.unwrap().unwrap();
                let request: Value = serde_json::from_str(request.to_text().unwrap()).unwrap();
                assert_eq!(request["method"], "Runtime.evaluate");
                let expression = request["params"]["expression"].as_str().unwrap();
                if install {
                    assert!(expression.len() > 100_000);
                    assert!(expression.contains("heavy_renderer_definition"));
                    assert!(expression.contains("fixture-localized-label"));
                } else {
                    assert!(expression.len() < 400);
                    assert!(!expression.contains("fixture-localized-label"));
                    if sequence == 2 {
                        assert!(expression.contains("(null,"));
                        assert!(!expression.contains("selectedModel"));
                    }
                }
                let result = match model {
                    Some(model) => json!({"selectedModel":model, "refreshRequestToken":"fixture"}),
                    None => Value::Null,
                };
                assert_eq!(request["id"], 2, "{sequence}");
                socket
                    .send(Message::Text(
                        json!({"id":request["id"], "result":{"result":{"value":result}}})
                            .to_string()
                            .into(),
                    ))
                    .await
                    .unwrap();
            }
        });
        let target = CdpTarget {
            target_type: "page".into(),
            target_id: "fixture".into(),
            url: "app://-/home".into(),
            websocket_url: Some(format!("ws://127.0.0.1:{port}/devtools/page/fixture")),
        };
        let mut transport = Transport::default();
        let definition = format!(
            "(state, labels) => {{ /* heavy_renderer_definition {} */ return state; }}",
            "x".repeat(100_000)
        );
        let labels = json!({"close":"fixture-localized-label"});
        for model in ["first", "first", "changed", "reloaded"] {
            let update = RendererUpdate {
                kind: QUOTA_SCRIPT_KIND,
                definition: &definition,
                configuration_key: "fixture",
                configuration: &labels,
                payload: Arc::new(json!({"selectedModel":model})),
                install_before_document: false,
            };
            let result = transport.update(&target, &update).await.unwrap();
            assert_eq!(result.selected_model.as_deref(), Some(model));
            assert_eq!(result.refresh_request_token.as_deref(), Some("fixture"));
        }
        server.await.unwrap();
        transport.reconcile(&[]);
        assert!(transport.connections.is_empty());
    }
}
