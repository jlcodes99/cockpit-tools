//! Native tool requests are executed by the requesting Codex client. Never
//! open the requested path, run a shell or fetch a caller URL on the gateway.
use super::*;

pub(super) fn capabilities(catalog: &ToolCatalog) -> Value {
    let terminal = catalog.client_field("exec_command", "cmd");
    let read = terminal || catalog.supports("read_file");
    let write = catalog.supports("write_file") || catalog.supports("apply_patch");
    json!({"fs":{"readTextFile":read,"writeTextFile":write},"terminal":terminal})
}

#[derive(Default)]
pub(super) struct Bridge {
    pub workspace: PathBuf,
    pub replies: HashMap<String, Reply>,
    // Antigravity has only an approval RPC, no fs/terminal client RPC.
    // Publish the translated operation once the native attempt is stopped.
    pub handoff: Option<Value>,
    pub forwarded: Option<String>,
    pub nudged: bool,
    pub unsupported: bool,
    forwarded_ids: HashSet<String>,
    files: HashMap<String, String>,
    terminals: HashMap<String, Value>,
}

pub(super) enum Reply {
    Read {
        path: String,
        full: bool,
        shell: bool,
    },
    Write {
        path: String,
        content: String,
        patch: bool,
    },
    Terminal,
}

pub(super) fn rpc_error(id: &Value, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":message}})
}

fn result(id: &Value, value: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":value})
}

pub(super) fn call_id() -> String {
    format!("call_wb_{}", uuid::Uuid::new_v4().simple())
}

fn text_output(output: &Value) -> Option<String> {
    if let Some(text) = output.as_str() {
        return Some(text.into());
    }
    let texts = output
        .as_array()?
        .iter()
        .map(|p| p["text"].as_str())
        .collect::<Option<Vec<_>>>()?;
    Some(texts.join("\n"))
}

// Parse only the client's envelope, never an exit status printed by a command.
fn process_output(text: &str) -> Option<(i32, &str)> {
    let (header, body) = text.split_once("\nOutput:\n")?;
    let status = header
        .lines()
        .find_map(|s| {
            s.strip_prefix("Process exited with code ")
                .or_else(|| s.strip_prefix("Exit code: "))
        })?
        .trim()
        .parse()
        .ok()?;
    Some((status, body))
}

fn exec(catalog: &ToolCatalog, id: &str, cmd: &str, cwd: Option<&str>) -> Option<Value> {
    let mut args = json!({"cmd":cmd});
    if let Some(dir) = cwd {
        if !catalog.client_field("exec_command", "workdir") {
            return None;
        }
        args["workdir"] = json!(dir);
    }
    if catalog.client_field("exec_command", "yield_time_ms") {
        args["yield_time_ms"] = json!(30_000);
    }
    catalog.client_item("exec_command", args, id)
}

#[cfg(not(windows))]
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(windows)]
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn read(
    catalog: &ToolCatalog,
    id: &str,
    path: &str,
    start: u64,
    count: Option<u64>,
) -> Option<Value> {
    if start == 0 || count == Some(0) {
        return None;
    }
    let end = match count {
        Some(n) => Some(start.checked_add(n - 1)?),
        None => None,
    };
    if catalog.supports("read_file") {
        let mut args = json!({"file_path":path});
        if start > 1 {
            args["offset"] = json!(start);
        }
        if let Some(n) = count {
            args["limit"] = json!(n);
        }
        if let Some(item) = catalog.client_item("read_file", args, id) {
            return Some(item);
        }
    }
    // Paths are data. Quote for the client's shell, including filenames
    // containing quotes, command substitutions and leading hyphens.
    #[cfg(not(windows))]
    let cmd = {
        let path = if path.starts_with('-') {
            format!("./{path}")
        } else {
            path.into()
        };
        let quoted = quote(&path);
        let to = end.map(|n| n.to_string()).unwrap_or_else(|| "$".into());
        format!("sed -n '{start},{to}p' {quoted}")
    };
    #[cfg(windows)]
    let cmd = {
        let quoted = quote(path);
        let limit = end
            .map(|n| format!(" -First {}", n - start + 1))
            .unwrap_or_default();
        format!(
            "Get-Content -LiteralPath {quoted} -ErrorAction Stop | Select-Object -Skip {}{limit}",
            start - 1
        )
    };
    exec(catalog, id, &cmd, None)
}

fn patch(
    catalog: &ToolCatalog,
    id: &str,
    path: &str,
    old: Option<&str>,
    text: &str,
) -> Option<Value> {
    if path.trim() != path || path.contains(['\n', '\r']) {
        return None;
    }
    let mut patch = String::from("*** Begin Patch\n");
    if let Some(before) = old {
        if before.is_empty() {
            return None;
        }
        patch.push_str(&format!("*** Update File: {path}\n@@\n"));
        for line in before.lines() {
            patch.push_str(&format!("-{line}\n"));
        }
    } else {
        patch.push_str(&format!("*** Add File: {path}\n"));
    }
    for line in text.lines() {
        patch.push_str(&format!("+{line}\n"));
    }
    patch.push_str("*** End Patch");
    catalog.client_item("apply_patch", json!({"input":patch}), id)
}

impl Bridge {
    /// A repeated permission event is not another request to execute the tool.
    pub fn offer(&mut self, catalog: &ToolCatalog, call: &Value) {
        if let Some(id) = call["toolCallId"].as_str() {
            if self.forwarded_ids.contains(id) {
                return;
            }
            if let Some(item) = self.antigravity(catalog, call) {
                self.forwarded_ids.insert(id.to_owned());
                self.handoff = Some(item);
                return;
            }
        }
        self.unsupported = true;
    }

    pub fn reset(&mut self) {
        *self = Self {
            workspace: std::mem::take(&mut self.workspace),
            ..Self::default()
        };
    }

    fn path<'a>(&self, value: &'a Value) -> Option<&'a str> {
        let path = value
            .as_str()
            .filter(|p| !p.is_empty() && !p.contains('\0'))?;
        // WorkBuddy resolves relative paths against its isolated CLI cwd.
        // Restore client-relative paths before requesting the operation.
        let relative = Path::new(path)
            .strip_prefix(&self.workspace)
            .ok()
            .and_then(Path::to_str);
        Some(
            relative
                .map(|s| if s.is_empty() { "." } else { s })
                .unwrap_or(path),
        )
    }

    fn write(&self, catalog: &ToolCatalog, id: &str, path: &str, text: &str) -> Option<Value> {
        catalog
            .client_item("write_file", json!({"file_path":path,"content":text}), id)
            .or_else(|| {
                patch(
                    catalog,
                    id,
                    path,
                    self.files.get(path).map(String::as_str),
                    text,
                )
            })
    }

    pub fn antigravity(&self, catalog: &ToolCatalog, call: &Value) -> Option<Value> {
        let name = call["name"].as_str()?;
        let input = &call["rawInput"];
        if !input.is_object() || call["toolCallId"].as_str()?.is_empty() {
            return None;
        }
        let id = call_id();
        // Codex clients may advertise shell_command instead of exec_command.
        // Never drop an explicit working directory or switch tools after a refusal.
        let client_command = |cmd: &str, cwd: Option<&str>| {
            if catalog.supports("exec_command") {
                return exec(catalog, &id, cmd, cwd);
            }
            if !catalog.client_field("shell_command", "command") {
                return None;
            }
            let mut args = json!({"command":cmd});
            if let Some(dir) = cwd {
                if !catalog.client_field("shell_command", "workdir") {
                    return None;
                }
                args["workdir"] = json!(dir);
            }
            catalog.client_item("shell_command", args, &id)
        };
        // Use the exact proposed diff when provided, including the original
        // lines. Codex will reject an edit if its context no longer matches.
        if call["kind"] == "edit" {
            if let Some([diff]) = call["content"].as_array().map(Vec::as_slice) {
                if diff["type"] == "diff" && diff["oldText"].is_string() {
                    let path = self.path(&diff["path"])?;
                    if let Some(target) = input.get("Path").or_else(|| input.get("TargetFile")) {
                        if self.path(target)? != path {
                            return None;
                        }
                    }
                    return patch(
                        catalog,
                        &id,
                        path,
                        diff["oldText"].as_str(),
                        diff["newText"].as_str()?,
                    );
                }
            }
        }
        match name {
            "read_file" | "view_file" if call["kind"] == "read" => {
                let path = self.path(input.get("Path").unwrap_or(&input["AbsolutePath"]))?;
                let start = input.get("StartLine").map_or(Some(1), Value::as_u64)?;
                let count = match input.get("EndLine") {
                    Some(end) => Some(end.as_u64()?.checked_sub(start)?.checked_add(1)?),
                    None => None,
                };
                read(catalog, &id, path, start, count)
            }
            "list_dir" | "list_directory"
                if matches!(call["kind"].as_str(), Some("read" | "search")) =>
            {
                let dir = self.path(input.get("DirectoryPath").unwrap_or(&input["Path"]))?;
                #[cfg(not(windows))]
                let cmd = format!("ls -la -- {}", quote(dir));
                #[cfg(windows)]
                let cmd = format!("Get-ChildItem -Force -LiteralPath {}", quote(dir));
                client_command(&cmd, None)
            }
            "grep_search" if call["kind"] == "search" => {
                let query = input["Query"].as_str()?;
                let dir = self.path(&input["SearchPath"])?;
                let mut cmd = String::from("rg -n");
                if input["IsRegex"] != true {
                    cmd.push_str(" -F");
                }
                if input["CaseInsensitive"] == true {
                    cmd.push_str(" -i");
                }
                for glob in input["Includes"].as_array().into_iter().flatten() {
                    cmd.push_str(&format!(" -g {}", quote(glob.as_str()?)));
                }
                cmd.push_str(&format!(" -- {} {}", quote(query), quote(dir)));
                client_command(&cmd, None)
            }
            "command" | "run_command" if call["kind"] == "execute" => {
                let command = input
                    .get("CommandLine")
                    .or_else(|| input.get("Command"))?
                    .as_str()?;
                let cwd = input.get("Cwd").and_then(|p| self.path(p));
                client_command(command, cwd)
            }
            "write_file" | "write_to_file" if call["kind"] == "edit" => {
                let path = self.path(input.get("TargetFile").unwrap_or(&input["Path"]))?;
                let content = input
                    .get("CodeContent")
                    .unwrap_or(&input["Content"])
                    .as_str()?;
                self.write(catalog, &id, path, content)
            }
            // Forward exact client operations only; no namespace guessing.
            _ => {
                let mut args = input.clone();
                if !catalog.client_field(name, "toolSummary") {
                    args.as_object_mut()?.remove("toolSummary");
                }
                catalog.client_item(name, args, &id)
            }
        }
    }

    pub fn request(
        &self,
        catalog: &ToolCatalog,
        method: &str,
        params: &Value,
        id: &str,
    ) -> Option<(Value, Reply)> {
        match method {
            "fs/read_text_file" => {
                let path = self.path(&params["path"])?;
                let line = params.get("line").map_or(Some(1), Value::as_u64)?;
                let limit = match params.get("limit") {
                    None => None,
                    Some(v) => Some(v.as_u64()?),
                };
                let item = read(catalog, id, path, line, limit)?;
                let shell = item["name"] == "exec_command";
                Some((
                    item,
                    Reply::Read {
                        path: path.into(),
                        full: line == 1 && limit.is_none(),
                        shell,
                    },
                ))
            }
            "fs/write_text_file" => {
                let path = self.path(&params["path"])?;
                let text = params["content"].as_str()?;
                let item = self.write(catalog, id, path, text)?;
                let patch = item["name"] == "apply_patch";
                Some((
                    item,
                    Reply::Write {
                        path: path.into(),
                        content: text.into(),
                        patch,
                    },
                ))
            }
            "terminal/create" => {
                if params
                    .get("env")
                    .is_some_and(|e| e.as_array().is_none_or(|a| !a.is_empty()))
                    || params
                        .get("args")
                        .is_some_and(|e| e.as_array().is_none_or(|a| !a.is_empty()))
                {
                    return None;
                }
                let cmd = params["command"].as_str()?;
                let cwd = params.get("cwd").and_then(|p| self.path(p));
                Some((exec(catalog, id, cmd, cwd)?, Reply::Terminal))
            }
            _ => None,
        }
    }

    pub fn terminal(&mut self, method: &str, params: &Value, rpc: &Value) -> Value {
        let key = params["terminalId"].as_str().unwrap_or_default();
        let Some(terminal) = self.terminals.get(key) else {
            return rpc_error(rpc, "Unknown Codex terminal");
        };
        match method {
            "terminal/wait_for_exit" => result(rpc, terminal["exitStatus"].clone()),
            "terminal/output" => result(rpc, terminal.clone()),
            "terminal/release" => {
                self.terminals.remove(key);
                result(rpc, json!({}))
            }
            _ => rpc_error(rpc, "This command has already exited"),
        }
    }

    pub fn complete(&mut self, rpc: &Value, reply: Reply, output: &Value) -> Value {
        if output["isError"] == true || output["status"] == "error" || output["success"] == false {
            return rpc_error(
                rpc,
                output["error"]["message"]
                    .as_str()
                    .unwrap_or("Codex rejected the operation"),
            );
        }
        let Some(text) =
            text_output(output).or_else(|| output.is_object().then(|| output.to_string()))
        else {
            return rpc_error(rpc, "Codex returned no text result");
        };
        let parsed = process_output(&text);
        let failed = || rpc_error(rpc, &text);
        match reply {
            Reply::Read { path, full, shell } => {
                let content = if !shell {
                    text.as_str()
                } else {
                    match parsed {
                        Some((0, content)) => content,
                        _ => return failed(),
                    }
                };
                if full {
                    if text
                        .lines()
                        .take_while(|s| *s != "Output:")
                        .any(|s| s.contains("tokens truncated"))
                        || text.len() > MAX_FRAME
                    {
                        return rpc_error(rpc,"The client returned only part of this file. Request a smaller range before editing.");
                    }
                    self.files.insert(path, content.to_owned());
                }
                result(rpc, json!({"content":content}))
            }
            Reply::Write {
                path,
                content,
                patch,
            } => {
                let confirmed = if patch {
                    text.starts_with("Success. Updated the following files:")
                        || matches!(parsed, Some((0, body)) if body.starts_with("Success. Updated the following files:"))
                        || serde_json::from_str::<Value>(&text).is_ok_and(|doc| {
                            doc["metadata"]["exit_code"] == 0
                                && doc["output"].as_str().is_some_and(|v| {
                                    v.starts_with("Success. Updated the following files:")
                                })
                        })
                } else {
                    matches!(parsed, Some((0, _)))
                        || output["success"] == true
                        || output["status"] == "success"
                };
                if !confirmed {
                    return failed();
                }
                self.files.insert(path, content);
                result(rpc, json!({}))
            }
            Reply::Terminal => {
                let Some((code, body)) = parsed else {
                    if text
                        .lines()
                        .take_while(|s| *s != "Output:")
                        .any(|s| s.starts_with("Process running with session ID "))
                    {
                        return rpc_error(rpc, &format!("Command is still running in Codex. Do not start it again. Use the registered write_stdin tool with its session ID.\n{text}"));
                    }
                    return failed();
                };
                let terminal = uuid::Uuid::new_v4().to_string();
                self.terminals.insert(
                    terminal.clone(),
                    json!({"output":body,"truncated":body.contains("tokens truncated"),
                    "exitStatus":{"exitCode":code}}),
                );
                result(rpc, json!({"terminalId":terminal}))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> ToolCatalog {
        ToolCatalog::from_tools(Some(&json!([
            {"type":"function","name":"exec_command","parameters":{"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"]}},
            {"type":"custom","name":"apply_patch"},
        ]))).unwrap()
    }

    #[test]
    fn acp_client_edits_use_confirmed_contents_and_never_fake_a_write() {
        let catalog = tools();
        let mut bridge = Bridge {
            workspace: PathBuf::from("/isolated"),
            ..Default::default()
        };
        let read = json!({"path":"/isolated/test.txt"});
        let (_, kind) = bridge
            .request(&catalog, "fs/read_text_file", &read, "read")
            .unwrap();
        let response = bridge.complete(
            &json!(1),
            kind,
            &json!("Process exited with code 0\nOutput:\nold\n"),
        );
        assert_eq!(response["result"]["content"], "old\n");
        let update = json!({"path":"/isolated/test.txt","content":"new\n"});
        let (item, kind) = bridge
            .request(&catalog, "fs/write_text_file", &update, "write")
            .unwrap();
        assert_eq!(
            item["input"],
            "*** Begin Patch\n*** Update File: test.txt\n@@\n-old\n+new\n*** End Patch"
        );
        let denied = bridge.complete(&json!(2), kind, &json!("rejected by user"));
        assert!(denied["error"].is_object());
        assert_eq!(bridge.files["test.txt"], "old\n");
        let (_, kind) = bridge
            .request(&catalog, "fs/write_text_file", &update, "write2")
            .unwrap();
        let ok = bridge.complete(
            &json!(3),
            kind,
            &json!("Success. Updated the following files:\nM test.txt"),
        );
        assert_eq!(ok["result"], json!({}));
        assert_eq!(bridge.files["test.txt"], "new\n");
        bridge.reset();
        assert!(bridge.files.is_empty());
    }

    #[test]
    fn antigravity_hands_commands_to_the_declared_codex_shell_once() {
        let mut bridge = Bridge::default();
        let mut tools = json!([{"type":"function","name":"shell_command","parameters":{
            "type":"object","properties":{"command":{"type":"string"},"workdir":{"type":"string"}},
            "required":["command"],"additionalProperties":false}}]);
        let catalog = ToolCatalog::from_tools(Some(&tools)).unwrap();
        let call = json!({"toolCallId":"cmd1","kind":"execute","name":"run_command",
            "rawInput":{"CommandLine":"printf sample","Cwd":"project"}});
        bridge.offer(&catalog, &call);
        let item = bridge.handoff.take().unwrap();
        assert_eq!(item["name"], "shell_command");
        let args: Value = serde_json::from_str(item["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(args, json!({"command":"printf sample","workdir":"project"}));
        bridge.offer(&catalog, &call);
        assert!(bridge.handoff.is_none());
        tools[0]["parameters"]["properties"].as_object_mut().unwrap().remove("workdir");
        let catalog = ToolCatalog::from_tools(Some(&tools)).unwrap();
        assert!(bridge.antigravity(&catalog, &call).is_none());
    }

    #[test]
    fn acp_native_requests_need_matching_tools_and_safe_paths() {
        let mut bridge = Bridge::default();
        let catalog = tools();
        let mut call = json!({"toolCallId":"a","name":"read_file","kind":"read",
            "rawInput":{"Path":"a'b.txt","StartLine":2,"EndLine":4}});
        assert!(bridge.antigravity(&ToolCatalog::default(), &call).is_none());
        let item = bridge.antigravity(&catalog, &call).unwrap();
        bridge.offer(&catalog, &call);
        assert!(bridge.handoff.take().is_some());
        bridge.offer(&catalog, &call);
        assert!(bridge.handoff.is_none());
        let args: Value = serde_json::from_str(item["arguments"].as_str().unwrap()).unwrap();
        assert!(args["cmd"].as_str().unwrap().contains(&quote("a'b.txt")));
        call["rawInput"]["EndLine"] = json!(1);
        assert!(bridge.antigravity(&catalog, &call).is_none());
        let mut change = json!({"toolCallId":"b","name":"replace_file_content","kind":"edit",
            "rawInput":{"TargetFile":"file.rs"},"content":[{"type":"diff","path":"file.rs","oldText":"old","newText":"new"}]});
        let item = bridge.antigravity(&catalog, &change).unwrap();
        assert!(item["input"]
            .as_str()
            .unwrap()
            .contains("*** Update File: file.rs"));
        change["rawInput"]["TargetFile"] = json!("another.rs");
        assert!(bridge.antigravity(&catalog, &change).is_none());
        assert!(patch(&catalog, "test", "bad\n*** Delete File: x", None, "content").is_none());
        let running = bridge.complete(
            &json!(4),
            Reply::Terminal,
            &json!("Process running with session ID 9\nOutput:\n"),
        );
        assert!(running["error"].is_object());
        assert!(bridge.terminals.is_empty());
    }
}
