use std::collections::HashMap;
use zed_extension_api::{
    self as zed,
    lsp::{Completion, Symbol, SymbolKind},
    serde_json::{self, Map, Value},
    settings::LspSettings,
    CodeLabel, CodeLabelSpan, LanguageServerId, Result, Worktree,
};

const LANGUAGE_SERVER_ID: &str = "rocq-lsp";
const LEGACY_LANGUAGE_SERVER_ID: &str = "coq-lsp";
const GOALS_PROXY_BINARY: &str = "rocq-lsp-zed-proxy";

struct RocqLspExtension;

impl RocqLspExtension {
    fn lsp_settings(language_server_id: &LanguageServerId, worktree: &Worktree) -> Option<LspSettings> {
        let primary = LspSettings::for_worktree(language_server_id.as_ref(), worktree).ok();
        let has_primary = primary.as_ref().is_some_and(|s| {
            s.binary.is_some() || s.initialization_options.is_some() || s.settings.is_some()
        });
        if has_primary {
            return primary;
        }

        if language_server_id.as_ref() != LEGACY_LANGUAGE_SERVER_ID {
            let legacy = LspSettings::for_worktree(LEGACY_LANGUAGE_SERVER_ID, worktree).ok();
            let has_legacy = legacy.as_ref().is_some_and(|s| {
                s.binary.is_some() || s.initialization_options.is_some() || s.settings.is_some()
            });
            if has_legacy {
                return legacy;
            }
        }

        primary
    }

    fn resolve_command(
        binary_settings: Option<&zed::settings::CommandSettings>,
        worktree: &Worktree,
    ) -> Result<(String, Vec<String>)> {
        let user_args = binary_settings
            .and_then(|b| b.arguments.clone())
            .unwrap_or_default();

        if let Some(path) = binary_settings.and_then(|b| b.path.clone()) {
            return Ok((path, user_args));
        }

        let server_path = worktree
            .which(LEGACY_LANGUAGE_SERVER_ID)
            .or_else(|| worktree.which(LANGUAGE_SERVER_ID))
            .ok_or_else(|| {
                "Could not find `coq-lsp` (or `rocq-lsp`) in PATH. \
                 Install it with `opam install coq-lsp`, ensure your shell initializes `opam env`, \
                 or set `lsp.rocq-lsp.binary.path` in Zed settings.json."
                    .to_string()
            })?;

        // If `rocq-lsp-zed-proxy` is installed, automatically wrap `coq-lsp` so Zed's
        // built-in Markdown Preview split pane stays synced with live proof goals.
        if let Some(proxy_path) = worktree.which(GOALS_PROXY_BINARY) {
            let mut args = vec!["--server".to_string(), server_path];
            args.extend(user_args);
            return Ok((proxy_path, args));
        }

        Ok((server_path, user_args))
    }

    fn default_server_config() -> Value {
        // Every key below matches `Fleche.Config.t` (strict Yojson deserialization).
        // Unlike the VS Code extension, Zed does not send custom `$/coq/viewport`
        // or `proof/goals` requests, so continuous checking (`check_only_on_request = false`)
        // and showing notices (`Check`, `About`, `Search`, `Print`, `Compute`) as
        // diagnostics are enabled by default.
        serde_json::json!({
            "client_version": "any",
            "eager_diagnostics": true,
            "show_coq_info_messages": false,
            "show_notices_as_diagnostics": true,
            "admit_on_bad_qed": true,
            "check_only_on_request": false,
            "pp_type": 0,
            "send_perf_data": false,
            "send_execinfo": false,
            "send_serverStatus": false
        })
    }

    fn build_server_config(
        init_options: Option<&Value>,
        workspace_settings: Option<&Value>,
    ) -> Value {
        let mut config = Self::default_server_config();
        if let Some(opts) = init_options {
            merge_json(&mut config, opts);
        }
        if let Some(settings) = workspace_settings {
            merge_json(&mut config, settings);
        }
        config
    }
}

fn merge_env(
    base_env: Vec<(String, String)>,
    overrides: Option<HashMap<String, String>>,
) -> Vec<(String, String)> {
    let Some(overrides) = overrides else {
        return base_env;
    };

    let mut env_map: HashMap<String, String> = base_env.into_iter().collect();
    for (k, v) in overrides {
        env_map.insert(k, v);
    }

    let mut env: Vec<(String, String)> = env_map.into_iter().collect();
    env.sort_by(|a, b| a.0.cmp(&b.0));
    env
}

fn merge_json(base: &mut Value, overlay: &Value) {
    match (base, overlay) {
        (Value::Object(base_map), Value::Object(overlay_map)) => {
            merge_json_object(base_map, overlay_map);
        }
        (base_slot, overlay_val) => {
            *base_slot = overlay_val.clone();
        }
    }
}

fn merge_json_object(base: &mut Map<String, Value>, overlay: &Map<String, Value>) {
    for (key, value) in overlay {
        match (base.get_mut(key), value) {
            (Some(Value::Object(base_child)), Value::Object(overlay_child)) => {
                merge_json_object(base_child, overlay_child);
            }
            _ => {
                base.insert(key.clone(), value.clone());
            }
        }
    }
}

fn format_completion_label(completion: &Completion) -> Option<CodeLabel> {
    let label = completion.label.as_str();
    if label.is_empty() {
        return None;
    }

    if let Some(detail) = completion.detail.as_deref().filter(|d| !d.is_empty()) {
        let code = format!("{label} {detail}");
        let label_len = label.len();
        return Some(CodeLabel {
            code,
            spans: vec![
                CodeLabelSpan::literal(label, Some("string.special".to_string())),
                CodeLabelSpan::literal(" ", None),
                CodeLabelSpan::literal(detail, Some("comment".to_string())),
            ],
            filter_range: (0..label_len).into(),
        });
    }

    let highlight = if label.starts_with('\\') {
        Some("string.special".to_string())
    } else {
        Some("variable".to_string())
    };

    Some(CodeLabel {
        code: label.to_string(),
        spans: vec![CodeLabelSpan::literal(label, highlight)],
        filter_range: (0..label.len()).into(),
    })
}

fn format_symbol_label(symbol: &Symbol) -> Option<CodeLabel> {
    let name = symbol.name.as_str();
    if name.is_empty() {
        return None;
    }

    let highlight = match symbol.kind {
        SymbolKind::Function | SymbolKind::Method => Some("function".to_string()),
        SymbolKind::Struct | SymbolKind::Enum | SymbolKind::TypeParameter | SymbolKind::Interface => {
            Some("type".to_string())
        }
        SymbolKind::Module | SymbolKind::Namespace | SymbolKind::Package => {
            Some("title".to_string())
        }
        SymbolKind::Constructor | SymbolKind::EnumMember => Some("constructor".to_string()),
        SymbolKind::Constant => Some("constant".to_string()),
        SymbolKind::Variable | SymbolKind::Field | SymbolKind::Property => {
            Some("variable".to_string())
        }
        _ => None,
    };

    Some(CodeLabel {
        code: name.to_string(),
        spans: vec![CodeLabelSpan::literal(name, highlight)],
        filter_range: (0..name.len()).into(),
    })
}

impl zed::Extension for RocqLspExtension {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<zed::Command> {
        let lsp_settings = Self::lsp_settings(language_server_id, worktree);
        let binary_settings = lsp_settings.as_ref().and_then(|s| s.binary.as_ref());

        let (command, args) = Self::resolve_command(binary_settings, worktree)?;
        let env = merge_env(
            worktree.shell_env(),
            binary_settings.and_then(|b| b.env.clone()),
        );

        Ok(zed::Command { command, args, env })
    }

    fn language_server_initialization_options(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<Value>> {
        let lsp_settings = Self::lsp_settings(language_server_id, worktree);
        let init_options = lsp_settings
            .as_ref()
            .and_then(|s| s.initialization_options.as_ref());
        let workspace_settings = lsp_settings.as_ref().and_then(|s| s.settings.as_ref());

        Ok(Some(Self::build_server_config(
            init_options,
            workspace_settings,
        )))
    }

    fn language_server_workspace_configuration(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<Value>> {
        let lsp_settings = Self::lsp_settings(language_server_id, worktree);
        let init_options = lsp_settings
            .as_ref()
            .and_then(|s| s.initialization_options.as_ref());
        let workspace_settings = lsp_settings.as_ref().and_then(|s| s.settings.as_ref());

        Ok(Some(Self::build_server_config(
            init_options,
            workspace_settings,
        )))
    }

    fn label_for_completion(
        &self,
        _language_server_id: &LanguageServerId,
        completion: Completion,
    ) -> Option<CodeLabel> {
        format_completion_label(&completion)
    }

    fn label_for_symbol(
        &self,
        _language_server_id: &LanguageServerId,
        symbol: Symbol,
    ) -> Option<CodeLabel> {
        format_symbol_label(&symbol)
    }
}

zed::register_extension!(RocqLspExtension);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_enable_continuous_checking_and_notices() {
        let cfg = RocqLspExtension::default_server_config();
        assert_eq!(cfg["client_version"], "any");
        assert_eq!(cfg["check_only_on_request"], false);
        assert_eq!(cfg["show_notices_as_diagnostics"], true);
        assert_eq!(cfg["pp_type"], 0);
        assert_eq!(cfg["send_perf_data"], false);
        assert_eq!(cfg["send_serverStatus"], false);
    }

    #[test]
    fn user_settings_override_and_deep_merge_defaults() {
        let init = serde_json::json!({
            "show_stats_on_hover": true,
            "completion": {
                "unicode": {
                    "enabled": "extended"
                }
            }
        });
        let ws = serde_json::json!({
            "show_notices_as_diagnostics": false,
            "completion": {
                "unicode": {
                    "commit_chars": [" "]
                }
            }
        });

        let merged = RocqLspExtension::build_server_config(Some(&init), Some(&ws));
        assert_eq!(merged["client_version"], "any");
        assert_eq!(merged["show_stats_on_hover"], true);
        assert_eq!(merged["show_notices_as_diagnostics"], false);
        assert_eq!(merged["completion"]["unicode"]["enabled"], "extended");
        assert_eq!(
            merged["completion"]["unicode"]["commit_chars"],
            serde_json::json!([" "])
        );
    }

    #[test]
    fn env_merge_overrides_existing_keys() {
        let base = vec![
            ("PATH".to_string(), "/usr/bin".to_string()),
            ("COQPATH".to_string(), "/old".to_string()),
        ];
        let mut overrides = HashMap::new();
        overrides.insert("COQPATH".to_string(), "/new".to_string());
        overrides.insert("OCAMLRUNPARAM".to_string(), "b".to_string());

        let merged = merge_env(base, Some(overrides));
        assert_eq!(
            merged,
            vec![
                ("COQPATH".to_string(), "/new".to_string()),
                ("OCAMLRUNPARAM".to_string(), "b".to_string()),
                ("PATH".to_string(), "/usr/bin".to_string()),
            ]
        );
    }
}
