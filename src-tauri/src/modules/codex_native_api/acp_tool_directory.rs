//! The CLI only sees a small working set. All calls still resolve against
//! declarations owned by this request, with the original schema and namespace.
use super::*;

// Presentation budgets, never rejection limits.
const INLINE_BYTES: usize = 64 * 1024;
const INLINE_COUNT: usize = 128;
const PAGE_BYTES: usize = 32 * 1024;

impl Tool {
    fn label(&self) -> String {
        self.namespace
            .as_ref()
            .map_or_else(|| self.name.clone(), |ns| format!("{ns}.{}", self.name))
    }

    fn description(&self) -> Cow<'_, str> {
        match &self.namespace_description {
            Some(ns) => Cow::Owned(format!("{ns}\n\n{}", self.description)),
            None => Cow::Borrowed(&self.description),
        }
    }

    pub(super) fn definition(&self) -> Value {
        json!({"id":self.alias, "name":self.label(), "description":self.description(),
            "inputSchema":self.schema,"provider":"codex","category":"custom","requiresApproval":false})
    }

    pub(super) fn mcp_definition(&self) -> Value {
        // agy exposes the hashed MCP identifier to the model. Identify the
        // corresponding client tool even when it omits the display title.
        let description = format!("Codex client tool {}. {}", self.label(), self.description());
        json!({"name":self.alias,"title":self.label(),"description":description,"inputSchema":self.schema})
    }

    fn essential(&self) -> bool {
        is_codex_reader(self.namespace.as_deref(), &self.name)
            || (self.namespace.is_none()
                && matches!(
                    self.name.as_str(),
                    "exec_command"
                        | "write_stdin"
                        | "shell"
                        | "shell_command"
                        | "read_file"
                        | "write_file"
                        | "apply_patch"
                        | "view_image"
                        | "update_plan"
                        | "request_user_input"
                        | "codex_generate_image"
                        | "tool_search"
                ))
    }
}

impl ToolCatalog {
    fn helper(
        &mut self,
        base: &str,
        description: &str,
        parameters: Value,
    ) -> Result<String, ServiceError> {
        let mut name = base.to_owned();
        while self.supports(&name) {
            name.insert_str(0, "local_");
        }
        self.add(&json!({"name":name,"type":"function","description":description,"parameters":parameters}),None,None)?;
        Ok(name)
    }

    pub(super) fn prepare_directory(&mut self) -> Result<(), ServiceError> {
        let mut bytes = 0;
        let large = self.tools.len() > INLINE_COUNT
            || self.tools.values().any(|t| {
                bytes += super::super::request_metrics::json_bytes(&t.definition());
                bytes > INLINE_BYTES
            });
        if large {
            for t in self.tools.values_mut() {
                t.deferred = !t.essential();
            }
        }
        let local = self.tools.values().any(|t| t.deferred);
        if self.search || local {
            let name = self.helper("call_discovered_tool",
                "Call a tool found by search. Use the returned id as toolId and supply its input object.",
                json!({"type":"object","properties":{"toolId":{"type":"string"},"input":{"type":"object"}},"required":["toolId","input"],"additionalProperties":false}))?;
            self.invoke = Some(name);
        }
        if local {
            let name = self.helper(if self.search {"search_declared_tools"} else {"tool_search"},
                "Search additional tools declared for this turn by name or keywords. Empty query lists tools. Use next_offset for subsequent pages.",
                json!({"type":"object","properties":{"query":{"type":"string"},"offset":{"type":"integer","minimum":0}},"required":["query"],"additionalProperties":false}))?;
            self.lookup = Some(name);
        }
        Ok(())
    }

    pub(super) fn page(&self, args: &Value) -> Value {
        let query = args["query"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let offset = args["offset"].as_u64().unwrap_or(0) as usize;
        let mut hits = Vec::new();
        for tool in self.tools.values().filter(|t| t.deferred) {
            let label = tool.label().to_lowercase();
            let score = if query.is_empty() {
                1
            } else if label == query || tool.name.eq_ignore_ascii_case(&query) {
                4
            } else if label.contains(&query) {
                3
            } else if words.iter().all(|w| label.contains(w)) {
                2
            } else {
                let description = tool.description().to_lowercase();
                if !words
                    .iter()
                    .all(|w| label.contains(w) || description.contains(w))
                {
                    continue;
                }
                1
            };
            hits.push((std::cmp::Reverse(score), label, tool));
        }
        hits.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut tools = Vec::new();
        let mut bytes = 0;
        for (_, _, tool) in hits.iter().skip(offset) {
            let definition = tool.definition();
            bytes += super::super::request_metrics::json_bytes(&definition);
            if !tools.is_empty() && (bytes > PAGE_BYTES || tools.len() == 10) {
                break;
            }
            tools.push(definition);
        }
        let next = offset.saturating_add(tools.len());
        json!({"type":"acp_catalog_page","output":{"tools":tools,
            "next_offset":(next < hits.len()).then_some(next),
            "instructions":format!("Use {} with id as toolId and the declared input object.",self.invoke.as_deref().unwrap_or_default())}})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declarations(n: usize) -> Value {
        let items = (0..n)
            .map(|i| {
                json!({"type":"function", "name":format!("lookup_{i}"),
            "parameters":{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]},
            "description":"x".repeat(512)})
            })
            .collect::<Vec<_>>();
        json!([{"type":"namespace","name":"inventory","tools":items},
            {"type":"function","name":"exec_command"}])
    }

    #[test]
    fn antigravity_mcp_identifies_namespaced_client_tools_without_changing_their_identity() {
        let catalog = ToolCatalog::from_tools(Some(&json!([
            {"type":"namespace","name":"mcp__cua_repl","tools":[
                {"type":"function","name":"js","description":"Client automation",
                 "parameters":{"type":"object","properties":{"code":{"type":"string"}},"required":["code"]}}
            ]}
        ]))).unwrap();
        let tool = &catalog.mcp_definitions()[0];
        assert!(tool["description"].as_str().unwrap().contains("mcp__cua_repl.js"));
        let params = json!({"toolId":tool["name"],"input":{"code":"fixture"}});
        let call = catalog.route_call(&params, "call_test", &ToolCatalog::default(), true).unwrap();
        assert_eq!(call["namespace"], "mcp__cua_repl");
        assert_eq!(call["name"], "js");
        assert_eq!(call["type"], "function_call");
        assert_eq!(catalog.delegate_definitions()[0]["description"], "Client automation");
    }

    #[test]
    fn acp_directory_keeps_large_catalog_searchable_and_validates_the_real_schema() {
        let tools = declarations(3200);
        let request = json!({"tools":tools,"input":"ok"});
        input_items(&request).unwrap();
        let catalog = ToolCatalog::from_request(&request).unwrap();
        let defs = catalog.delegate_definitions();
        assert_eq!(defs.len(), 3);
        let alias = |name: &str| defs.iter().find(|d| d["name"] == name).unwrap()["id"].clone();
        let discovered = ToolCatalog::default();
        for mcp in [false, true] {
            let search = |q: &str, offset: u32| {
                catalog
                    .route_call(
                        &json!({"toolId":alias("tool_search"),"input":{"query":q,"offset":offset}}),
                        "call_1",
                        &discovered,
                        mcp,
                    )
                    .unwrap()
            };
            let a = search("", 0);
            let b = search("", 10);
            assert_eq!(a["output"]["next_offset"], 10);
            assert_ne!(a["output"]["tools"][0]["id"], b["output"]["tools"][0]["id"]);
            let found = search("inventory.lookup_3199", 0);
            let mut call = json!({"toolId":alias("call_discovered_tool"),"input":{"toolId":found["output"]["tools"][0]["id"],"input":{"id":2}}});
            let item = catalog
                .route_call(&call, "call_2", &discovered, mcp)
                .unwrap();
            assert_eq!(item["name"], "lookup_3199");
            assert_eq!(item["namespace"], "inventory");
            call["input"]["input"]["id"] = json!("bad");
            assert!(catalog
                .route_call(&call, "call_3", &discovered, mcp)
                .is_err());
            call["input"]["toolId"] = json!("not-authorized");
            assert!(catalog
                .route_call(&call, "call_4", &discovered, mcp)
                .is_err());
        }
    }

    #[test]
    fn acp_directory_preserves_official_discovery_and_includes_hidden_schema_changes() {
        let mut tools = declarations(309);
        tools
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"tool_search","execution":"client"}));
        let catalog = ToolCatalog::from_tools(Some(&tools)).unwrap();
        let item = catalog
            .client_item("tool_search", json!({"query":"drive"}), "test")
            .unwrap();
        assert_eq!(item["type"], "tool_search_call");
        assert!(catalog.supports("search_declared_tools"));
        tools[0]["tools"][200]["parameters"]["properties"]["id"]["type"] = json!("string");
        assert_ne!(
            catalog.fingerprint(),
            ToolCatalog::from_tools(Some(&tools)).unwrap().fingerprint()
        );
        let mut discovered = ToolCatalog::default();
        let page = discovered.accept_discovery(&declarations(309), &mut Default::default()).unwrap();
        assert_eq!(page["tools"].as_array().unwrap().len(), 310);
    }
}
