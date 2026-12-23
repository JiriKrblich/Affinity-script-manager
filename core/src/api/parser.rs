use super::Change;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    CallExpression, ClassElement, Expression, MethodDefinitionKind, PropertyKey, Statement,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::{ParseOptions, Parser};
use oxc_span::SourceType;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub const MODULES: [&str; 9] = [
    "nodes.js",
    "dialog.js",
    "commands.js",
    "geometry.js",
    "fills.js",
    "linestyle.js",
    "colours.js",
    "selections.js",
    "document.js",
];
pub type Modules = BTreeMap<String, String>;
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Method {
    name: String,
    class_name: String,
    method_name: String,
    #[serde(rename = "static")]
    is_static: bool,
    params: Vec<String>,
}
impl Method {
    fn signature(&self) -> String {
        format!("{}({})", self.name, self.params.join(", "))
    }
}

pub fn signatures(source: &str) -> Result<BTreeMap<String, Method>, String> {
    let arena = Allocator::default();
    let parsed = Parser::new(&arena, source, SourceType::cjs()).parse();
    if let Some(err) = parsed.errors.first() {
        return Err(err.to_string());
    }
    let mut methods = BTreeMap::new();
    for statement in &parsed.program.body {
        let class = match statement {
            Statement::ClassDeclaration(class) => class,
            Statement::VariableDeclaration(vars) => {
                let Some(class) = vars
                    .declarations
                    .iter()
                    .find_map(|v| match v.init.as_ref()? {
                        Expression::ClassExpression(class) => Some(class),
                        _ => None,
                    })
                else {
                    continue;
                };
                class
            }
            _ => continue,
        };
        let Some(id) = &class.id else { continue };
        for element in &class.body.body {
            let ClassElement::MethodDefinition(method) = element else {
                continue;
            };
            if method.kind == MethodDefinitionKind::Constructor {
                continue;
            }
            let key = match &method.key {
                PropertyKey::StaticIdentifier(k) => k.name.as_str(),
                PropertyKey::PrivateIdentifier(k) => k.name.as_str(),
                PropertyKey::Identifier(k) => k.name.as_str(),
                PropertyKey::StringLiteral(k) => k.value.as_str(),
                _ => continue,
            };
            let name = format!("{}.{key}", id.name);
            let args = &method.value.params;
            let params = args
                .items
                .iter()
                .map(|p| p.span)
                .chain(args.rest.iter().map(|r| r.span))
                .map(|span| {
                    span.source_text(source)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            methods.insert(
                name.clone(),
                Method {
                    name,
                    class_name: id.name.to_string(),
                    method_name: key.into(),
                    is_static: method.r#static,
                    params,
                },
            );
        }
    }
    Ok(methods)
}

pub fn compare(old: &Modules, new: &Modules) -> Result<Vec<Change>, String> {
    let mut out = vec![];
    for module in MODULES {
        let parse = |modules: &Modules| {
            signatures(modules.get(module).map_or("", String::as_str))
                .map_err(|e| format!("{module}: {e}"))
        };
        let before = parse(old)?;
        let after = parse(new)?;
        for key in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
            let a = before.get(key);
            let b = after.get(key);
            if a == b {
                continue;
            }
            let method = b.or(a).unwrap();
            let kind = if a.is_none() {
                "added"
            } else if b.is_none() {
                "removed"
            } else {
                "changed"
            };
            out.push(Change {
                module: module.into(),
                name: key.clone(),
                class_name: method.class_name.clone(),
                method_name: method.method_name.clone(),
                kind: kind.into(),
                before: a.map(Method::signature),
                after: b.map(Method::signature),
            });
        }
    }
    out.sort_by_cached_key(|c| (c.module.clone(), c.name.to_lowercase()));
    Ok(out)
}

#[derive(Default)]
struct Calls(HashSet<String>);
impl<'a> Visit<'a> for Calls {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let Some(member) = call.callee.get_inner_expression().as_member_expression()
            && let Expression::Identifier(obj) = member.object().get_inner_expression()
            && let Some(key) = member.static_property_name()
        {
            self.0.insert(format!("{}.{key}", obj.name));
        }
        walk::walk_call_expression(self, call);
    }
}
pub fn affected(code: &str, changes: &[Change]) -> Result<Vec<String>, String> {
    let arena = Allocator::default();
    let parsed = Parser::new(&arena, code, SourceType::cjs())
        .with_options(ParseOptions {
            allow_return_outside_function: true,
            ..Default::default()
        })
        .parse();
    if !parsed.errors.is_empty() {
        return Err("Could not parse script".into());
    }
    let mut calls = Calls::default();
    calls.visit_program(&parsed.program);
    Ok(changes
        .iter()
        .filter(|c| c.kind != "added" && calls.0.contains(&c.name))
        .map(|c| c.name.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parameter_order_and_call_sites() {
        let module = |code: &str| Modules::from([("nodes.js".into(), code.into())]);
        let old = module("class Node { static create(a, b, c){} old(){} }");
        let new = module("const N=class Node { static create(a, c, b){} extra(){} }");
        let changes = compare(&old, &new).unwrap();
        assert_eq!(changes.len(), 3);
        assert_eq!(changes[0].kind, "changed");
        assert_eq!(changes[0].before.as_deref(), Some("Node.create(a, b, c)"));
        assert_eq!(changes[0].after.as_deref(), Some("Node.create(a, c, b)"));
        assert_eq!(
            affected("return Node.create(a, b, c);", &changes).unwrap(),
            ["Node.create"]
        );
        assert_eq!(
            affected("Node['old'](); Node.extra();", &changes).unwrap(),
            ["Node.old"]
        );
        assert!(
            affected("Other.create(); /*Node.old()*/ 'Node.create()';", &changes)
                .unwrap()
                .is_empty()
        );
        assert!(affected("Node.create(", &changes).is_err());
    }
    #[test]
    fn static_defaults_and_rest() {
        let methods =
            signatures("class A { constructor(){} static run(x = 2,\n ...rest){} }").unwrap();
        assert_eq!(methods.len(), 1);
        assert_eq!(methods["A.run"].signature(), "A.run(x = 2, ...rest)");
        assert!(methods["A.run"].is_static);
        assert!(signatures("class Bad {").is_err());
    }
    #[test]
    #[ignore = "reads legacy API snapshots and independent Acorn results"]
    fn acorn_parity() {
        let root = std::path::PathBuf::from(std::env::var_os("ASM_API_ROOT").unwrap());
        let baseline: BTreeMap<String, BTreeMap<String, BTreeMap<String, Method>>> =
            serde_json::from_slice(
                &std::fs::read(std::env::var_os("ASM_ACORN_BASELINE").unwrap()).unwrap(),
            )
            .unwrap();
        assert!(!baseline.is_empty());
        for (version, expected) in baseline {
            let data: serde_json::Value = serde_json::from_slice(
                &std::fs::read(root.join(format!("{version}.json"))).unwrap(),
            )
            .unwrap();
            let mut count = 0;
            for title in MODULES {
                let actual = signatures(data["modules"][title].as_str().unwrap()).unwrap();
                let wanted = &expected[title];
                for key in actual.keys().chain(wanted.keys()) {
                    assert_eq!(actual.get(key), wanted.get(key), "{version}: {title} {key}");
                }
                count += actual.len();
            }
            println!("{version}: {count} matching methods");
        }
    }
}
