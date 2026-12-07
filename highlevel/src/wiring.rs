//! What `apply` changes in the app's own files, beside the code it
//! generates, and the same changes worked out for `plan` before anything
//! is written.
//!
//! Each is a few lines in a file that is the developer's, found as the kit
//! writes it: the generated provider registered in `bootstrap/providers.php`;
//! in Go, the kit's options passed through `withHighlevel` and User's role;
//! in Rust, the modules declared, the application passed through
//! `with_highlevel`, User's role and the drivers in `Cargo.toml`; and, with
//! pages or without, the kit's files the pages reach into (`kit`). Which
//! lines are changed is decided there and in the emitters: this only runs
//! them, on the disk for `apply` and on a copy held in memory for `plan`.

use crate::app::AppManifest;
use crate::kit::{self, Done, Files, Wired};
use crate::project::{Action, FilePlan, Project};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

/// Where Laravel lists the app's service providers.
pub const PROVIDERS: &str = "bootstrap/providers.php";

/// Make every change `apply` makes to the app's own files for a language,
/// after the generated files are written. Says what it changed, and what is
/// left to do by hand.
pub fn wire(files: &dyn Files, app: &AppManifest, lang: &str) -> Result<Wired, String> {
    let mut out = Wired::default();
    match lang {
        "go" => out.done = crate::gen::go::wire(files, app)?,
        "rust" => out.done = crate::gen::rust::wire(files, app)?,
        _ => out.done.extend(provider(files)?),
    }
    // The kit's own files follow the pages: wired in while there are pages,
    // and given back once they are gone.
    let kit = match (&app.ui, lang) {
        (Some(ui), "go") => kit::wire_go(files, ui)?,
        (Some(ui), "rust") => kit::wire_rust(files, ui)?,
        (Some(ui), _) => kit::wire(files, ui)?,
        (None, _) => kit::unwire(files)?,
    };
    out.done.extend(kit.done);
    out.notes = kit.notes;
    Ok(out)
}

/// Register the generated provider in the app's provider list, once, so
/// that everything else stays in files of its own.
fn provider(files: &dyn Files) -> Result<Option<Done>, String> {
    const CLASS: &str = "App\\Providers\\HighlevelServiceProvider::class";
    let Some(text) = files.read(PROVIDERS) else { return Ok(None) };
    if text.contains("HighlevelServiceProvider") {
        // Earlier versions wrote the whole name; it is imported now.
        if text.contains(&format!("    {CLASS},")) {
            let tidied = crate::gen::php_tidy::tidy(&text);
            if tidied != text {
                files.write(PROVIDERS, &tidied)?;
                return Ok(Some(Done::new(PROVIDERS, "Imported HighlevelServiceProvider's class, as Pint has it")));
            }
        }
        return Ok(None);
    }
    let Some(end) = text.rfind("];") else {
        return Err(format!("could not find the provider list in {PROVIDERS}; add {CLASS} to it by hand."));
    };
    let mut out = text[..end].trim_end().to_string();
    if !out.ends_with(',') && !out.ends_with('[') {
        out.push(',');
    }
    out.push_str(&format!("\n    {CLASS},\n{}", &text[end..]));
    // The class is imported and the imports sorted, as Pint would have them.
    files.write(PROVIDERS, &crate::gen::php_tidy::tidy(&out))?;
    Ok(Some(Done::new(PROVIDERS, "Registered App\\Providers\\HighlevelServiceProvider")))
}

/// One of the app's own files that `apply` edits in place, and why: each
/// reason one line, as it would be said once done.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OwnEdit {
    pub path: String,
    pub why: Vec<String>,
}

/// The changes, by file, in the order the files were first changed.
pub fn edits(done: &[Done]) -> Vec<OwnEdit> {
    let mut out: Vec<OwnEdit> = Vec::new();
    for d in done {
        match out.iter_mut().find(|e| e.path == d.path) {
            Some(e) if !e.why.contains(&d.said) => e.why.push(d.said.clone()),
            Some(_) => {}
            None => out.push(OwnEdit { path: d.path.clone(), why: vec![d.said.clone()] }),
        }
    }
    out
}

/// A reason as the plan says it, of a change still to come: `Imported the
/// design tokens` is `import the design tokens`.
pub fn to_come(said: &str) -> String {
    const VERBS: [(&str, &str); 19] = [
        ("Added", "add"),
        ("Built", "build"),
        ("Declared", "declare"),
        ("Drew", "draw"),
        ("Gave", "give"),
        ("Imported", "import"),
        ("Kept", "keep"),
        ("Let", "let"),
        ("Linked", "link"),
        ("Listed", "list"),
        ("Offered", "offer"),
        ("Opened", "open"),
        ("Passed", "pass"),
        ("Registered", "register"),
        ("Served", "serve"),
        ("Set", "set"),
        ("Shared", "share"),
        ("Took", "take"),
        ("Wired", "wire"),
    ];
    let (first, rest) = said.split_once(' ').unwrap_or((said, ""));
    match VERBS.iter().find(|(past, _)| *past == first) {
        Some((_, now)) if rest.is_empty() => now.to_string(),
        Some((_, now)) => format!("{now} {rest}"),
        None => {
            let mut chars = said.chars();
            chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
        }
    }
}

/// The app's files as `apply` leaves them before it wires anything: each
/// file the plan writes as the plan would write it, the rest as on disk.
/// What the wiring writes is kept here, and the disk is not touched.
struct Preview<'a> {
    project: &'a Project,
    planned: BTreeMap<&'a str, Option<&'a str>>,
    written: RefCell<BTreeMap<String, String>>,
}

impl Files for Preview<'_> {
    fn read(&self, path: &str) -> Option<String> {
        if let Some(text) = self.written.borrow().get(path) {
            return Some(text.clone());
        }
        match self.planned.get(path) {
            Some(planned) => planned.map(str::to_string),
            None => self.project.read(path),
        }
    }

    fn write(&self, path: &str, text: &str) -> Result<(), String> {
        self.written.borrow_mut().insert(path.to_string(), text.to_string());
        Ok(())
    }
}

/// What `apply` would change in the app's own files after writing these,
/// worked out without writing anything. A file the plan creates is not the
/// app's own yet, so what is wired into it is part of what is created.
pub fn preview(project: &Project, app: &AppManifest, lang: &str, files: &[FilePlan]) -> Result<Vec<OwnEdit>, String> {
    let planned = files
        .iter()
        .filter_map(|f| match (f.action, &f.content) {
            (Action::Create | Action::Update, Some(content)) => Some((f.path.as_str(), Some(content.as_str()))),
            (Action::Delete, _) => Some((f.path.as_str(), None)),
            _ => None,
        })
        .collect();
    let preview = Preview { project, planned, written: RefCell::default() };
    let wired = wire(&preview, app, lang)?;
    let written = preview.written.into_inner();
    let created: HashSet<&str> = files.iter().filter(|f| f.action == Action::Create).map(|f| f.path.as_str()).collect();
    Ok(edits(&wired.done)
        .into_iter()
        .filter(|e| !created.contains(e.path.as_str()))
        .filter(|e| written.get(&e.path).is_some_and(|text| project.read(&e.path).as_deref() != Some(text.as_str())))
        .collect())
}

/// The files the wiring changes, as it leaves them when every file of the
/// plan is written as the plan has it: what an apply that wrote them all
/// left on the disk.
pub fn as_written(project: &Project, app: &AppManifest, lang: &str, files: &[FilePlan]) -> Result<BTreeMap<String, String>, String> {
    let planned = files.iter().filter_map(|f| f.content.as_deref().map(|content| (f.path.as_str(), Some(content)))).collect();
    let preview = Preview { project, planned, written: RefCell::default() };
    wire(&preview, app, lang)?;
    Ok(preview.written.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_said_as_still_to_come() {
        assert_eq!(to_come("Imported the design tokens"), "import the design tokens");
        assert_eq!(to_come("Took out the kit's links to its own repository and documentation"), "take out the kit's links to its own repository and documentation");
        assert_eq!(to_come("Registered App\\Providers\\HighlevelServiceProvider"), "register App\\Providers\\HighlevelServiceProvider");
        assert_eq!(to_come("Something new"), "something new");
    }

    #[test]
    fn changes_are_grouped_by_file_in_order() {
        let done = [
            Done::new("a.tsx", "Added the pages"),
            Done::new("b.css", "Imported the tokens"),
            Done::new("a.tsx", "Took out the links"),
            Done::new("a.tsx", "Took out the links"),
        ];
        assert_eq!(
            edits(&done),
            [
                OwnEdit { path: "a.tsx".into(), why: vec!["Added the pages".into(), "Took out the links".into()] },
                OwnEdit { path: "b.css".into(), why: vec!["Imported the tokens".into()] },
            ]
        );
        assert_eq!(done[0].to_string(), "Added the pages (a.tsx).");
    }

    #[test]
    fn the_provider_is_registered_once() {
        struct One(RefCell<String>);
        impl Files for One {
            fn read(&self, path: &str) -> Option<String> {
                (path == PROVIDERS).then(|| self.0.borrow().clone())
            }
            fn write(&self, _: &str, text: &str) -> Result<(), String> {
                *self.0.borrow_mut() = text.to_string();
                Ok(())
            }
        }
        let files = One(RefCell::new("<?php\n\nuse App\\Providers\\AppServiceProvider;\n\nreturn [\n    AppServiceProvider::class,\n];\n".into()));
        let done = provider(&files).unwrap().unwrap();
        assert_eq!(done.to_string(), "Registered App\\Providers\\HighlevelServiceProvider (bootstrap/providers.php).");
        assert!(files.0.borrow().contains("    HighlevelServiceProvider::class,\n"), "{}", files.0.borrow());
        assert_eq!(provider(&files).unwrap(), None);
    }
}
