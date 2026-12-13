(theorem_command
  ["Theorem" "Lemma" "Fact" "Remark" "Corollary" "Proposition" "Property"] @context
  (ident_decl
    (ident) @name)) @item

(definition_command
  ["Definition" "Example"] @context
  (ident_decl
    (ident) @name)) @item

(fixpoint_command
  "Fixpoint" @context
  (ident_decl
    (ident) @name)) @item

(inductive_command
  "Inductive" @context
  (inductive_definition
    name: (ident) @name)) @item

(assumption_command
  ["Axiom" "Axioms" "Conjecture" "Conjectures" "Parameter" "Parameters" "Hypothesis" "Hypotheses" "Variable" "Variables"] @context
  (assumpt
    (ident_decl
      (ident) @name))) @item

(section_command
  "Section" @context
  (ident) @name) @item

(module_command
  "Module" @context
  (ident) @name) @item

(ltac_definition
  "Ltac" @context
  name: (ident) @name) @item

(notation_command
  "Notation" @context
  (notation_declaration
    notation: (string) @name)) @item
