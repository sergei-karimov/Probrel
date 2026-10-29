//! Written type annotations (`TypeExpr`) → `Ty` (plan-2 spec § 5.1–5.2).

use std::collections::HashMap;

use kestrel_syntax::Diagnostic;
use kestrel_syntax::ast::{TypeExpr, TypeKind};

use crate::codes;
use crate::ty::{EnumId, GenId, Ty};

/// Type names visible to an annotation: enums of the program (prelude
/// `Strategy` included) and the generic parameters of the current signature.
pub struct TypeScope<'a> {
    pub enums: &'a HashMap<String, EnumId>,
    pub gens: &'a HashMap<String, GenId>,
}

pub fn lower_type(te: &TypeExpr, scope: &TypeScope) -> Result<Ty, Diagnostic> {
    match &te.kind {
        TypeKind::Unit => Ok(Ty::Unit),
        TypeKind::Tuple(elems) => Ok(Ty::Tuple(lower_all(elems, scope)?)),
        TypeKind::Fn { params, ret } => {
            Ok(Ty::func(lower_all(params, scope)?, lower_type(ret, scope)?))
        }
        TypeKind::Named { name, args } => {
            let arity = |expected: usize| -> Result<(), Diagnostic> {
                if args.len() == expected {
                    return Ok(());
                }
                let message = if expected == 0 {
                    format!("тип `{}` не принимает аргументов", name.name)
                } else {
                    format!(
                        "тип `{}` принимает {expected} аргумент, передано {}",
                        name.name,
                        args.len()
                    )
                };
                Err(Diagnostic::new(codes::TYPE_ARITY, message, te.span))
            };
            let simple = match name.name.as_str() {
                "Int" => Some(Ty::Int),
                "Float" => Some(Ty::Float),
                "Bool" => Some(Ty::Bool),
                "String" => Some(Ty::Str),
                _ => None,
            };
            if let Some(ty) = simple {
                arity(0)?;
                return Ok(ty);
            }
            let wrap: Option<fn(Ty) -> Ty> = match name.name.as_str() {
                "List" => Some(Ty::list),
                "Option" => Some(Ty::option),
                "Dist" => Some(Ty::dist),
                "Model" => Some(Ty::model),
                _ => None,
            };
            if let Some(wrap) = wrap {
                arity(1)?;
                return Ok(wrap(lower_type(&args[0], scope)?));
            }
            if let Some(id) = scope.gens.get(&name.name) {
                arity(0)?;
                return Ok(Ty::Gen(*id));
            }
            if let Some(id) = scope.enums.get(&name.name) {
                arity(0)?;
                return Ok(Ty::Enum(*id));
            }
            Err(Diagnostic::new(
                codes::UNKNOWN_TYPE,
                format!("неизвестный тип `{}`", name.name),
                name.span,
            ))
        }
    }
}

fn lower_all(tes: &[TypeExpr], scope: &TypeScope) -> Result<Vec<Ty>, Diagnostic> {
    tes.iter().map(|te| lower_type(te, scope)).collect()
}
