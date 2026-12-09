//! The front end of a Go app's pages: what the browser draws, and what the
//! go-react starter kit lacks for it.
//!
//! go-react (go.laravel.com) has Inertia, React and the shadcn components,
//! but no app shell, no sign-in and no route modules: its pages are a
//! welcome and an error. php-react has all of them. So a Go app with pages
//! gets what a PHP app gets, from the same writers:
//!
//! - the TSX library, the pages, the navigation, the brand and the design
//!   tokens, as `screens` writes them for PHP, byte for byte;
//! - php-react's shell (its layouts, sidebar and header, user menu, sign-in
//!   and settings pages, hooks and types), written once and then the app's,
//!   as the kit's files are a PHP app's, with what the Go app does not serve
//!   (signing up, email verification, two-factor sign-in, passkeys and
//!   password confirmation) taken out as the kit's own `chisel` takes it out;
//! - route modules shaped as Wayfinder writes them in PHP (`@/actions/…` for
//!   a controller's routes, `@/routes/…` for named ones), from the same
//!   routes, so the pages import them by the same names;
//! - the handlers behind the shell: signing in and out, the dashboard, the
//!   settings, and the props the PHP kit shares with every page.
//!
//! `kit::wire_go` then wires the pages into the shell as `kit::wire` wires
//! them into php-react's.

use super::go::{quote, HEADER};
use super::screens::{has_bell, web_routes, WebRoute, TS_HEADER};
use super::GenFile;
use crate::app::AppManifest;

/// php-react's shell, which go-react does not have, as the kit has it (MIT,
/// shadcn/laravel-starter-kits), by its place under resources/js.
const SHELL: [(&str, &str); 42] = [
    ("components/app-content.tsx", include_str!("kit/shell/components/app-content.tsx")),
    ("components/app-header.tsx", include_str!("kit/shell/components/app-header.tsx")),
    ("components/app-logo-icon.tsx", include_str!("kit/shell/components/app-logo-icon.tsx")),
    ("components/app-logo.tsx", include_str!("kit/shell/components/app-logo.tsx")),
    ("components/app-shell.tsx", include_str!("kit/shell/components/app-shell.tsx")),
    ("components/app-sidebar-header.tsx", include_str!("kit/shell/components/app-sidebar-header.tsx")),
    ("components/app-sidebar.tsx", include_str!("kit/shell/components/app-sidebar.tsx")),
    ("components/appearance-tabs.tsx", include_str!("kit/shell/components/appearance-tabs.tsx")),
    ("components/breadcrumbs.tsx", include_str!("kit/shell/components/breadcrumbs.tsx")),
    ("components/delete-user.tsx", include_str!("kit/shell/components/delete-user.tsx")),
    ("components/heading.tsx", include_str!("kit/shell/components/heading.tsx")),
    ("components/input-error.tsx", include_str!("kit/shell/components/input-error.tsx")),
    ("components/nav-footer.tsx", include_str!("kit/shell/components/nav-footer.tsx")),
    ("components/nav-main.tsx", include_str!("kit/shell/components/nav-main.tsx")),
    ("components/nav-user.tsx", include_str!("kit/shell/components/nav-user.tsx")),
    ("components/password-input.tsx", include_str!("kit/shell/components/password-input.tsx")),
    ("components/text-link.tsx", include_str!("kit/shell/components/text-link.tsx")),
    ("components/user-info.tsx", include_str!("kit/shell/components/user-info.tsx")),
    ("components/user-menu-content.tsx", include_str!("kit/shell/components/user-menu-content.tsx")),
    ("hooks/use-appearance.tsx", include_str!("kit/shell/hooks/use-appearance.tsx")),
    ("hooks/use-current-url.ts", include_str!("kit/shell/hooks/use-current-url.ts")),
    ("hooks/use-initials.tsx", include_str!("kit/shell/hooks/use-initials.tsx")),
    ("hooks/use-mobile-navigation.ts", include_str!("kit/shell/hooks/use-mobile-navigation.ts")),
    ("layouts/app-layout.tsx", include_str!("kit/shell/layouts/app-layout.tsx")),
    ("layouts/app/app-header-layout.tsx", include_str!("kit/shell/layouts/app/app-header-layout.tsx")),
    ("layouts/app/app-sidebar-layout.tsx", include_str!("kit/shell/layouts/app/app-sidebar-layout.tsx")),
    ("layouts/auth-layout.tsx", include_str!("kit/shell/layouts/auth-layout.tsx")),
    ("layouts/auth/auth-card-layout.tsx", include_str!("kit/shell/layouts/auth/auth-card-layout.tsx")),
    ("layouts/auth/auth-simple-layout.tsx", include_str!("kit/shell/layouts/auth/auth-simple-layout.tsx")),
    ("layouts/auth/auth-split-layout.tsx", include_str!("kit/shell/layouts/auth/auth-split-layout.tsx")),
    ("layouts/settings/layout.tsx", include_str!("kit/shell/layouts/settings/layout.tsx")),
    ("pages/auth/login.tsx", include_str!("kit/shell/pages/auth/login.tsx")),
    ("pages/dashboard.tsx", include_str!("kit/shell/pages/dashboard.tsx")),
    ("pages/settings/appearance.tsx", include_str!("kit/shell/pages/settings/appearance.tsx")),
    ("pages/settings/profile.tsx", include_str!("kit/shell/pages/settings/profile.tsx")),
    ("pages/settings/security.tsx", include_str!("kit/shell/pages/settings/security.tsx")),
    ("types/auth.ts", include_str!("kit/shell/types/auth.ts")),
    ("types/global.d.ts", include_str!("kit/shell/types/global.d.ts")),
    ("types/index.ts", include_str!("kit/shell/types/index.ts")),
    ("types/navigation.ts", include_str!("kit/shell/types/navigation.ts")),
    ("types/ui.ts", include_str!("kit/shell/types/ui.ts")),
    ("types/vite-env.d.ts", include_str!("kit/shell/types/vite-env.d.ts")),
];

/// What each file of the shell says of itself, at its top: where it came
/// from, and that it is the app's now. They are all TypeScript.
const SHELL_HEADER: &str = "// Copied from the php-react starter kit by Highlevel. It is yours now:\n// Highlevel wrote it once and will not overwrite it.\n\n";

/// php-react's start, which `kit::wire_go` puts in place of go-react's.
const START: &str = include_str!("kit/shell/app.tsx");

/// The kit's features the Go app does not serve, taken out of the shell.
pub const OFF: [&str; 5] = ["registration", "email-verification", "2fa", "passkeys", "password-confirmation"];

/// The kit's own routes the shell reaches, as php-react and Fortify declare
/// them: verb, path, name, and the controller and method behind it.
const KIT_ROUTES: [(&str, &str, &str, Option<(&str, &str)>); 12] = [
    ("get", "/", "home", None),
    ("get", "/dashboard", "dashboard", None),
    ("get", "/login", "login", Some((FORTIFY_SESSIONS, "create"))),
    ("post", "/login", "login.store", Some((FORTIFY_SESSIONS, "store"))),
    ("post", "/logout", "logout", Some((FORTIFY_SESSIONS, "destroy"))),
    ("get", "/forgot-password", "password.request", Some(("Laravel\\Fortify\\Http\\Controllers\\PasswordResetLinkController", "create"))),
    ("get", "/settings/profile", "profile.edit", Some((PROFILE, "edit"))),
    ("patch", "/settings/profile", "profile.update", Some((PROFILE, "update"))),
    ("delete", "/settings/profile", "profile.destroy", Some((PROFILE, "destroy"))),
    ("get", "/settings/security", "security.edit", Some((SECURITY, "edit"))),
    ("put", "/settings/password", "user-password.update", Some((SECURITY, "update"))),
    ("get", "/settings/appearance", "appearance.edit", None),
];
const FORTIFY_SESSIONS: &str = "Laravel\\Fortify\\Http\\Controllers\\AuthenticatedSessionController";
const PROFILE: &str = "App\\Http\\Controllers\\Settings\\ProfileController";
const SECURITY: &str = "App\\Http\\Controllers\\Settings\\SecurityController";

pub fn generate(app: &AppManifest) -> Vec<GenFile> {
    if app.ui.is_none() {
        return Vec::new();
    }
    let mut files = front(app, ICONS, icons);
    files.push(handlers(app));
    files
}

/// What a port with pages draws in the browser, whatever its language: the
/// TSX library and the pages as PHP's writers write them, php-react's shell
/// and the route modules. Only the brand's icon link differs, as each port's
/// root view has its own templates: it is written at `icons_at` by `icons`,
/// from the Blade include the PHP app has.
pub(super) fn front(app: &AppManifest, icons_at: &str, icons: fn(&str) -> String) -> Vec<GenFile> {
    let Some(ui) = &app.ui else { return Vec::new() };
    let mut files: Vec<GenFile> = Vec::new();
    // What the browser draws, as PHP's writers write it.
    for f in super::screens::generate(app) {
        if f.path == super::brand::ICONS {
            files.push(GenFile { path: icons_at.into(), content: icons(&f.content), ..f });
        } else if f.path.starts_with("resources/js/") || f.path.starts_with("resources/css/") || f.path.starts_with("public/") {
            files.push(f);
        }
    }
    // The kit's shell, once, then the app's.
    for (path, text) in SHELL {
        files.push(GenFile::new(format!("resources/js/{path}"), format!("{SHELL_HEADER}{}", chisel(text, &OFF))).owned().of("ui", "shell"));
    }
    files.extend(route_modules(app, ui.prefix.as_deref()));
    files
}

// ------------------------------------------------------------------ chisel

/// The text without the features that are off, as the kit's `chisel` takes
/// them out: what is between `@chisel-<feature>` and `@end-chisel-<feature>`
/// goes, markers and all, and the markers of a feature that stays go too.
/// A marker on a line of its own takes its line with it.
pub fn chisel(text: &str, off: &[&str]) -> String {
    let mut out = text.to_string();
    while let Some(at) = out.find("@chisel-") {
        let name: String = out[at + "@chisel-".len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        let open = marker(&out, at);
        let end = format!("@end-chisel-{name}");
        let Some(close_at) = out[open.1..].find(&end).map(|i| open.1 + i) else {
            // A marker that is never closed is left as the kit wrote it.
            out.replace_range(at..at + 1, "\u{0}");
            continue;
        };
        let close = marker(&out, close_at);
        if off.contains(&name.as_str()) {
            let (from, to) = (line_start_if_alone(&out, open), line_end_if_alone(&out, close));
            let blank_before = from > 1 && out[..from].ends_with("\n\n");
            let mut cut = to;
            // A block between two blank lines leaves one of them.
            if blank_before && from != open.0 && out[cut..].starts_with('\n') {
                cut += 1;
            }
            out.replace_range(from..cut, "");
            tidy_line(&mut out, from);
        } else {
            let (from, to) = (line_start_if_alone(&out, close), line_end_if_alone(&out, close));
            out.replace_range(from..to, "");
            let (from, to) = (line_start_if_alone(&out, open), line_end_if_alone(&out, open));
            out.replace_range(from..to, "");
            tidy_line(&mut out, from);
        }
    }
    out.replace('\u{0}', "@")
}

/// Where the comment holding a marker starts and ends: `/* @chisel-x */`, or
/// `{/* @chisel-x */}` in JSX.
fn marker(text: &str, at: usize) -> (usize, usize) {
    let mut start = text[..at].rfind("/*").unwrap_or(at);
    let mut end = text[at..].find("*/").map(|i| at + i + 2).unwrap_or(at);
    if text[..start].ends_with('{') && text[end..].starts_with('}') {
        start -= 1;
        end += 1;
    }
    (start, end)
}

fn line_start_if_alone(text: &str, (start, end): (usize, usize)) -> usize {
    let line = text[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let rest = text[end..].find('\n').map(|i| end + i).unwrap_or(text.len());
    if text[line..start].trim().is_empty() && text[end..rest].trim().is_empty() {
        line
    } else {
        start
    }
}

fn line_end_if_alone(text: &str, (start, end): (usize, usize)) -> usize {
    let line = text[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let rest = text[end..].find('\n').map(|i| end + i).unwrap_or(text.len());
    if text[line..start].trim().is_empty() && text[end..rest].trim().is_empty() {
        (rest + 1).min(text.len())
    } else {
        end
    }
}

/// The line a cut ended in, without the spaces it left at its end.
fn tidy_line(text: &mut String, at: usize) {
    let end = text[at..].find('\n').map(|i| at + i).unwrap_or(text.len());
    let start = text[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line = &text[start..end];
    let trimmed = line.trim_end();
    if trimmed.len() != line.len() {
        let cut = start + trimmed.len();
        text.replace_range(cut..end, "");
    }
}

/// php-react's start, for a Go app: its root view loads the stylesheet
/// through it, go-react's own pages (a welcome and an error) are drawn
/// without the shell, and the head go.laravel.com gives a page is kept.
pub fn start() -> String {
    let text = START.replace("case name === 'welcome':", "case name === 'Welcome' || name === 'Error':");
    let text = text.replace("    layout: (name) => {", "    serverHead: true,\n    layout: (name) => {");
    format!("import '../css/app.css';\n{text}")
}

// ------------------------------------------------------------------ brand

/// Where the Go app's root view finds the brand's icon.
pub const ICONS: &str = "resources/views/highlevel/icons.html";

/// The brand's icon link, as the PHP app's Blade include has it.
fn icons(blade: &str) -> String {
    format!("{{{{/* Generated by Highlevel. Do not edit this file. Change the entries in highlevel/ and run `highlevel apply`. */}}}}\n{}", icon_links(blade))
}

/// The links of the PHP app's Blade include, without its comment.
pub(super) fn icon_links(blade: &str) -> String {
    blade.lines().filter(|l| !l.starts_with("{{--")).map(|l| format!("{l}\n")).collect()
}

// ----------------------------------------------------------- route modules

/// A route as a module gives it: its methods, its path and its arguments.
struct Module {
    /// `@/actions/App/…/OrderController` or `@/routes/profile`, under resources/js, without `.ts`.
    path: String,
    /// The name the module's routes go by together, for a controller.
    default: Option<String>,
    routes: Vec<(String, String, String, String)>,
}

/// JavaScript's reserved words, which a route takes as `<name>Method`, as Wayfinder names them.
const RESERVED: [&str; 46] = [
    "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "enum", "export", "extends", "false",
    "finally", "for", "function", "if", "implements", "import", "in", "instanceof", "interface", "let", "new", "null", "package", "private", "protected",
    "public", "return", "static", "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void", "while", "with", "yield",
];

/// The route modules the pages import, as Wayfinder writes them for the
/// PHP app: every controller's routes under `@/actions`, and the kit's
/// named routes under `@/routes`, with the runtime they share.
fn route_modules(app: &AppManifest, prefix: Option<&str>) -> Vec<GenFile> {
    let base = prefix.map(|p| format!("/{p}")).unwrap_or_default();
    // Every route with a controller and a method, as (class, method, verb, url).
    let mut actions: Vec<(String, String, String, String)> = web_routes(app)
        .iter()
        .filter_map(|r: &WebRoute| r.method.as_ref().map(|m| (r.class.clone(), m.clone(), r.verb.clone(), format!("{base}/{}", r.path))))
        .collect();
    actions.extend(KIT_ROUTES.iter().filter_map(|(verb, path, _, to)| to.map(|(class, method)| (class.to_string(), method.to_string(), verb.to_string(), path.to_string()))));
    let mut modules: Vec<Module> = Vec::new();
    for (class, method, verb, url) in actions {
        let path = format!("actions/{}", class.replace('\\', "/"));
        let i = match modules.iter().position(|m| m.path == path) {
            Some(i) => i,
            None => {
                let short = class.rsplit('\\').next().unwrap_or(&class).to_string();
                modules.push(Module { path, default: Some(short), routes: Vec::new() });
                modules.len() - 1
            }
        };
        // A method reached by two routes is the first one's, as Wayfinder has it in a module.
        if !modules[i].routes.iter().any(|r| r.0 == method) {
            modules[i].routes.push((method, verb, url, class.clone()));
        }
    }
    for (verb, path, name, _) in KIT_ROUTES {
        let (dir, last) = match name.rsplit_once('.') {
            Some((dir, last)) => (format!("routes/{}", dir.replace('.', "/")), last),
            None => ("routes".to_string(), name),
        };
        let file = format!("{dir}/index");
        let i = match modules.iter().position(|m| m.path == file) {
            Some(i) => i,
            None => {
                modules.push(Module { path: file, default: None, routes: Vec::new() });
                modules.len() - 1
            }
        };
        modules[i].routes.push((last.to_string(), verb.to_string(), path.to_string(), name.to_string()));
    }
    let mut files = vec![GenFile::new("resources/js/wayfinder/index.ts", format!("{TS_HEADER}{WAYFINDER}")).of("ui", "routes")];
    for m in &modules {
        files.push(GenFile::new(format!("resources/js/{}.ts", m.path), module(m)).of("ui", "routes"));
    }
    files
}

/// The names of a path's arguments: `record` in `/orders/{record}`.
fn params(url: &str) -> Vec<String> {
    url.split('{').skip(1).filter_map(|s| s.split_once('}')).map(|(name, _)| name.trim_end_matches('?').to_string()).collect()
}

fn module(m: &Module) -> String {
    let mut body = String::new();
    let mut names: Vec<(String, String)> = Vec::new();
    for (name, verb, url, about) in &m.routes {
        let methods = if verb == "get" { "['get', 'head']".to_string() } else { format!("['{verb}']") };
        let args = params(url);
        let call = if args.is_empty() {
            format!("route({methods}, '{url}')")
        } else {
            format!("route({methods}, '{url}', [{}])", args.iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(", "))
        };
        let what = match &m.default {
            Some(short) => format!("{short}::{name}"),
            None => format!("`{about}`"),
        };
        body.push_str(&format!("\n/** `{} {url}`: {what}. */\n", verb.to_uppercase()));
        if RESERVED.contains(&name.as_str()) {
            let local = format!("{name}Method");
            body.push_str(&format!("const {local} = {call};\nexport {{ {local} as {name} }};\n"));
            names.push((name.clone(), local));
        } else {
            body.push_str(&format!("export const {name} = {call};\n"));
            names.push((name.clone(), name.clone()));
        }
    }
    if let Some(short) = &m.default {
        let fields: String = names.iter().map(|(name, local)| if name == local { format!("    {name},\n") } else { format!("    {name}: {local},\n") }).collect();
        body.push_str(&format!("\nconst {short} = {{\n{fields}}};\n\nexport default {short};\n"));
    }
    format!("{TS_HEADER}import {{ route }} from '@/wayfinder';\n{body}")
}

/// What the route modules share: Wayfinder's runtime, as it is in a PHP
/// app, and the routes made from a path.
const WAYFINDER: &str = r#"// The routes the pages reach, as Laravel's Wayfinder writes them for the PHP
// app: a route's address, with its arguments and a query, the method it is
// sent with, and the form that sends it.

export type QueryParams = Record<
    string,
    | string
    | number
    | boolean
    | string[]
    | null
    | undefined
    | Record<string, string | number | boolean>
>;

export type Method =
    | 'get'
    | 'post'
    | 'put'
    | 'delete'
    | 'patch'
    | 'head'
    | 'options';

export type RouteDefinition<TMethod extends Method | Method[]> = {
    url: string;
} & (TMethod extends Method[] ? { methods: TMethod } : { method: TMethod });

export type RouteFormDefinition<TMethod extends Method> = {
    action: string;
    method: TMethod;
};

export type RouteQueryOptions = {
    query?: QueryParams;
    mergeQuery?: QueryParams;
};

type Value = string | number;

/** A route's arguments: one value, the values in order, or each by name. */
export type RouteArguments =
    | Value
    | Value[]
    | Record<string, Value | { id: Value }>;

let urlDefaults: Record<string, unknown> = {};

export const setUrlDefaults = (params: Record<string, unknown>): void => {
    urlDefaults = params;
};

export const addUrlDefault = (
    key: string,
    value: string | number | boolean,
): void => {
    urlDefaults[key] = value;
};

export const applyUrlDefaults = <T extends Record<string, unknown> | undefined>(
    existing: T,
): T => {
    const out: Record<string, unknown> = { ...existing };

    for (const key in urlDefaults) {
        if (out[key] === undefined && urlDefaults[key] !== undefined) {
            out[key] = urlDefaults[key];
        }
    }

    return out as T;
};

const text = (value: string | number | boolean): string => {
    if (value === true) {
        return '1';
    }

    if (value === false) {
        return '0';
    }

    return value.toString();
};

export const queryParams = (options?: RouteQueryOptions): string => {
    if (!options || (!options.query && !options.mergeQuery)) {
        return '';
    }

    const query = options.query ?? options.mergeQuery ?? {};
    const merging = options.mergeQuery !== undefined;
    const params = new URLSearchParams(
        merging && typeof window !== 'undefined' ? window.location.search : '',
    );

    for (const key in query) {
        const value = query[key];

        if (value === undefined || value === null) {
            params.delete(key);
        } else if (Array.isArray(value)) {
            params.delete(`${key}[]`);
            value.forEach((item) => params.append(`${key}[]`, item));
        } else if (typeof value === 'object') {
            for (const name of [...params.keys()]) {
                if (name.startsWith(`${key}[`)) {
                    params.delete(name);
                }
            }

            for (const inner in value) {
                params.set(`${key}[${inner}]`, text(value[inner]));
            }
        } else {
            params.set(key, text(value));
        }
    }

    const out = params.toString();

    return out.length > 0 ? `?${out}` : '';
};

type Methods = readonly [Method, ...Method[]];

/** What a form sends a route with: GET for a read, POST for the rest. */
type FormMethod<M extends Method> = M extends 'get' | 'head' ? 'get' : 'post';

type Bare = [options?: RouteQueryOptions];

type Bound = [args: RouteArguments, options?: RouteQueryOptions];

export type Route<M extends Methods, A extends unknown[]> = {
    (...args: A): RouteDefinition<M[0]>;
    definition: { methods: M; url: string };
    url: (...args: A) => string;
    form: ((...args: A) => RouteFormDefinition<FormMethod<M[0]>>) & {
        [K in M[number]]: (...args: A) => RouteFormDefinition<FormMethod<K>>;
    };
} & { [K in M[number]]: (...args: A) => RouteDefinition<K> };

/** A path with its arguments in it. */
const filled = (
    url: string,
    names: readonly string[],
    args?: RouteArguments,
): string => {
    if (names.length === 0) {
        return url;
    }

    let given: Record<string, unknown> = {};

    if (typeof args === 'string' || typeof args === 'number') {
        given = { [names[0]]: args };
    } else if (Array.isArray(args)) {
        names.forEach((name, i) => {
            given[name] = args[i];
        });
    } else if (args) {
        given = { ...args };
    }

    given = applyUrlDefaults(given);

    let out = url;

    for (const name of names) {
        const value = given[name];
        const plain =
            typeof value === 'object' && value !== null && 'id' in value
                ? (value as { id: Value }).id
                : value;
        const shown =
            plain === undefined || plain === null ? '' : String(plain);

        out = out.replace(`{${name}}`, shown).replace(`{${name}?}`, shown);
    }

    return out.replace(/\/+$/, '');
};

/** A route: called, it is its address and method, as Inertia takes them. */
export function route<const M extends Methods>(
    methods: M,
    url: string,
): Route<M, Bare>;
export function route<const M extends Methods>(
    methods: M,
    url: string,
    names: readonly string[],
): Route<M, Bound>;
export function route(
    methods: Methods,
    url: string,
    names: readonly string[] = [],
): unknown {
    const split = (
        args: unknown[],
    ): [RouteArguments | undefined, RouteQueryOptions | undefined] =>
        names.length === 0
            ? [undefined, args[0] as RouteQueryOptions | undefined]
            : [
                  args[0] as RouteArguments,
                  args[1] as RouteQueryOptions | undefined,
              ];
    const address = (...args: unknown[]): string => {
        const [given, options] = split(args);

        return filled(url, names, given) + queryParams(options);
    };
    // A form sends only GET and POST: any other method goes in `_method`.
    const spoofed = (method: Method, args: unknown[]): string => {
        const [given, options] = split(args);
        const key = options?.mergeQuery ? 'mergeQuery' : 'query';

        return (
            filled(url, names, given) +
            queryParams({
                [key]: {
                    _method: method.toUpperCase(),
                    ...(options?.query ?? options?.mergeQuery ?? {}),
                },
            })
        );
    };
    const form =
        (method: Method) =>
        (...args: unknown[]) =>
            method === 'get' || method === 'post'
                ? { action: address(...args), method }
                : {
                      action: spoofed(method, args),
                      method: method === 'head' ? 'get' : 'post',
                  };
    const call =
        (method: Method) =>
        (...args: unknown[]) => ({ url: address(...args), method });

    return Object.assign(
        call(methods[0]),
        Object.fromEntries(methods.map((method) => [method, call(method)])),
        {
            definition: { methods, url },
            url: address,
            form: Object.assign(
                form(methods[0]),
                Object.fromEntries(
                    methods.map((method) => [method, form(method)]),
                ),
            ),
        },
    );
}
"#;

// ---------------------------------------------------------------- handlers

/// The handlers behind the shell, and the props it reads on every page.
fn handlers(app: &AppManifest) -> GenFile {
    let ui = app.ui.as_ref();
    let look = ui.map(|u| &u.appearance);
    let modes: Vec<String> = look.map(|l| l.modes().iter().map(|m| quote(m)).collect()).unwrap_or_default();
    let start = look.map(|l| quote(l.start())).unwrap_or_else(|| quote("system"));
    let bell = if has_bell(app) {
        "\tif user != nil {\n\t\tto := user.Notified()\n\t\tinertia.Share(r, \"notifications\", inertia.Lazy(func(context.Context) (any, error) {\n\t\t\treturn highlevel.BellCount(r, &to), nil\n\t\t}))\n\t} else {\n\t\tinertia.Share(r, \"notifications\", nil)\n\t}\n"
    } else {
        ""
    };
    let context = if bell.is_empty() { "" } else { "\t\"context\"\n" };
    let content = format!(
        r#"{HEADER}package shell

import (
{context}	"errors"
	"slices"
	"strings"

	"go.laravel.com/auth"
	"go.laravel.com/db"
	"go.laravel.com/hash"
	"go.laravel.com/inertia"
	"go.laravel.com/model"
	"go.laravel.com/rate"
	"go.laravel.com/validation/rule"
	"go.laravel.com/web"

	"app/internal/highlevel"
	"app/models"
)

// The starter kit's shell around the app's pages, as the PHP kit serves it
// with Fortify: signing in and out, the dashboard, and the settings of a
// profile, a password and light and dark. Signing up, email verification,
// two-factor sign-in and passkeys, which the PHP kit also has, are not served.

// Share gives every page what the shell reads, as the PHP kit shares it: the
// user signed in, whether the sidebar is open{bell_said}. The root view is
// given the mode the page opens in.
type Share struct{{}}

func (Share) Handle(r *web.Request, next web.Next) *web.Response {{
	user := models.CurrentUser(r)
	inertia.Share(r, "auth.user", user)
	open := true
	if cookie, err := r.Cookie("sidebar_state"); err == nil {{
		open = cookie.Value == "true"
	}}
	inertia.Share(r, "sidebarOpen", open)
{bell}	appearance := {start}
	if cookie, err := r.Cookie("appearance"); err == nil && slices.Contains(modes, cookie.Value) {{
		appearance = cookie.Value
	}}
	inertia.ViewData(r, "appearance", appearance)
	return next(r)
}}

// modes are the modes the app has (highlevel/ui.json).
var modes = []string{{{modes}}}

// Dashboard is the page a user lands on once signed in.
func Dashboard(r *web.Request) *web.Response {{
	return inertia.Render("dashboard")
}}

// Login is the page to sign in on.
func Login(r *web.Request) *web.Response {{
	return inertia.Render("auth/login", inertia.Props{{
		"canResetPassword": false,
		"status":           r.Session().Get("status"),
	}})
}}

type signIn struct {{
	Email    string `json:"email" transform:"lowercase"`
	Password string `json:"password"`
	Remember bool   `json:"remember"`
}}

// SignIn signs a user in, five tries a minute for an address from one
// place, as Fortify allows them.
func SignIn(r *web.Request) *web.Response {{
	var form signIn
	err := r.ValidateInto(&form,
		rule.Field(&form.Email, rule.Required),
		rule.Field(&form.Password, rule.Required),
	)
	if err != nil {{
		return web.Fail(err)
	}}
	limit := rate.PerMinute(5)
	key := "login:" + strings.ToLower(form.Email) + "|" + r.IP()
	if _, err := rate.Check(r, key, limit); err != nil {{
		if tooMany, ok := errors.AsType[*rate.TooManyAttemptsError](err); ok {{
			return web.Fail(tooMany.On("email", "Too many login attempts. Please try again in :seconds seconds."))
		}}
		return web.Fail(err)
	}}
	if err := auth.Attempt(r, form.Email, form.Password, form.Remember); err != nil {{
		_ = rate.Hit(r, key, limit)
		return web.Fail(err)
	}}
	_ = rate.Clear(r, key)
	return auth.RedirectIntendedRoute("dashboard")
}}

// SignOut signs the user out.
func SignOut(r *web.Request) *web.Response {{
	if err := auth.Logout(r); err != nil {{
		return web.Fail(err)
	}}
	inertia.ClearHistory(r)
	return web.Redirect("/")
}}

// EditProfile is the page of the user's name and email address.
func EditProfile(r *web.Request) *web.Response {{
	return inertia.Render("settings/profile", inertia.Props{{
		"mustVerifyEmail": true,
		"status":          r.Session().Get("status"),
	}})
}}

// UpdateProfile changes the user's name and email address. A new address
// is not verified yet.
func UpdateProfile(r *web.Request) *web.Response {{
	user := models.CurrentUser(r)
	var form struct {{
		Name  string `json:"name"`
		Email string `json:"email" transform:"lowercase"`
	}}
	err := r.ValidateInto(&form,
		rule.Field(&form.Name, rule.Required, rule.Max(255)),
		rule.Field(&form.Email, rule.Required, rule.Email, rule.Max(255), model.Unique[models.User]().Ignore(user)),
	)
	if err != nil {{
		return web.Fail(err)
	}}
	values := db.Values{{"name": form.Name, "email": form.Email}}
	if form.Email != user.Email {{
		values["email_verified_at"] = nil
	}}
	if err := model.Update(r, user, values); err != nil {{
		return web.Fail(err)
	}}
	highlevel.Toast(r, "success", "Profile updated.")
	return web.RedirectRoute("profile.edit")
}}

// DestroyProfile deletes the user, once they give their password, and
// signs them out.
func DestroyProfile(r *web.Request) *web.Response {{
	user := models.CurrentUser(r)
	var form struct {{
		Password string `json:"password"`
	}}
	if err := r.ValidateInto(&form, rule.Field(&form.Password, rule.Required, auth.CurrentPassword)); err != nil {{
		return web.Fail(err)
	}}
	if err := auth.Logout(r); err != nil {{
		return web.Fail(err)
	}}
	if err := model.Delete(r, user); err != nil {{
		return web.Fail(err)
	}}
	return web.Redirect("/")
}}

// EditSecurity is the page of the user's password.
func EditSecurity(r *web.Request) *web.Response {{
	return inertia.Render("settings/security", inertia.Props{{
		"passwordRules": "minlength: 8;",
	}})
}}

// UpdatePassword changes the user's password, once they give the one they have.
func UpdatePassword(r *web.Request) *web.Response {{
	var form struct {{
		CurrentPassword string `json:"current_password"`
		Password        string `json:"password"`
	}}
	err := r.ValidateInto(&form,
		rule.Field(&form.CurrentPassword, rule.Required, auth.CurrentPassword),
		rule.Field(&form.Password, rule.Required, rule.Min(8), hash.Password, rule.Confirmed),
	)
	if err != nil {{
		return web.Fail(err)
	}}
	if err := auth.UpdatePassword(r, form.Password); err != nil {{
		return web.Fail(err)
	}}
	highlevel.Toast(r, "success", "Password updated.")
	return web.Back()
}}

// EditAppearance is the page of light and dark.
func EditAppearance(r *web.Request) *web.Response {{
	return inertia.Render("settings/appearance")
}}
"#,
        modes = modes.join(", "),
        bell_said = if has_bell(app) { ", and how many of the user's\n// notifications are unread, for the bell" } else { "" },
    );
    GenFile::new("handlers/web/shell/shell_gen.go", content).of("ui", "shell")
}

/// The shell's routes, as php-react and Fortify name them, for `HighlevelWeb`.
pub fn shell_routes() -> &'static str {
    "\n\t// The starter kit's shell, as the PHP kit serves it: signing in and out,\n\t// the dashboard and the settings.\n\tguests := route.Middleware(auth.RedirectIfAuthenticated{})\n\tguests.Get(\"/login\", shell.Login).Name(\"login\")\n\tguests.Post(\"/login\", shell.SignIn).Name(\"login.store\")\n\tsignedIn := route.Middleware(auth.Authenticate{})\n\tsignedIn.Post(\"/logout\", shell.SignOut).Name(\"logout\")\n\tsignedIn.Redirect(\"/settings\", \"/settings/profile\")\n\tsignedIn.Get(\"/settings/profile\", shell.EditProfile).Name(\"profile.edit\")\n\tsignedIn.Patch(\"/settings/profile\", shell.UpdateProfile).Name(\"profile.update\")\n\tverified := route.Middleware(auth.Authenticate{}, auth.RequireVerifiedEmail{})\n\tverified.Get(\"/dashboard\", shell.Dashboard).Name(\"dashboard\")\n\tverified.Delete(\"/settings/profile\", shell.DestroyProfile).Name(\"profile.destroy\")\n\tverified.Get(\"/settings/security\", shell.EditSecurity).Name(\"security.edit\")\n\tverified.Put(\"/settings/password\", shell.UpdatePassword).Middleware(middleware.ThrottlePerMinute(6)).Name(\"user-password.update\")\n\tverified.Get(\"/settings/appearance\", shell.EditAppearance).Name(\"appearance.edit\")\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feature_that_is_off_goes_with_its_markers_and_one_that_stays_keeps_its_code() {
        let text = "import a from 'a';\n/* @chisel-passkeys */\nimport b from 'b';\n/* @end-chisel-passkeys */\n\nexport default function X() {\n    return (\n        <>\n            <A />\n\n            {/* @chisel-passkeys */}\n            <B />\n            {/* @end-chisel-passkeys */}\n\n            {/* @chisel-registration */}\n            <C />\n            {/* @end-chisel-registration */}\n        </>\n    );\n}\n";
        let out = chisel(text, &["passkeys"]);
        assert_eq!(out, "import a from 'a';\n\nexport default function X() {\n    return (\n        <>\n            <A />\n\n            <C />\n        </>\n    );\n}\n");
    }

    #[test]
    fn a_feature_inside_a_line_goes_with_what_is_between_its_markers() {
        let text = "type Props = {\n    passwordRules: string;\n} /* @chisel-passkeys */ & ManagePasskeysProps /* @end-chisel-passkeys */ /* @chisel-2fa */ &\n    ManageTwoFactorProps; /* @end-chisel-2fa */\n\nexport default 1;\n";
        assert_eq!(chisel(text, &["passkeys", "2fa"]), "type Props = {\n    passwordRules: string;\n}\n\nexport default 1;\n");
    }

    #[test]
    fn each_file_of_the_shell_says_where_it_came_from_and_whose_it_is() {
        let mut app = AppManifest::default();
        app.ui = Some(serde_json::from_value(serde_json::json!({ "kit": "react", "api": "v1" })).unwrap());
        let shell: Vec<GenFile> = front(&app, ICONS, icons).into_iter().filter(|f| f.owned).collect();
        assert_eq!(shell.len(), SHELL.len());
        for f in shell {
            assert!(f.path.ends_with(".ts") || f.path.ends_with(".tsx"), "{}: a header in another language", f.path);
            assert!(f.content.starts_with("// Copied from the php-react starter kit by Highlevel. It is yours now:\n"), "{}", f.path);
            assert!(f.content.contains("will not overwrite it"), "{}", f.path);
            // Not taken for a file Highlevel writes each time.
            assert_eq!(crate::project::without_header(&f.content), f.content, "{}", f.path);
        }
    }

    #[test]
    fn the_shell_has_no_feature_the_go_app_does_not_serve() {
        for (path, text) in SHELL {
            let out = chisel(text, &OFF);
            assert!(!out.contains("chisel"), "{path} still has a marker");
            for gone in ["passkey", "two-factor", "TwoFactor", "@/routes/verification", "@/routes/register", "register()"] {
                assert!(!out.contains(gone), "{path} still has {gone}");
            }
        }
    }

    #[test]
    fn a_route_module_names_its_routes_as_wayfinder_does() {
        let m = Module {
            path: "actions/App/Http/Controllers/Web/Pages/OverviewController".into(),
            default: Some("OverviewController".into()),
            routes: vec![
                ("show".into(), "get".into(), "/overview".into(), String::new()),
                ("import".into(), "post".into(), "/overview/import/{block}".into(), String::new()),
            ],
        };
        let out = module(&m);
        assert!(out.contains("export const show = route(['get', 'head'], '/overview');\n"), "{out}");
        assert!(out.contains("const importMethod = route(['post'], '/overview/import/{block}', ['block']);\nexport { importMethod as import };\n"), "{out}");
        assert!(out.ends_with("const OverviewController = {\n    show,\n    import: importMethod,\n};\n\nexport default OverviewController;\n"), "{out}");
    }

    /// Every word Wayfinder takes as `<name>Method`, to the end of its list:
    /// an invoice's `void` endpoint is a route the pages build.
    #[test]
    fn a_route_named_as_any_reserved_word_is_renamed() {
        for word in ["true", "try", "typeof", "var", "void", "while", "with", "yield"] {
            assert!(RESERVED.contains(&word), "{word}");
        }
        let m = Module {
            path: "actions/App/Domains/Invoices/Http/Controllers/Web/InvoiceController".into(),
            default: Some("InvoiceController".into()),
            routes: vec![("void".into(), "post".into(), "/invoices/{record}/void".into(), String::new())],
        };
        let out = module(&m);
        assert!(out.contains("const voidMethod = route(['post'], '/invoices/{record}/void', ['record']);\nexport { voidMethod as void };\n"), "{out}");
        assert!(!out.contains("export const void"), "{out}");
    }
}
