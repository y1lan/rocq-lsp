mod goals;
mod lsp;

use goals::{percent_decode, render_goals_markdown, render_placeholder, GoalsAnswer};
use lsp::{read_message, write_message};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use std::time::Duration;

const INTERNAL_ID_BASE: i64 = 1_000_000_000;

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn zed_goals_cache_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CACHE_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("zed").join("rocq-goals");
        }
    }
    if let Ok(home) = env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home)
                .join(".cache")
                .join("zed")
                .join("rocq-goals");
        }
    }
    env::temp_dir().join("zed-rocq-goals")
}

fn default_goals_path_for_workspace(workspace_root: &Path) -> PathBuf {
    let canonical = fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
    let key = canonical.to_string_lossy();
    let hash = fnv1a_64(key.as_bytes());
    let name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| {
            s.chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "workspace".to_string());
    zed_goals_cache_dir().join(format!("{name}-{hash:08x}.md"))
}

fn run_watch(path: PathBuf) -> ! {
    let mut last_content: Option<String> = None;
    let mut stdout = io::stdout();

    loop {
        let content = fs::read_to_string(&path).unwrap_or_else(|_| {
            format!(
                "# Rocq Goals\n\n_Waiting for `{}` — open a `.v` file and move your cursor inside a proof._\n",
                path.display()
            )
        });

        if last_content.as_deref() != Some(content.as_str()) {
            let rendered = goals::render_markdown_for_terminal(&content);
            // Clear screen + move cursor to top-left without flicker
            let _ = write!(stdout, "\x1b[2J\x1b[H{rendered}");
            let _ = stdout.flush();
            last_content = Some(content);
        }

        thread::sleep(Duration::from_millis(60));
    }
}

#[derive(Debug, Clone)]
struct CliConfig {
    server_cmd: String,
    server_args: Vec<String>,
    goals_file_override: Option<PathBuf>,
    compact: bool,
}

impl CliConfig {
    fn from_args<I: IntoIterator<Item = String>>(args: I) -> Self {
        let mut server_cmd = env::var("ROCQ_LSP_SERVER").unwrap_or_else(|_| "coq-lsp".to_string());
        let mut goals_file_override = env::var("ROCQ_LSP_GOALS_FILE").ok().map(PathBuf::from);
        let mut compact = true;
        let mut server_args = Vec::new();

        let mut iter = args.into_iter().skip(1);
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--server" => {
                    if let Some(v) = iter.next() {
                        server_cmd = v;
                    }
                }
                "--goals-file" => {
                    if let Some(v) = iter.next() {
                        goals_file_override = Some(PathBuf::from(v));
                    }
                }
                "--no-compact" => {
                    compact = false;
                }
                "--" => {
                    server_args.extend(iter);
                    break;
                }
                _ => {
                    server_args.push(arg);
                }
            }
        }

        Self {
            server_cmd,
            server_args,
            goals_file_override,
            compact,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GoalQueryKey {
    uri: String,
    version: Option<i64>,
    line: u32,
    character: u32,
}

struct ProxyState {
    initialize_id: Option<Value>,
    goals_file: PathBuf,
    goals_file_locked: bool,
    doc_versions: HashMap<String, i64>,
    last_positions: HashMap<String, (u32, u32)>,
    last_query: Option<GoalQueryKey>,
    next_internal_id: i64,
    active_goals_id: Option<i64>,
    pending_internal_ids: HashSet<i64>,
    last_written_markdown: Option<String>,
    compact: bool,
}

impl ProxyState {
    fn new(goals_file_override: Option<PathBuf>, compact: bool) -> Self {
        let (goals_file, goals_file_locked) = match goals_file_override {
            Some(path) => (path, true),
            None => {
                let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                (default_goals_path_for_workspace(&cwd), false)
            }
        };
        Self {
            initialize_id: None,
            goals_file,
            goals_file_locked,
            doc_versions: HashMap::new(),
            last_positions: HashMap::new(),
            last_query: None,
            next_internal_id: INTERNAL_ID_BASE,
            active_goals_id: None,
            pending_internal_ids: HashSet::new(),
            last_written_markdown: None,
            compact,
        }
    }

    fn set_workspace_root_if_unlocked(&mut self, root: PathBuf) {
        if !self.goals_file_locked {
            self.goals_file = default_goals_path_for_workspace(&root);
        }
    }

    fn write_markdown(&mut self, content: &str) {
        if self.last_written_markdown.as_deref() == Some(content) {
            return;
        }
        if let Some(parent) = self.goals_file.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        if let Err(err) = fs::write(&self.goals_file, content) {
            eprintln!(
                "[rocq-lsp-zed-proxy] failed to write {}: {err}",
                self.goals_file.display()
            );
            return;
        }
        self.last_written_markdown = Some(content.to_string());
    }
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let stripped = uri.strip_prefix("file://")?;
    let decoded = percent_decode(stripped);
    Some(PathBuf::from(decoded))
}

fn extract_workspace_root(params: &Value) -> Option<PathBuf> {
    if let Some(folders) = params.get("workspaceFolders").and_then(Value::as_array) {
        for folder in folders {
            if let Some(uri) = folder.get("uri").and_then(Value::as_str) {
                if let Some(path) = uri_to_path(uri) {
                    return Some(path);
                }
            }
        }
    }
    if let Some(uri) = params.get("rootUri").and_then(Value::as_str) {
        if let Some(path) = uri_to_path(uri) {
            return Some(path);
        }
    }
    if let Some(root_path) = params.get("rootPath").and_then(Value::as_str) {
        return Some(PathBuf::from(root_path));
    }
    None
}

fn inject_document_highlight_capability(msg: &mut Value) {
    if let Some(caps) = msg
        .get_mut("result")
        .and_then(|r| r.get_mut("capabilities"))
        .and_then(Value::as_object_mut)
    {
        caps.entry("documentHighlightProvider".to_string())
            .or_insert(Value::Bool(true));
    }
}

fn send_goals_request<W: Write>(
    state: &Arc<Mutex<ProxyState>>,
    server_writer: &Arc<Mutex<W>>,
    uri: String,
    line: u32,
    character: u32,
) -> io::Result<()> {
    let (cancel_id, req_id, request) = {
        let mut st = state.lock().unwrap();
        let version = st.doc_versions.get(&uri).copied();
        st.last_positions.insert(uri.clone(), (line, character));

        let key = GoalQueryKey {
            uri: uri.clone(),
            version,
            line,
            character,
        };
        if st.last_query.as_ref() == Some(&key) {
            return Ok(());
        }
        st.last_query = Some(key);

        let cancel_id = st.active_goals_id.take();
        let req_id = st.next_internal_id;
        st.next_internal_id += 1;
        st.active_goals_id = Some(req_id);
        st.pending_internal_ids.insert(req_id);

        let mut text_doc = json!({ "uri": uri });
        if let Some(v) = version {
            text_doc["version"] = json!(v);
        }

        let request = json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": "proof/goals",
            "params": {
                "textDocument": text_doc,
                "position": {
                    "line": line,
                    "character": character
                },
                "pp_format": "Str",
                "compact": st.compact
            }
        });
        (cancel_id, req_id, request)
    };

    let mut sw = server_writer.lock().unwrap();
    if let Some(old_id) = cancel_id {
        let cancel_notif = json!({
            "jsonrpc": "2.0",
            "method": "$/cancelRequest",
            "params": { "id": old_id }
        });
        let _ = write_message(&mut *sw, &cancel_notif);
    }
    let _ = req_id;
    write_message(&mut *sw, &request)
}

fn handle_client_message<W1: Write, W2: Write>(
    msg: Value,
    state: &Arc<Mutex<ProxyState>>,
    server_writer: &Arc<Mutex<W1>>,
    client_writer: &Arc<Mutex<W2>>,
) -> io::Result<()> {
    let method = msg.get("method").and_then(Value::as_str).map(str::to_string);

    match method.as_deref() {
        Some("initialize") => {
            {
                let mut st = state.lock().unwrap();
                st.initialize_id = msg.get("id").cloned();
                if let Some(params) = msg.get("params") {
                    if let Some(root) = extract_workspace_root(params) {
                        st.set_workspace_root_if_unlocked(root);
                    }
                }
                let placeholder = render_placeholder();
                st.write_markdown(&placeholder);
            }
            let mut sw = server_writer.lock().unwrap();
            write_message(&mut *sw, &msg)?;
        }
        Some("textDocument/didOpen") => {
            if let Some(td) = msg.get("params").and_then(|p| p.get("textDocument")) {
                if let (Some(uri), Some(version)) = (
                    td.get("uri").and_then(Value::as_str),
                    td.get("version").and_then(Value::as_i64),
                ) {
                    let mut st = state.lock().unwrap();
                    st.doc_versions.insert(uri.to_string(), version);
                }
            }
            let mut sw = server_writer.lock().unwrap();
            write_message(&mut *sw, &msg)?;
        }
        Some("textDocument/didChange") => {
            let recheck = {
                let mut st = state.lock().unwrap();
                let td = msg.get("params").and_then(|p| p.get("textDocument"));
                if let Some(uri) = td.and_then(|t| t.get("uri")).and_then(Value::as_str) {
                    if let Some(version) = td.and_then(|t| t.get("version")).and_then(Value::as_i64)
                    {
                        st.doc_versions.insert(uri.to_string(), version);
                    }
                    st.last_positions
                        .get(uri)
                        .copied()
                        .map(|(line, ch)| (uri.to_string(), line, ch))
                } else {
                    None
                }
            };
            {
                let mut sw = server_writer.lock().unwrap();
                write_message(&mut *sw, &msg)?;
            }
            if let Some((uri, line, ch)) = recheck {
                let _ = send_goals_request(state, server_writer, uri, line, ch);
            }
        }
        Some("textDocument/didClose") => {
            if let Some(uri) = msg
                .get("params")
                .and_then(|p| p.get("textDocument"))
                .and_then(|t| t.get("uri"))
                .and_then(Value::as_str)
            {
                let mut st = state.lock().unwrap();
                st.doc_versions.remove(uri);
                st.last_positions.remove(uri);
            }
            let mut sw = server_writer.lock().unwrap();
            write_message(&mut *sw, &msg)?;
        }
        Some("textDocument/documentHighlight") => {
            // coq-lsp does not implement documentHighlight; reply immediately with null
            // and use the cursor coordinates to update the live proof goals panel.
            if let Some(id) = msg.get("id") {
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": Value::Null
                });
                let mut cw = client_writer.lock().unwrap();
                write_message(&mut *cw, &reply)?;
            }
            if let Some((uri, line, ch)) = extract_text_doc_position(&msg) {
                let _ = send_goals_request(state, server_writer, uri, line, ch);
            }
        }
        Some("textDocument/codeAction") => {
            let pos = extract_code_action_position(&msg);
            {
                let mut sw = server_writer.lock().unwrap();
                write_message(&mut *sw, &msg)?;
            }
            if let Some((uri, line, ch)) = pos {
                let _ = send_goals_request(state, server_writer, uri, line, ch);
            }
        }
        Some("textDocument/hover") => {
            let pos = extract_text_doc_position(&msg);
            {
                let mut sw = server_writer.lock().unwrap();
                write_message(&mut *sw, &msg)?;
            }
            if let Some((uri, line, ch)) = pos {
                let _ = send_goals_request(state, server_writer, uri, line, ch);
            }
        }
        _ => {
            let mut sw = server_writer.lock().unwrap();
            write_message(&mut *sw, &msg)?;
        }
    }

    Ok(())
}

fn extract_text_doc_position(msg: &Value) -> Option<(String, u32, u32)> {
    let params = msg.get("params")?;
    let uri = params
        .get("textDocument")?
        .get("uri")?
        .as_str()?
        .to_string();
    let pos = params.get("position")?;
    let line = pos.get("line")?.as_u64()? as u32;
    let character = pos.get("character")?.as_u64()? as u32;
    Some((uri, line, character))
}

fn extract_code_action_position(msg: &Value) -> Option<(String, u32, u32)> {
    let params = msg.get("params")?;
    let uri = params
        .get("textDocument")?
        .get("uri")?
        .as_str()?
        .to_string();
    let start = params.get("range")?.get("start")?;
    let line = start.get("line")?.as_u64()? as u32;
    let character = start.get("character")?.as_u64()? as u32;
    Some((uri, line, character))
}

fn handle_server_message<W: Write>(
    mut msg: Value,
    state: &Arc<Mutex<ProxyState>>,
    client_writer: &Arc<Mutex<W>>,
) -> io::Result<()> {
    // Drop coq-lsp custom notifications (`$/coq/*`) that Zed does not handle so Zed.log stays clean.
    if msg
        .get("method")
        .and_then(Value::as_str)
        .is_some_and(|m| m.starts_with("$/coq/"))
    {
        return Ok(());
    }

    // Check if this is an internal `proof/goals` response.
    if let Some(id_num) = msg.get("id").and_then(Value::as_i64) {
        let mut st = state.lock().unwrap();
        if st.pending_internal_ids.remove(&id_num) {
            let is_latest = st.active_goals_id == Some(id_num);
            if is_latest {
                st.active_goals_id = None;
                if let Some(result) = msg.get("result") {
                    match serde_json::from_value::<GoalsAnswer>(result.clone()) {
                        Ok(answer) => {
                            let md = render_goals_markdown(&answer);
                            st.write_markdown(&md);
                        }
                        Err(err) => {
                            eprintln!(
                                "[rocq-lsp-zed-proxy] failed to parse proof/goals response: {err}"
                            );
                        }
                    }
                }
            }
            return Ok(());
        }
    }

    // Inject `documentHighlightProvider: true` into the `initialize` response.
    {
        let mut st = state.lock().unwrap();
        if st.initialize_id.is_some() && msg.get("id") == st.initialize_id.as_ref() {
            inject_document_highlight_capability(&mut msg);
            st.initialize_id = None;
        }
    }

    let mut cw = client_writer.lock().unwrap();
    write_message(&mut *cw, &msg)
}

fn resolve_server_command(configured: &str) -> String {
    if Path::new(configured).components().count() > 1 {
        return configured.to_string();
    }
    configured.to_string()
}

fn main() {
    let raw_args: Vec<String> = env::args().collect();
    if matches!(raw_args.get(1).map(String::as_str), Some("watch" | "--watch")) {
        let path = match raw_args.get(2) {
            Some(arg) => {
                let p = PathBuf::from(arg);
                if p.is_dir() {
                    default_goals_path_for_workspace(&p)
                } else {
                    p
                }
            }
            None => env::var("ROCQ_LSP_GOALS_FILE")
                .ok()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                    default_goals_path_for_workspace(&cwd)
                }),
        };
        run_watch(path);
    }

    let config = CliConfig::from_args(raw_args);
    let server_cmd = resolve_server_command(&config.server_cmd);

    let mut child = Command::new(&server_cmd)
        .args(&config.server_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap_or_else(|err| {
            eprintln!("[rocq-lsp-zed-proxy] failed to start `{server_cmd}`: {err}");
            std::process::exit(1);
        });

    let child_stdin = child.stdin.take().expect("child stdin piped");
    let child_stdout = child.stdout.take().expect("child stdout piped");

    let state = Arc::new(Mutex::new(ProxyState::new(
        config.goals_file_override,
        config.compact,
    )));
    let server_writer = Arc::new(Mutex::new(BufWriter::new(child_stdin)));
    let client_writer = Arc::new(Mutex::new(BufWriter::new(io::stdout())));

    let state_s2c = Arc::clone(&state);
    let client_writer_s2c = Arc::clone(&client_writer);
    let s2c_handle = thread::spawn(move || {
        let mut reader = BufReader::new(child_stdout);
        loop {
            match read_message(&mut reader) {
                Ok(Some(msg)) => {
                    if let Err(err) = handle_server_message(msg, &state_s2c, &client_writer_s2c) {
                        eprintln!("[rocq-lsp-zed-proxy] error forwarding server message: {err}");
                        break;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    eprintln!("[rocq-lsp-zed-proxy] error reading from server: {err}");
                    break;
                }
            }
        }
    });

    {
        let mut client_reader = BufReader::new(io::stdin());
        loop {
            match read_message(&mut client_reader) {
                Ok(Some(msg)) => {
                    let is_exit = msg.get("method").and_then(Value::as_str) == Some("exit");
                    if let Err(err) =
                        handle_client_message(msg, &state, &server_writer, &client_writer)
                    {
                        eprintln!("[rocq-lsp-zed-proxy] error handling client message: {err}");
                        break;
                    }
                    if is_exit {
                        break;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    eprintln!("[rocq-lsp-zed-proxy] error reading from client: {err}");
                    break;
                }
            }
        }
    }

    drop(server_writer);
    let _ = s2c_handle.join();
    let status = child.wait().ok().and_then(|s| s.code()).unwrap_or(0);
    std::process::exit(status);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn proxy_injects_highlight_capability_and_writes_goals_markdown() {
        let tmp_dir = env::temp_dir().join(format!(
            "rocq_lsp_zed_proxy_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let goals_path = tmp_dir.join(".rocq-goals.md");

        let state = Arc::new(Mutex::new(ProxyState::new(Some(goals_path.clone()), true)));
        let to_server = Arc::new(Mutex::new(Vec::<u8>::new()));
        let to_client = Arc::new(Mutex::new(Vec::<u8>::new()));

        // 1. Client sends initialize
        handle_client_message(
            json!({
                "jsonrpc": "2.0",
                "id": 0,
                "method": "initialize",
                "params": { "rootUri": format!("file://{}", tmp_dir.display()) }
            }),
            &state,
            &to_server,
            &to_client,
        )
        .unwrap();
        assert!(goals_path.exists());
        assert!(fs::read_to_string(&goals_path)
            .unwrap()
            .contains("# Rocq Goals"));

        // 2. Server responds to initialize -> proxy injects documentHighlightProvider
        handle_server_message(
            json!({
                "jsonrpc": "2.0",
                "id": 0,
                "result": {
                    "capabilities": {
                        "hoverProvider": true
                    }
                }
            }),
            &state,
            &to_client,
        )
        .unwrap();

        let mut client_cur = Cursor::new(to_client.lock().unwrap().clone());
        let init_resp = read_message(&mut client_cur).unwrap().unwrap();
        assert_eq!(
            init_resp["result"]["capabilities"]["documentHighlightProvider"],
            Value::Bool(true)
        );
        to_client.lock().unwrap().clear();
        to_server.lock().unwrap().clear();

        // 3. Client opens file & moves cursor (documentHighlight)
        handle_client_message(
            json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {
                    "textDocument": {
                        "uri": "file:///workspace/Demo.v",
                        "languageId": "rocq",
                        "version": 1,
                        "text": "Theorem t : True. Proof. exact I. Qed."
                    }
                }
            }),
            &state,
            &to_server,
            &to_client,
        )
        .unwrap();

        handle_client_message(
            json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "textDocument/documentHighlight",
                "params": {
                    "textDocument": { "uri": "file:///workspace/Demo.v" },
                    "position": { "line": 0, "character": 25 }
                }
            }),
            &state,
            &to_server,
            &to_client,
        )
        .unwrap();

        // Verify Zed immediately received null reply for documentHighlight
        let mut client_cur = Cursor::new(to_client.lock().unwrap().clone());
        let hl_resp = read_message(&mut client_cur).unwrap().unwrap();
        assert_eq!(hl_resp["id"], 7);
        assert_eq!(hl_resp["result"], Value::Null);
        to_client.lock().unwrap().clear();

        // Verify server received didOpen followed by proof/goals
        let mut server_cur = Cursor::new(to_server.lock().unwrap().clone());
        let msg1 = read_message(&mut server_cur).unwrap().unwrap();
        assert_eq!(msg1["method"], "textDocument/didOpen");
        let msg2 = read_message(&mut server_cur).unwrap().unwrap();
        assert_eq!(msg2["method"], "proof/goals");
        let goals_req_id = msg2["id"].as_i64().unwrap();
        assert_eq!(msg2["params"]["textDocument"]["version"], 1);
        assert_eq!(msg2["params"]["pp_format"], "Str");

        // 4. Server responds to proof/goals -> proxy writes Markdown and does NOT leak to Zed
        handle_server_message(
            json!({
                "jsonrpc": "2.0",
                "id": goals_req_id,
                "result": {
                    "textDocument": { "uri": "file:///workspace/Demo.v", "version": 1 },
                    "position": { "line": 0, "character": 25 },
                    "goals": {
                        "goals": [
                            {
                                "info": { "name": null },
                                "hyps": [],
                                "ty": "True"
                            }
                        ],
                        "stack": [],
                        "bullet": null,
                        "shelf": [],
                        "given_up": []
                    },
                    "messages": [],
                    "error": null
                }
            }),
            &state,
            &to_client,
        )
        .unwrap();

        assert!(to_client.lock().unwrap().is_empty());
        let md = fs::read_to_string(&goals_path).unwrap();
        assert!(md.contains("# Rocq Goals — `Demo.v:1:26`"));
        assert!(md.contains("True"));

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn default_goals_path_lives_in_zed_cache_outside_workspace() {
        let ws = Path::new("/tmp/my-rocq-project");
        let p1 = default_goals_path_for_workspace(ws);
        let p2 = default_goals_path_for_workspace(ws);
        assert_eq!(p1, p2);
        assert!(!p1.starts_with(ws));
        assert!(p1.to_string_lossy().contains("rocq-goals"));
        assert!(p1.file_name().unwrap().to_string_lossy().starts_with("my-rocq-project-"));
    }
}
