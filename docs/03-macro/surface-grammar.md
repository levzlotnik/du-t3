# Formal Surface Grammar (`du_t3::program!`)

Everything inside `du_t3::program! { ... }` is a sequence of zero or more top-level items (each optionally preceded by doc comments `///` or `#[...]` attributes).

---

## Top-Level Items

```ebnf
Program   := Item*
Item      := Attrs ( Zenum | Zstruct | DeclZfn | Zfn | ImplBlock | Attach )

Zenum     := "zenum" Ident Generics? IndexSpec? "{" CtorList "}"
IndexSpec := ":" "<" ParamList ">" "->" "Type"
CtorList  := ( Attrs Ident Generics? ( "=>" Expr )? "," )*

Zstruct   := "zstruct" Ident Generics? WhereClause? "{" StructItem* "}"
StructItem:= Attrs (
               "type" Ident ( ":" Bound )? ( "=" Expr )? ";"
             | "const" Ident ":" RustTy ( "=" RustExpr )? ";"
             | "fn" Ident RustFnSig ( ";" | Block )
             )

DeclZfn   := "decl" "zfn" Ident Generics? ":" Bound WhereClause? ";"

Zfn       := "zfn" Ident Generics ":" Bound WhereClause? "{" UseItem* Body "}"
UseItem   := "use" RustUseTree ";"

ImplBlock := "impl" Generics? Ident AngleArgs? "{" ImplItem* "}"
ImplItem  := Attrs ( "pub"? "macro_rules" "!" Ident "{" TokenTree* "}"
                   | Zfn
                   | RustItem )

Attach    := "impl" Generics? ( Ident "=" )? Path AngleArgs?
             "as" Path SigTypeBindings? "(" TermBindings ")" WhereClause? ";"
SigTypeBindings := "<" ( Lifetime | Ident "=" Expr )*, ">"
TermBindings    := ( Ident ( "=" Ident )? )*,
```

---

## Generics, Parameters & `where` Clauses

```ebnf
Generics     := "<" ( LifetimeParam | Param )*, ">"
LifetimeParam:= Lifetime ( ":" Lifetime ( "+" Lifetime )* )?
Param        := "Self" | Ident ( ":" Bound )?
WhereClause  := "where" ( Expr ":" Bound )*,
```

- Lifetimes always precede type/term parameters.
- Parameter `: Bound` is optional (allowing unbounded Rust type parameters `<T>` or ordinary Rust trait bounds `<T: Clone + Debug>`).
- `Self` is valid **only** in an associated `zfn` inside `impl Dom { ... }` (and cannot shadow an `impl`-level parameter).
- Every `where` predicate requires an explicit subject (`Subject: Bound`); bare predicates without `:` are rejected with a spanned `compile_error!`.

---

## Bodies, Expressions, Blocks, Matches & Holes

```ebnf
Body      := Block | Match | StructLit | Expr
Block     := "{" LetStmt* Body "}"
LetStmt   := "let" Ident ":" Bound "=" Body ";"

Match     := "match" Expr ( "as" Bound )? "{" MatchArm* "}"
MatchArm  := Path Generics? "=>" ( "!" | Body ) ","

StructLit := Path AngleArgs? "{" StructLitItem* "}"
StructLitItem := "type" Ident "=" Body ";"
               | "const" Ident ":" RustTy "=" RustExpr ";"
               | "fn" Ident RustFnSig Block

Hole      := "?" Ident      (* non-keyword, unique per zfn after normalizing r# *)
```

### Key Syntactic Rules
- **Named typed holes (`?name`)** may appear in any `Body` or `Expr` position (direct `zfn` body, match arm RHS, match scrutinee, `let` RHS, block tail, struct-literal `type` field RHS, or type argument).
- **Anonymous `?`** and **Rust keywords** (`?type`, `?match`, `?fn`, …) are rejected at macro-expansion time.
- **Inferred `match` scrutinees**: omitting `as Bound` is allowed when the scrutinee is a bare in-scope variable whose ambient bound is `Dom::AsTrait<...>`; compound expressions or non-`AsTrait` bindings require `match <expr> as Dom::AsTrait<...>`.
- **Legacy `zfn as Sig`** is removed and emits a spanned `compile_error!` pointing to `impl<...> [Name =] Zfn<...> as Sig<...>(...);`.
