# TODOs

- [x] Trim `match <scrut> as <Dom::AsTrait<...>>` so `as <...>` is optional when
  `<scrut>` is an in-scope variable whose type is already known in `ambient`
  (done in Phase 1.1: `zfn` parameters, match-arm pattern bindings, and `let`
  bindings; `du-t3-driver` still requires the explicit `as Dom::AsTrait<..., Idx = ...>`
  form when an indexed `zenum` variable carries no index binding in scope).
- Infer ATB index bindings for an indexed `zenum` variable that carries no index
  in scope (`V: Vec::AsTrait<T>` → `N = V::N`), which needs the index's declared
  bound and is therefore not syntactically available to `du-t3-macros`.
