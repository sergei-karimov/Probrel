//! Pass A (enums, signatures) and pass B (bodies, top level) — spec § 3.2.

use std::collections::{HashMap, HashSet};

use probrel_syntax::ast::{
    self, EnumDecl, FnDecl, FnKind, PatternKind, RecordDecl, StmtKind, TopLevel,
};
use probrel_syntax::{Diagnostic, Span, parse};

use super::{Checker, Ctx, GlobalSig, Reason};
use crate::annot::{TypeScope, lower_type};
use crate::codes;
use crate::hir::{self, EnumDef, GlobalId, VariantDef};
use crate::prelude::{OPTION_ENUM, OPTION_PARAM, PRELUDE_SRC, SOME_TAG, builtins};
use crate::ty::{EnumId, GenId, GenInfo, Scheme, Ty};
use crate::unify::Unifier;

/// Built-in type names that no enum may take.
const BUILTIN_TYPES: &[&str] = &["Int", "Float", "Bool", "String", "List", "Dist", "Model"];

impl Checker {
    /// A checker with the prelude loaded: `Strategy` (enum 0), `Option`
    /// (enum 1) and built-ins.
    pub fn new() -> Checker {
        let mut c = Checker {
            u: Unifier::new(),
            diags: Vec::new(),
            enums: Vec::new(),
            enum_ids: HashMap::new(),
            ctors: HashMap::new(),
            globals: Vec::new(),
            global_ids: HashMap::new(),
            builtins: Vec::new(),
            builtin_ids: HashMap::new(),
            locals: Vec::new(),
            scopes: Vec::new(),
            top_level_lets: HashSet::new(),
            in_body: false,
            level: 0,
            ctx: Ctx::Pure,
            next_gen: 0,
            gen_scope: HashMap::new(),
            gen_names: HashMap::new(),
            prepared: None,
            not_records: HashSet::new(),
        };
        let prelude = parse(PRELUDE_SRC);
        assert!(prelude.diagnostics.is_empty(), "prelude must parse");
        let enums: Vec<&EnumDecl> = prelude
            .program
            .items
            .iter()
            .filter_map(|i| match i {
                TopLevel::Enum(e) => Some(e),
                _ => None,
            })
            .collect();
        c.collect_enums(&enums, true);
        assert!(c.diags.is_empty(), "prelude enums must check");
        assert_eq!(c.enum_ids.get("Option"), Some(&OPTION_ENUM));
        c.enums[OPTION_ENUM as usize].variants[SOME_TAG as usize].fields =
            vec![Ty::Gen(OPTION_PARAM)];
        c.builtins = builtins(&c.enum_ids);
        c.builtin_ids = c
            .builtins
            .iter()
            .enumerate()
            .map(|(i, b)| (b.name, i as u32))
            .collect();
        c
    }

    /// Checks a whole program and returns its HIR (meaningful only when no
    /// error was reported).
    pub fn check_program(&mut self, program: &ast::Program) -> hir::Program {
        // Pass A.
        let enums: Vec<&EnumDecl> = program
            .items
            .iter()
            .filter_map(|i| match i {
                TopLevel::Enum(e) => Some(e),
                _ => None,
            })
            .collect();
        self.collect_enums(&enums, false);
        let records: Vec<&RecordDecl> = program
            .items
            .iter()
            .filter_map(|i| match i {
                TopLevel::Record(r) => Some(r),
                _ => None,
            })
            .collect();
        self.collect_records(&records);
        let mut decls: Vec<(GlobalId, &FnDecl)> = Vec::new();
        for item in &program.items {
            match item {
                TopLevel::Fn(f) => {
                    if let Some(id) = self.collect_signature(f) {
                        decls.push((id, f));
                    }
                }
                TopLevel::Stmt(s) => {
                    if let StmtKind::Let { pat, .. } = &s.kind {
                        let mut names = Vec::new();
                        pattern_names(pat, &mut names);
                        self.top_level_lets.extend(names);
                    }
                }
                TopLevel::Enum(_) => {}
                TopLevel::Record(_) => {}
            }
        }
        // Pass B.
        let mut globals = Vec::new();
        for (id, f) in decls {
            if let Some(g) = self.check_body(id, f) {
                globals.push(g);
            }
        }
        let main = self.check_main(program);
        let mut out = hir::Program {
            enums: std::mem::take(&mut self.enums),
            globals,
            builtins: self.builtins.clone(),
            locals: std::mem::take(&mut self.locals),
            main,
        };
        // Pass C.
        let deep = crate::finish::finish(&mut self.u, &mut out);
        self.diags.extend(deep);
        let pattern_diags = crate::exhaustive::check(&out);
        self.diags.extend(pattern_diags);
        out
    }

    /// Registers enum names and constructors, then their field types.
    fn collect_enums(&mut self, decls: &[&EnumDecl], prelude: bool) {
        let mut accepted: Vec<(EnumId, &EnumDecl)> = Vec::new();
        for e in decls {
            let name = &e.name;
            if BUILTIN_TYPES.contains(&name.name.as_str()) || self.enum_ids.contains_key(&name.name)
            {
                self.duplicate(&name.name, name.span);
                continue;
            }
            let id = self.enums.len() as EnumId;
            self.enum_ids.insert(name.name.clone(), id);
            self.enums.push(EnumDef {
                name: name.name.clone(),
                variants: Vec::new(),
                prelude,
            });
            accepted.push((id, e));
        }
        for (id, e) in accepted {
            for v in &e.variants {
                let taken = self.ctors.contains_key(&v.name.name)
                    || self.builtin_ids.contains_key(v.name.name.as_str());
                if taken {
                    self.duplicate(&v.name.name, v.name.span);
                    continue;
                }
                let empty = HashMap::new();
                let scope = TypeScope {
                    enums: &self.enum_ids,
                    gens: &empty,
                };
                let lowered: Vec<Result<Ty, Diagnostic>> =
                    v.fields.iter().map(|f| lower_type(f, &scope)).collect();
                let mut fields = Vec::new();
                for field in lowered {
                    match field {
                        Ok(t) => fields.push(t),
                        Err(d) => {
                            self.diags.push(d);
                            fields.push(Ty::Error);
                        }
                    }
                }
                let tag = self.enums[id as usize].variants.len() as u32;
                self.ctors.insert(v.name.name.clone(), (id, tag));
                self.enums[id as usize].variants.push(VariantDef {
                    name: v.name.name.clone(),
                    fields,
                    field_names: Vec::new(),
                });
            }
        }
    }

    fn collect_records(&mut self, decls: &[&RecordDecl]) {
        for r in decls {
            if BUILTIN_TYPES.contains(&r.name.name.as_str())
                || self.enum_ids.contains_key(&r.name.name)
            {
                self.duplicate(&r.name.name, r.name.span);
                continue;
            }
            let id = self.enums.len() as EnumId;
            self.enum_ids.insert(r.name.name.clone(), id);
            let empty = HashMap::new();
            let scope = TypeScope {
                enums: &self.enum_ids,
                gens: &empty,
            };
            let mut fields = Vec::new();
            let mut names = Vec::new();
            let mut seen = HashSet::new();
            for f in &r.fields {
                if !seen.insert(f.name.name.clone()) {
                    self.diags.push(Diagnostic::new(
                        codes::DUPLICATE_FIELD,
                        format!("поле `{}` объявлено дважды", f.name.name),
                        f.name.span,
                    ));
                }
                names.push(f.name.name.clone());
                fields.push(lower_type(&f.ty, &scope).unwrap_or_else(|d| {
                    self.diags.push(d);
                    Ty::Error
                }));
            }
            self.enums.push(EnumDef {
                name: r.name.name.clone(),
                variants: vec![VariantDef {
                    name: r.name.name.clone(),
                    fields,
                    field_names: names,
                }],
                prelude: false,
            });
        }
    }

    fn duplicate(&mut self, name: &str, span: Span) {
        self.diags.push(Diagnostic::new(
            codes::DUPLICATE_NAME,
            format!("имя `{name}` уже занято"),
            span,
        ));
    }

    /// Registers a `fn`/`model` signature; `None` if its name is taken.
    fn collect_signature(&mut self, f: &FnDecl) -> Option<GlobalId> {
        let name = &f.name.name;
        let taken = self.global_ids.contains_key(name)
            || self.builtin_ids.contains_key(name.as_str())
            || self.ctors.contains_key(name);
        if taken {
            self.duplicate(name, f.name.span);
            return None;
        }
        let gens: HashMap<String, GenId> = f
            .generics
            .iter()
            .enumerate()
            .map(|(i, g)| (g.name.clone(), i as GenId))
            .collect();
        let scope = TypeScope {
            enums: &self.enum_ids,
            gens: &gens,
        };
        let lowered: Vec<Result<Ty, Diagnostic>> = f
            .params
            .iter()
            .map(|p| lower_type(&p.ty, &scope))
            .chain(std::iter::once(lower_type(&f.ret, &scope)))
            .collect();
        let mut tys = Vec::new();
        for t in lowered {
            match t {
                Ok(t) => tys.push(t),
                Err(d) => {
                    self.diags.push(d);
                    tys.push(Ty::Error);
                }
            }
        }
        let ret = tys.pop().expect("the return type is last");
        let id = self.globals.len() as GlobalId;
        self.global_ids.insert(name.clone(), id);
        self.globals.push(GlobalSig {
            kind: f.kind,
            scheme: Scheme {
                gens: (0..f.generics.len() as GenId)
                    .map(|i| (i, GenInfo::default()))
                    .collect(),
                ty: Ty::func(tys, ret),
            },
            gen_names: f.generics.iter().map(|g| g.name.clone()).collect(),
            param_names: f.params.iter().map(|p| p.name.name.clone()).collect(),
        });
        Some(id)
    }

    /// Checks a `fn`/`model` body against its signature.
    fn check_body(&mut self, id: GlobalId, f: &FnDecl) -> Option<hir::GlobalDef> {
        let sig = &self.globals[id as usize];
        let (scheme, gen_names, kind) = (sig.scheme.clone(), sig.gen_names.clone(), sig.kind);
        let Ty::Fn(param_tys, ret) = &scheme.ty else {
            unreachable!("signatures are function types")
        };
        self.in_body = true;
        self.ctx = match kind {
            FnKind::Fn => Ctx::Pure,
            FnKind::Model => Ctx::Model,
        };
        self.level = 0;
        self.next_gen = gen_names.len() as GenId;
        self.gen_scope = gen_names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.clone(), i as GenId))
            .collect();
        self.gen_names = gen_names
            .iter()
            .enumerate()
            .map(|(i, n)| (i as GenId, n.clone()))
            .collect();
        self.scopes = vec![HashMap::new()];
        let params: Vec<_> = f
            .params
            .iter()
            .zip(param_tys.iter())
            .map(|(p, t)| self.bind_local(&p.name.name, Scheme::mono(t.clone()), p.name.span))
            .collect();
        let reason: Reason = Some((f.ret.span, "так объявлен тип результата".to_string()));
        let body = self.block(&f.body, Some((ret.as_ref(), &reason)));
        self.scopes.clear();
        self.gen_scope.clear();
        self.gen_names.clear();
        self.in_body = false;
        self.ctx = Ctx::Pure;
        Some(hir::GlobalDef {
            name: f.name.name.clone(),
            kind,
            scheme: scheme.clone(),
            gen_names,
            params,
            body: body.ok()?,
            span: f.span,
        })
    }

    /// Checks the top-level statements in order, in the pure context.
    fn check_main(&mut self, program: &ast::Program) -> hir::Block {
        self.in_body = false;
        self.ctx = Ctx::Pure;
        self.level = 0;
        self.next_gen = 0;
        self.scopes = vec![HashMap::new()];
        let mut stmts = Vec::new();
        for item in &program.items {
            let TopLevel::Stmt(s) = item else { continue };
            match self.stmt(s) {
                Ok(h) => stmts.push(h),
                Err(_) => {
                    // Keep the statement's names visible, typed `Error`, so
                    // one mistake does not cascade (spec § 6.4).
                    if let StmtKind::Let { pat, .. } = &s.kind {
                        let mut names = Vec::new();
                        pattern_names(pat, &mut names);
                        for n in names {
                            self.bind_local(&n, Scheme::mono(Ty::Error), s.span);
                        }
                    }
                }
            }
        }
        self.scopes.clear();
        hir::Block {
            stmts,
            tail: None,
            span: Span::default(),
        }
    }
}

/// Names bound by a pattern, in order.
fn pattern_names(p: &ast::Pattern, out: &mut Vec<String>) {
    match &p.kind {
        PatternKind::Var(n) => out.push(n.clone()),
        PatternKind::Ctor { args, .. } => args.iter().for_each(|a| pattern_names(a, out)),
        PatternKind::Tuple(ps) => ps.iter().for_each(|a| pattern_names(a, out)),
        PatternKind::Wildcard | PatternKind::Lit(_) => {}
    }
}
