(comment) @comment.around

(theorem_command) @function.around
(definition_command) @function.around
(fixpoint_command) @function.around
(inductive_command) @class.around
(ltac_definition) @function.around
(proof_block
  "{"
  (_)* @function.inside
  "}") @function.around
