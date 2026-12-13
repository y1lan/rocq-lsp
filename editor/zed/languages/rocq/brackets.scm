(parenthesized_term
  "(" @open
  ")" @close)

(parenthesized_pattern
  "(" @open
  ")" @close)

(parenthesized_tactic
  "(" @open
  ")" @close)

(proof_block
  "{" @open
  "}" @close)

(list_literal
  "[" @open
  "]" @close)

(list_pattern
  "[" @open
  "]" @close)

(implicit_binders
  "{" @open
  "}" @close)

(implicit_binders
  "[" @open
  "]" @close)

(binder
  "(" @open
  ")" @close)

(comment
  "(*" @open
  "*)" @close
  (#set! rainbow.exclude))

(string
  "\"" @open
  "\"" @close
  (#set! rainbow.exclude))
