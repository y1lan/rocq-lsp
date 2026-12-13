use serde::Deserialize;
use serde_json::Value;
use std::fmt::Write as _;

#[derive(Debug, Deserialize)]
pub struct VersionedTextDocument {
    pub uri: String,
    #[allow(dead_code)]
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Deserialize)]
pub struct Hyp {
    pub names: Vec<Value>,
    #[serde(default)]
    pub def: Option<Value>,
    pub ty: Value,
}

#[derive(Debug, Deserialize)]
pub struct GoalInfo {
    #[serde(default)]
    pub name: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct ReifiedGoal {
    #[serde(default)]
    pub info: Option<GoalInfo>,
    #[serde(default)]
    pub hyps: Vec<Hyp>,
    pub ty: Value,
}

#[derive(Debug, Deserialize)]
pub struct GoalConfig {
    #[serde(default)]
    pub goals: Vec<ReifiedGoal>,
    #[serde(default)]
    pub stack: Vec<(Vec<ReifiedGoal>, Vec<ReifiedGoal>)>,
    #[serde(default)]
    pub bullet: Option<Value>,
    #[serde(default)]
    pub shelf: Vec<ReifiedGoal>,
    #[serde(default)]
    pub given_up: Vec<ReifiedGoal>,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    #[serde(default)]
    pub level: i32,
    pub text: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalsAnswer {
    pub text_document: VersionedTextDocument,
    pub position: Position,
    #[serde(default)]
    pub goals: Option<GoalConfig>,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub error: Option<Value>,
}

/// Converts a `Str` (or fallback JSON) value returned by `coq-lsp` into plain text.
fn pp_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn short_filename(uri: &str) -> String {
    let stripped = uri.strip_prefix("file://").unwrap_or(uri);
    let name = stripped.rsplit('/').next().unwrap_or(stripped);
    percent_decode(name)
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn render_placeholder() -> String {
    "# Rocq Goals\n\n\
     _Open a `.v` file and move your cursor inside a proof to view live goals here._\n\n\
     Tip: Run **`markdown: open preview to the side`** on this file in Zed for a rendered split view.\n"
        .to_string()
}

fn render_goal_block(out: &mut String, goal: &ReifiedGoal, show_hyps: bool) {
    let _ = writeln!(out, "```rocq");
    if show_hyps {
        for hyp in &goal.hyps {
            let names: Vec<String> = hyp.names.iter().map(pp_to_string).collect();
            let names_joined = names.join(", ");
            let ty = pp_to_string(&hyp.ty);
            if let Some(def) = hyp.def.as_ref().map(pp_to_string).filter(|s| !s.is_empty()) {
                let _ = writeln!(out, "{names_joined} := {def} : {ty}");
            } else {
                let _ = writeln!(out, "{names_joined} : {ty}");
            }
        }
        let _ = writeln!(out, "============================");
    }
    let _ = writeln!(out, "{}", pp_to_string(&goal.ty).trim_end());
    let _ = writeln!(out, "```");
}

fn level_label(level: i32) -> &'static str {
    match level {
        1 => "Error",
        2 => "Warning",
        3 => "Notice",
        4 => "Info",
        5 => "Debug",
        _ => "Message",
    }
}

pub fn render_goals_markdown(answer: &GoalsAnswer) -> String {
    let mut out = String::new();
    let file = short_filename(&answer.text_document.uri);
    let line = answer.position.line + 1;
    let col = answer.position.character + 1;

    let _ = writeln!(out, "# Rocq Goals — `{file}:{line}:{col}`\n");

    if let Some(err) = answer
        .error
        .as_ref()
        .map(pp_to_string)
        .filter(|s| !s.trim().is_empty())
    {
        let _ = writeln!(out, "> **Error**\n>");
        for l in err.lines() {
            let _ = writeln!(out, "> {l}");
        }
        let _ = writeln!(out);
    }

    match &answer.goals {
        None => {
            let _ = writeln!(out, "_No active proof at this position._\n");
        }
        Some(cfg) => {
            let stacked_count: usize = cfg.stack.iter().map(|(l, r)| l.len() + r.len()).sum();

            if cfg.goals.is_empty() {
                if stacked_count > 0 {
                    let _ = writeln!(
                        out,
                        "**Subgoal finished!** ({stacked_count} unfocused goal{} remaining)\n",
                        if stacked_count == 1 { "" } else { "s" }
                    );
                } else if !cfg.shelf.is_empty() {
                    let _ = writeln!(
                        out,
                        "**No focused goals** ({} shelved goal{} remaining)\n",
                        cfg.shelf.len(),
                        if cfg.shelf.len() == 1 { "" } else { "s" }
                    );
                } else {
                    let _ = writeln!(out, "**No more goals.** Ready for `Qed.` / `Defined.`\n");
                }
            } else {
                let n = cfg.goals.len();
                let mut summary = format!("## {n} Goal{}", if n == 1 { "" } else { "s" });
                if let Some(bullet) = cfg
                    .bullet
                    .as_ref()
                    .map(pp_to_string)
                    .filter(|s| !s.trim().is_empty())
                {
                    let _ = write!(summary, " (bullet `{}`)", bullet.trim());
                }
                if stacked_count > 0 {
                    let _ = write!(summary, " · {stacked_count} unfocused");
                }
                let _ = writeln!(out, "{summary}\n");

                for (idx, goal) in cfg.goals.iter().enumerate() {
                    let goal_num = idx + 1;
                    let goal_name = goal
                        .info
                        .as_ref()
                        .and_then(|i| i.name.as_ref())
                        .map(pp_to_string)
                        .filter(|s| !s.trim().is_empty());

                    if n > 1 || goal_name.is_some() {
                        match goal_name {
                            Some(name) => {
                                let _ = writeln!(out, "### Goal {goal_num}/{n} (`{name}`)\n");
                            }
                            None => {
                                let _ = writeln!(out, "### Goal {goal_num}/{n}\n");
                            }
                        }
                    }

                    // Show full hypotheses for the focused first goal, concise conclusion for remaining goals
                    render_goal_block(&mut out, goal, idx == 0);
                    let _ = writeln!(out);
                }
            }

            if !cfg.shelf.is_empty() {
                let _ = writeln!(out, "### Shelved ({})\n", cfg.shelf.len());
                for goal in &cfg.shelf {
                    render_goal_block(&mut out, goal, false);
                    let _ = writeln!(out);
                }
            }

            if !cfg.given_up.is_empty() {
                let _ = writeln!(out, "### Given Up ({})\n", cfg.given_up.len());
                for goal in &cfg.given_up {
                    render_goal_block(&mut out, goal, false);
                    let _ = writeln!(out);
                }
            }
        }
    }

    if !answer.messages.is_empty() {
        let _ = writeln!(out, "## Messages\n");
        for msg in &answer.messages {
            let text = pp_to_string(&msg.text);
            if text.trim().is_empty() {
                continue;
            }
            let _ = writeln!(out, "**{}:**\n", level_label(msg.level));
            let _ = writeln!(out, "```rocq\n{}\n```\n", text.trim_end());
        }
    }

    out
}

/// Renders our generated goals Markdown with clean ANSI styling for a Zed terminal panel.
pub fn render_markdown_for_terminal(markdown: &str) -> String {
    const RESET: &str = "\x1b[0m";
    const BOLD_CYAN: &str = "\x1b[1;36m";
    const BOLD_YELLOW: &str = "\x1b[1;33m";
    const BOLD_RED: &str = "\x1b[1;31m";
    const RED: &str = "\x1b[31m";
    const BOLD_GREEN: &str = "\x1b[1;32m";
    const CYAN: &str = "\x1b[36m";
    const DIM: &str = "\x1b[2m";
    const BOLD: &str = "\x1b[1m";

    let mut out = String::with_capacity(markdown.len() + 128);
    let mut in_code = false;
    let mut after_turnstile = false;

    for line in markdown.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
            if in_code {
                after_turnstile = false;
            }
            continue;
        }

        if in_code {
            if line.starts_with("====") {
                after_turnstile = true;
                let _ = writeln!(out, "{DIM}{line}{RESET}");
            } else if after_turnstile {
                let _ = writeln!(out, "{BOLD_GREEN}{line}{RESET}");
            } else if let Some((lhs, rhs)) = line.split_once(" : ") {
                let _ = writeln!(out, "{CYAN}{lhs}{RESET} {DIM}:{RESET} {rhs}");
            } else {
                let _ = writeln!(out, "{line}");
            }
        } else if let Some(h1) = line.strip_prefix("# ") {
            let clean = h1.replace('`', "");
            let _ = writeln!(out, "{BOLD_CYAN}{clean}{RESET}");
        } else if let Some(h2) = line.strip_prefix("## ") {
            let clean = h2.replace('`', "");
            let _ = writeln!(out, "{BOLD_YELLOW}{clean}{RESET}");
        } else if let Some(h3) = line.strip_prefix("### ") {
            let clean = h3.replace('`', "");
            let _ = writeln!(out, "{BOLD}{clean}{RESET}");
        } else if let Some(quoted) = line.strip_prefix("> ") {
            if quoted.contains("**Error**") {
                let _ = writeln!(out, "{BOLD_RED}Error:{RESET}");
            } else {
                let _ = writeln!(out, "{RED}{quoted}{RESET}");
            }
        } else if line == ">" {
            continue;
        } else {
            let cleaned = line.replace("**", "").replace('`', "");
            if cleaned.starts_with('_') && cleaned.ends_with('_') && cleaned.len() > 2 {
                let _ = writeln!(out, "{DIM}{}{RESET}", &cleaned[1..cleaned.len() - 1]);
            } else {
                let _ = writeln!(out, "{cleaned}");
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_active_goal_with_hypotheses_and_messages() {
        let json = serde_json::json!({
            "textDocument": { "uri": "file:///workspace/Demo.v", "version": 2 },
            "position": { "line": 4, "character": 2 },
            "goals": {
                "goals": [
                    {
                        "info": { "name": null },
                        "hyps": [
                            { "names": ["n"], "def": null, "ty": "nat" },
                            { "names": ["IHn"], "def": null, "ty": "n + 0 = n" }
                        ],
                        "ty": "S n + 0 = S n"
                    },
                    {
                        "info": { "name": null },
                        "hyps": [],
                        "ty": "0 + 0 = 0"
                    }
                ],
                "stack": [[[], []]],
                "bullet": "-",
                "shelf": [],
                "given_up": []
            },
            "messages": [
                { "level": 3, "text": "nat : Set" }
            ],
            "error": null
        });

        let answer: GoalsAnswer = serde_json::from_value(json).unwrap();
        let md = render_goals_markdown(&answer);
        assert!(md.contains("# Rocq Goals — `Demo.v:5:3`"));
        assert!(md.contains("## 2 Goals (bullet `-`)"));
        assert!(md.contains("n : nat"));
        assert!(md.contains("IHn : n + 0 = n"));
        assert!(md.contains("============================"));
        assert!(md.contains("S n + 0 = S n"));
        assert!(md.contains("### Goal 2/2"));
        assert!(md.contains("0 + 0 = 0"));
        assert!(md.contains("## Messages"));
        assert!(md.contains("nat : Set"));
    }

    #[test]
    fn renders_no_more_goals_and_error() {
        let json = serde_json::json!({
            "textDocument": { "uri": "file:///workspace/Foo%20Bar.v", "version": 1 },
            "position": { "line": 0, "character": 0 },
            "goals": {
                "goals": [],
                "stack": [],
                "bullet": null,
                "shelf": [],
                "given_up": []
            },
            "messages": [],
            "error": "Unable to unify \"nat\" with \"bool\"."
        });

        let answer: GoalsAnswer = serde_json::from_value(json).unwrap();
        let md = render_goals_markdown(&answer);
        assert!(md.contains("`Foo Bar.v:1:1`"));
        assert!(md.contains("> **Error**"));
        assert!(md.contains("Unable to unify"));
        assert!(md.contains("**No more goals.**"));
    }

    #[test]
    fn renders_terminal_ansi_output_cleanly() {
        let md = "# Rocq Goals — `Demo.v:5:3`\n\n## 1 Goal\n\n```rocq\nn : nat\n============================\nn + 0 = n\n```\n";
        let term = render_markdown_for_terminal(md);
        assert!(term.contains("Rocq Goals"));
        assert!(term.contains("n + 0 = n"));
        assert!(!term.contains("```"));
    }
}
