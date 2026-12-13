> [!NOTE]
> This project is AI-generated to migrate `rocq-lsp` into a Zed editor plugin.

# Rocq LSP for Zed

A [Zed](https://zed.dev/) editor extension providing [Rocq](https://rocq-prover.org/) (formerly Coq) language support powered by [`rocq-lsp` / `coq-lsp`](https://github.com/ejgallego/rocq-lsp) and [`tree-sitter-rocq`](https://github.com/aruzdh/tree-sitter-rocq).

## Features

- **Tree-sitter language support** for `.v` files:
  - Syntax highlighting (`highlights.scm`)
  - Document outline (`outline.scm`)
  - Bracket matching & rainbow brackets (`brackets.scm`)
  - Auto-indentation (`indents.scm`)
  - Block comments `(* ... *)` and Vim text objects (`textobjects.scm`)
- **Language Server Protocol (`coq-lsp`) integration**:
  - Continuous incremental proof checking & inline diagnostics
  - `Check`, `About`, `Search`, `Print`, and `Compute` notices shown as inline info diagnostics by default
  - Hover for identifier types (and optional sentence timing/memory stats, universe diffs, etc.)
  - Go to Definition (`textDocument/definition`)
  - Document Symbols (`textDocument/documentSymbol`)
  - Server-side LaTeX-style Unicode completions (`\` trigger character) and document identifier completions
  - Workspace folder / `_RocqProject` / `_CoqProject` support

- **Interactive Proof Goals Split View (`rocq-lsp-zed-proxy`)**:
  - Optional companion LSP proxy in [`./goals-proxy`](./goals-proxy) that tracks cursor movement via standard LSP requests (`textDocument/codeAction`, `textDocument/documentHighlight`, `textDocument/hover`, `textDocument/didChange`), queries `coq-lsp`'s `proof/goals`, and writes live Markdown to Zed's cache directory (`~/.cache/zed/rocq-goals/<workspace>-<hash>.md`, keeping your project tree clean) for Zed's terminal panel (`rocq-lsp-zed-proxy watch`) or built-in **Markdown Preview to the side**.

> **Note:** Without `rocq-lsp-zed-proxy`, Zed's extension API only supports standard LSP capabilities, so this extension defaults to continuous checking (`check_only_on_request = false`) and enables `show_notices_as_diagnostics = true`.

## Installation

### 1. Install the `coq-lsp` language server

Install `coq-lsp` via opam (or Nix):

```bash
opam install coq-lsp
```

Make sure `coq-lsp` is on your shell `PATH` (for example, `eval $(opam env)` in your shell profile), or configure its explicit path in Zed's `settings.json` below.

### 2. Install as a Dev Extension in Zed

Ensure Rust is installed via `rustup` (with the `wasm32-wasip2` target: `rustup target add wasm32-wasip2`), then:

1. Open Zed and open the Command Palette (`Ctrl+Shift+P` / `Cmd+Shift+P`).
2. Run **`zed: install dev extension`**.
3. Select this directory (`editor/zed`).

### 3. Enable Live Proof Goals Panel (Terminal or Markdown Split View)

Install the companion proxy binary into your `PATH`:

```bash
cargo install --path editor/zed/goals-proxy
```

The Zed extension automatically detects `rocq-lsp-zed-proxy` on `PATH` and wraps `coq-lsp` transparently (no `settings.json` changes needed). When you open a `.v` file, the proxy writes live goals to `~/.cache/zed/rocq-goals/<workspace>-<hash>.md` (never polluting your repository) and updates it as your cursor moves.

#### Option A: One-Key Live Terminal Goals Panel (`Alt+Enter`, recommended)

Add a task to `~/.config/zed/tasks.json` (or project `.zed/tasks.json` for SSH remote):

```json
[
  {
    "label": "Rocq Goals",
    "command": "rocq-lsp-zed-proxy",
    "args": ["watch"],
    "cwd": "$ZED_WORKTREE_ROOT",
    "use_new_terminal": false,
    "allow_concurrent_runs": false,
    "reveal": "no_focus",
    "reveal_target": "dock",
    "hide": "never",
    "show_summary": false,
    "show_command": false
  }
]
```

And bind `Alt+Enter` in `~/.config/zed/keymap.json`:

```json
[
  {
    "context": "Editor && !menu",
    "bindings": {
      "alt-enter": ["task::Spawn", { "task_name": "Rocq Goals" }]
    }
  }
]
```

Press **`Alt+Enter`** in any `.v` file to open the colorized live Goals panel without stealing cursor focus from your proof (set `"reveal_target": "center"` if you prefer it in an editor split instead of the terminal dock).

#### Option B: Built-in Markdown Preview Split View

1. Open `~/.cache/zed/rocq-goals/<workspace>-<hash>.md` in Zed and press **`Ctrl+K V`** (`markdown: open preview to the side`).
2. Close the raw `.md` tab if you only want the rendered split pane next to your `.v` buffer.

> **Tip:** You can also customize the output path via `ROCQ_LSP_GOALS_FILE` or `--goals-file <path>` in `lsp.rocq-lsp.binary.arguments`.

To verify both the WASM extension and the proxy build and pass tests:

```bash
cd editor/zed
cargo test --lib
cargo build --target wasm32-wasip2 --release

cd goals-proxy
cargo test
cargo build --release
```

## Configuration (`settings.json`)

See Zed's [Configuring Languages](https://zed.dev/docs/configuring-languages) documentation for general language and LSP settings.

### Custom server binary path, arguments, and options

Open Zed settings (`Ctrl+,` / `Cmd+,`) and configure `lsp.rocq-lsp`:

```json
{
  "lsp": {
    "rocq-lsp": {
      "binary": {
        "path": "/home/user/.opam/default/bin/coq-lsp",
        "arguments": [],
        "env": {}
      },
      "initialization_options": {
        "eager_diagnostics": true,
        "show_notices_as_diagnostics": true,
        "show_coq_info_messages": false,
        "show_stats_on_hover": false,
        "show_universes_on_hover": false,
        "admit_on_bad_qed": true,
        "max_errors": 150,
        "completion": {
          "unicode": {
            "enabled": "normal"
          }
        }
      }
    }
  }
}
```

Every field in `initialization_options` (or `settings`) maps directly to `Fleche.Config.t` in `rocq-lsp`.

### File associations (`.v` conflicts & literate `.mv` / `.lv` / `.v.tex`)

If another extension (such as Verilog or V) also claims `.v`, pin `.v` to Rocq in your user or project `.zed/settings.json`:

```json
{
  "file_types": {
    "Rocq": ["v"]
  }
}
```

To enable `rocq-lsp` on literate Markdown (`.mv`) or LaTeX (`.lv`, `.v.tex`) files:

```json
{
  "file_types": {
    "Markdown": ["mv"],
    "LaTeX": ["lv", "v.tex"]
  },
  "languages": {
    "Markdown": {
      "language_servers": ["rocq-lsp", "..."]
    },
    "LaTeX": {
      "language_servers": ["rocq-lsp", "..."]
    }
  }
}
```

### Ignoring Rocq build artifacts

To hide compiled Rocq artifacts from Zed's project panel and search:

```json
{
  "file_scan_exclusions": [
    "**/.git",
    "**/*.vo",
    "**/*.vok",
    "**/*.vos",
    "**/*.glob",
    "**/*.aux"
  ]
}
```

## Troubleshooting

- Open Zed's log via Command Palette -> **`zed: open log`**, or launch Zed from a terminal with `zed --foreground`.
- If Zed reports `Could not find coq-lsp in PATH`, either add `eval $(opam env)` to your login shell configuration or set `lsp.rocq-lsp.binary.path` to the output of `which coq-lsp`.
