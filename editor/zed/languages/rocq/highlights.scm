; Base identifiers & literals (ordered first so more specific patterns below override them)
(ident) @variable
(dotted_qualid) @variable
(metavariable) @variable.special
(wildcard) @variable.special

(number) @number
(decnat) @number
(hexnat) @number
(string) @string
(comment) @comment

; Proof bullets & structuring
(bullet) @punctuation.list_marker

; Keywords: modifiers & attributes
[
  "Local" "Global" "Polymorphic" "Monomorphic" "Cumulative" "NonCumulative"
  "Private" "Program" "all" "par" "Arguments" "context"
  "in" "custom" "left" "right" "no" "associativity" "only"
  "parsing" "printing" "format" "scope" "at" "ident"
  "name" "global" "bigint" "strict" "pattern" "binder"
  "closed" "constr" "as" "level" "next"
  "by" "using" "eqn"
] @keyword

; Keywords: imports & directives
[
  "From" "Require" "Import" "Export"
  "Create" "HintDb" "Rewrite"
  "Hint" "Resolve" "Constructors" "Unfold"
  "Immediate" "Transparent" "Opaque" "Extern"
  "Check" "Compute" "Print" "Search" "Locate"
  "Set" "Unset" "Add" "Remove" "Test" "for"
  "Show" "Diffs" "removed"
  "Coercion" "Declare" "Scope" "Custom" "Entry" "Open" "Close"
  "Inline"
  "AccessOpaque" "AutoInline" "Blacklist" "Callback" "Comment"
  "Constant" "Conservative" "Directory" "Extract" "Extraction"
  "File" "Flag" "Foreign" "Implicit" "Inductive"
  "Inlined" "KeepSingleton" "Language" "Library" "NoInline"
  "Optimize" "Output" "Recursive" "SafeImplicits" "Separete"
  "TestCompile" "TypeExpand" "Types"
  "OCaml" "Haskell" "Scheme" "JSON"
] @keyword

(discriminated_db) @keyword
(fail) @keyword

; Keywords: declarations, modules, notations
[
  "Theorem" "Lemma" "Fact" "Remark" "Corollary" "Proposition" "Property"
  "Definition" "Example" "Fixpoint"
  "Axiom" "Axioms" "Conjecture" "Conjectures" "Parameter" "Parameters"
  "Hypothesis" "Hypotheses" "Variable" "Variables"
  "Section" "Module" "End"
  "Reserved" "Notation"
  "Ltac"
] @keyword

; Keywords: control flow & proofs
[
  "with" "struct" "wf" "measure" "where" "and"
  "Proof" "Save" "Defined"
  "All"
  "fun" "forall" "exists"
  "let" "match" "return" "end"
  "if" "then" "else"
  "fix"
  "lazymatch" "multimatch" "reverse" "goal"
] @keyword

(qed_command) @keyword
(admitted_command) @keyword
(abort_command) @keyword

; Built-in tactics & tacticals
[
  "intros" "intro" "assert" "rewrite"
  "repeat" "try"
] @function.builtin

; Built-in sorts & classes
[ "Type" "Funclass" "Sortclass" ] @type.builtin

((ident) @type.builtin
  (#match? @type.builtin "^(Prop|Set|Type)$"))

; Operators
[
  ":=" "=>" "->" "<-" "<->" ">->"
  "=" "<>" "<" "<=" ">" ">="
  "=?" "<>?" "<?" "<=?" ">?" ">=?"
  "+" "-" "*" "/" "%"
  "||" "|" "::" "++" "@"
  "/\\" "\\/" "~" "?" "&" "!"
  "|-"
  ":>" "::>"
  "=[" "]=>"
  "<:" "<<:"
] @operator

(neg_selection) @operator
(double_dot) @operator
(custom_operation (custom_operator) @operator)

; Punctuation
[
  "." "..." "," ";" ":"
] @punctuation.delimiter

[
  "(" ")" "[" "]" "{" "}" "#"
  "<{" "}>" "[|" "|]" "{|" "|}"
] @punctuation.bracket

(proof_block "{" @punctuation.special)
(proof_block "}" @punctuation.special)
(import_wildcard) @punctuation.special

; Modules & imports
(require_command dirpath: (_) @title)
(filtered_import module: (ident) @title)
(filtered_import module: (dotted_qualid) @title)
(section_command (ident) @title)
(module_command (ident) @title)
(end_command (ident) @title)

; Settings, hint databases, and scopes
(setting_name) @property
(create_hintdb_command name: (_) @property)
(create_rewrite_hintdb_command name: (_) @property)
(hint_command database: (_) @property)
(hint_extern database: (_) @property)
(declare_command name: (_) @label)
(open_scope_command name: (_) @label)
(close_scope_command name: (_) @label)
(notation_scope scope_name: (_) @label)

; Declarations & bindings
(ident_decl
  (ident) @function)
(assumpt
  (ident_decl
    (ident) @variable.parameter))
(inductive_definition name: (ident) @type)
(constructor name: (ident) @constructor)
(save_command (ident) @function)
(defined_command (ident) @function)
(fix_decl name: (ident) @function)

(binder (ident) @variable.parameter)
(binder (dotted_qualid) @variable.parameter)
(term_as_clause as_name: (_) @variable.parameter)

(let_expression name: (_) @variable)
(let_expression pattern: (let_expression_name_list (ident) @variable))
(let_expression pattern: (destructuring_pattern (_) @variable))

; Patterns & applications
(pattern_application . (_) @constructor)
(match_case (pattern_option pattern: (ident) @constructor))

(application . (ident) @function)
(application . (dotted_qualid) @function)

; Tactics & Ltac
(generic_tactic name: (_) @function.builtin)
(ltac_definition name: (_) @function.special)
(bindings name: (_) @variable.parameter)
(intro_pattern (ident) @variable.parameter)
(match_hyp (ident) @variable.parameter)
(eqn_clause (ident) @variable)
(generic_tactic_body (atomic_term_with_bindings (ident) @variable.parameter))

; Notations, attributes & selectors
(notation_declaration notation: (string) @string.special)
(attribute (ident) @attribute)
(range_selector (ident) @variable.special)

; Types
(type (ident) @type)
(type (dotted_qualid) @type)
(type (application . (ident) @type))
(type (application . (dotted_qualid) @type))
(type (arrow_term . (ident) @type))
(arrow_term (ident) @type)
