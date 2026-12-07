//! The endpoints a model's pages serve, each with an action, as `screens`
//! writes them in PHP and `go_pages` in Go: the record found, the user
//! allowed, the form checked, then the action. An action that refuses is a
//! toast of its message and the page the form came from; one that runs is a
//! toast of what it gave back.

use super::super::go::{input_rule, GoRule, USER};
use super::super::rust_api::{comment, input_value, lit, query_of, rules_static};
use super::super::rust_expr::{opening, statement, R};
use super::super::rust_steps::{action_fn, asks_user};
use super::{allows, Gen, KIT_FNS, TAKEN};
use crate::app::{ControllerInfo, ParamInfo};
use crate::names::{snake, table_name, words};
use std::collections::BTreeSet;

/// The handler of an endpoint of a model's pages: `pay`, or `show_endpoint`
/// for one named as a handler of the pages or a bridge is.
pub(super) fn handler_name(endpoint: &str) -> String {
    let name = snake(endpoint);
    if TAKEN.contains(&name.as_str()) || KIT_FNS.contains(&name.as_str()) {
        format!("{name}_endpoint")
    } else {
        name
    }
}

impl Gen<'_> {
    /// The endpoints of a model's controller, each served by its action, as
    /// its pages' buttons send them.
    pub(super) fn endpoints(&mut self, c: &ControllerInfo, record_page: bool) {
        let app = self.app;
        let name = c.entity.as_str();
        let show = format!("highlevel.{}.show", table_name(name));
        for e in &c.endpoints {
            let Some(action) = app.action(&e.action) else { continue };
            let on_record = e.on == "record";
            let func = handler_name(&e.name);
            let label = words(&e.name);
            let mut used = BTreeSet::new();
            let mut models = BTreeSet::new();
            let mut body = String::from("    let user: Option<User> = request.user().await?;\n");
            // The steps that ask who the user is are told.
            if asks_user(&action.steps) {
                self.steps.insert("runs_for".into());
                body.push_str("    runs_for(user.as_ref().map(|user| user.id));\n");
            }
            let mut args = Vec::new();
            if on_record {
                let query = query_of(app, name, &mut used);
                body.push_str(&format!(
                    "    let (key, written) = path_key(&request);\n    let Some(mut record) = {query}.find(key).await? else {{\n        return Ok(missing({}, &written));\n    }};\n",
                    lit(name)
                ));
                args.push(R::atom("&mut record"));
            }
            let may = allows(app, name, &e.name, if on_record { "user.as_ref(), &record" } else { "user.as_ref()" });
            body.push_str(&format!("    if !{may} {{\n        return Ok(forbidden());\n    }}\n"));
            let inputs: Vec<&ParamInfo> = action.params.iter().skip(usize::from(on_record)).collect();
            if !inputs.is_empty() {
                let checks: Vec<GoRule> = inputs.iter().map(|p| input_rule(app, p)).collect();
                let rules_name = format!("{}_RULES", func.to_uppercase());
                let rules = rules_static(&rules_name, &format!("What `{}` is sent with.", e.name), &checks, &mut self.ruled);
                self.rules.push_str(&rules);
                body.push_str(&format!(
                    "    let sent = sent(&mut request).await?;\n    let (passed, wrong) = check(&Database, &{rules_name}, &sent).await?;\n    if let Some(wrong) = wrong {{\n        return send_back(&request, &wrong);\n    }}\n"
                ));
                for input in &inputs {
                    args.push(R::atom(input_value(app, input, &mut body, &mut used, &mut models, &mut self.steps)));
                }
            }
            let call = R::Await(Box::new(R::call(format!("logic::{}", action_fn(&action.name)), args)));

            // What the toast says, and where the user goes: back, or to the
            // page of the record the action gave back.
            let back = R::atom("Redirect::back()");
            let plain = R::text(&format!("{label}: done."));
            let mut steps = |name: &str| {
                self.steps.insert(name.to_string());
            };
            let says = |value: R| R::borrow(R::Macro("format".into(), vec![R::text(&format!("{label}: {{}}")), value]));
            let (message, then, opens) = match &action.returns {
                None => (plain, back, String::new()),
                Some(ty) if ty.kind == c.entity && !ty.list && record_page && !ty.optional => {
                    let to = R::call("go_to", vec![R::text(&show), R::atom("&[(\"record\", &id)]")]);
                    (plain, to, "    let id = result.id.to_string();\n".to_string())
                }
                Some(ty) if ty.list => {
                    steps("counted");
                    (says(R::call("counted", vec![R::atom("result.len()")])), back, String::new())
                }
                Some(ty) if ty.kind == "boolean" => {
                    steps("yes_no");
                    (says(R::call("yes_no", vec![R::atom("&result")])), back, String::new())
                }
                Some(ty) if ty.kind == USER || app.entity(&ty.kind).is_some() => (plain, back, String::new()),
                Some(_) => {
                    steps("said");
                    (says(R::call("said", vec![R::atom("&result")])), back, String::new())
                }
            };
            let tail = format!("{opens}{}", statement(&R::call("done", vec![R::atom("None"), message, then]), "", 4));
            used.insert("refused".to_string());
            if tail.contains("result") {
                body.push_str(&opening("let result = match", &call, 4));
                body.push_str("        Ok(result) => result,\n        Err(error) => return refused(error),\n    };\n");
            } else {
                body.push_str(&opening("if let Err(error) =", &call, 4));
                body.push_str("        return refused(error);\n    }\n");
            }
            body.push_str(&tail);
            self.ruled.extend(used);
            let doc = format!("{label}: the {} action, as the `{}` endpoint of the API runs it.", action.name, e.name);
            let request = if inputs.is_empty() { "request" } else { "mut request" };
            self.push(
                &func,
                format!("\n{}pub async fn {func}({request}: Request) -> laravel::Result<Response> {{\n{body}}}\n", comment(&doc, "", "/// ")),
            );
        }
    }
}
