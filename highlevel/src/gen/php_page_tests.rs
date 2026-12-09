//! The pages, as PHPUnit tests of the generated app.
//!
//! Each page is held to its dry run, `highlevel page data`, played from the
//! same records at the same moment: a smaller sample than the dry run's, more
//! than an action's tests start from. A guest is let in nowhere; each user
//! opens it or is refused as the dry run says; and for each user it opens
//! for, the record it shows and what each block reads are what the dry run
//! shows and reads, a block the user may not see reading nothing. Each table
//! is read each way it can be (each sort, a search, each filter, view and
//! grouping, a second page), and holds the records the dry run holds, in its
//! order.

use super::pages::{php, place};
use super::php::{model_class, q, HEADER};
use super::php_fn_tests::{method_name, models_of, rows_of, short, table_php};
use super::GenFile;
use crate::app::AppManifest;
use crate::dry::page::{page_data, PageScenario};
use crate::pages::PageInfo;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

const USER: &str = "User";

pub fn generate(app: &AppManifest) -> Vec<GenFile> {
    if app.pages.is_empty() {
        return Vec::new();
    }
    let mut files = vec![base(app)];
    let mut taken = BTreeSet::new();
    // The records every page's tests start from, made once.
    let records = crate::dry::page::test_records(app);
    for page in &app.pages {
        // `Order.list` is `OrderListTest`.
        let stem: String = page.name.split('.').map(|part| {
            let mut chars = part.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        }).collect();
        let mut class = format!("{stem}Test");
        let mut n = 2;
        while !taken.insert(class.clone()) {
            class = format!("{stem}{n}Test");
            n += 1;
        }
        files.push(page_file(app, page, &class, &records).of("pages", &page.name));
    }
    files
}

fn base(app: &AppManifest) -> GenFile {
    let user = model_class(app, USER);
    let mut uses: BTreeSet<String> = ["App\\Http\\Middleware\\HandleInertiaRequests", "Illuminate\\Http\\Request", "Illuminate\\Testing\\TestResponse"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    uses.insert(user.clone());
    // More records than an action's tests start from: what a block counts tells them apart.
    let records = crate::dry::page::test_records(app);
    let records = records.as_object().cloned().unwrap_or_default();
    let sample = crate::dry::sample_records(app);
    let sample = sample.as_object().cloned().unwrap_or_default();
    let mut tables = String::new();
    for model in models_of(app) {
        let rows = rows_of(&records, &model);
        if rows == rows_of(&sample, &model) {
            continue;
        }
        let class = model_class(app, &model);
        uses.insert(class.clone());
        tables.push_str(&table_php(app, &model, &class, &rows, "        "));
    }
    let uses: String = uses.iter().map(|u| format!("use {u};\n")).collect();
    // Only an app with a page open to anyone asks for one without signing in.
    let visitor = if app.pages.iter().any(PageInfo::is_public) { VISITOR } else { "" };
    let content = format!(
        r#"{HEADER}namespace Tests\Feature\Highlevel;

{uses}
/**
 * What the tests of pages start from: the records the dry run of a page
 * starts from, at its moment. A page is asked for as the browser asks for it
 * once the app is loaded, and a block's records as the block asks for them.
 */
abstract class PageTestCase extends DryRunTestCase
{{
    /** The records the tests of pages start from: the dry run's sample of a page, smaller. */
    protected const RECORDS = [
{tables}    ];

    /**
     * That a page opens for some users and is refused to the others, its blocks with it.
     *
     * @param  array<int, bool>  $users
     * @param  list<string>  $blocks
     */
    protected function assertOpensFor(string $url, string $component, array $users, array $blocks): void
    {{
        foreach ($users as $id => $opens) {{
            $this->actingAs({short}::query()->findOrFail($id));
            $response = $this->page($url);
            $status = $response->status();
            if ($opens) {{
                $this->check($status === 200, "{{$url}} answered {{$status}} to user #{{$id}}, where it was to open.");
                $this->check($response->json('component') === $component, "{{$url}} drew ".$this->shown($response->json('component')).", where {{$component}} was expected.");

                continue;
            }}
            $this->check($status === 403, "{{$url}} answered {{$status}} to user #{{$id}}, where it was to refuse (403).");
            foreach ($blocks as $block) {{
                $status = $this->getJson($block)->status();
                $this->check($status === 403, "{{$block}} answered {{$status}} to user #{{$id}}, where it was to refuse (403).");
            }}
        }}
    }}

{visitor}    /** That a record's page shows what its dry run shows of the record. */
    protected function assertShows(string $url, mixed $record): void
    {{
        $response = $this->page($url);
        $this->check($response->status() === 200, "{{$url}} answered {{$response->status()}}.");
        $got = $this->plain($response->json('props.record'));
        $this->check($this->fits($record, $got), "{{$url}} showed ".$this->shown($got).', where '.$this->shown($record).' was expected.');
    }}

    /** That a block reads what its dry run reads. */
    protected function assertReads(string $url, mixed $want): void
    {{
        $response = $this->getJson($url);
        $this->check($response->status() === 200, "{{$url}} answered {{$response->status()}}.");
        $got = $this->plain($response->json());
        $this->check($this->fits($want, $got), "{{$url}} read ".$this->shown($got).', where '.$this->shown($want).' was expected.');
    }}

    /**
     * That a table, asked this way, holds the records the dry run holds, in
     * its order, of as many, and what else is given as the dry run gives it.
     *
     * @param  list<int>  $ids
     * @param  array<string, mixed>  $also
     */
    protected function assertRows(string $url, int $total, array $ids, array $also = []): void
    {{
        $response = $this->getJson($url);
        $this->check($response->status() === 200, "{{$url}} answered {{$response->status()}}.");
        $this->check($response->json('total') === $total, "{{$url}} counted ".$this->shown($response->json('total')).", where {{$total}} was expected.");
        $got = array_column($response->json('rows') ?? [], 'id');
        $this->check($got === $ids, "{{$url}} read the records ".$this->shown($got).', where '.$this->shown($ids).' were expected.');
        foreach ($also as $key => $want) {{
            $read = $this->plain($response->json($key));
            $this->check($this->fits($want, $read), "{{$url}} gave the {{$key}} ".$this->shown($read).', where '.$this->shown($want).' was expected.');
        }}
    }}

    /** That a block the user may not see reads nothing. */
    protected function assertHidden(string $url): void
    {{
        $response = $this->getJson($url);
        $this->check($response->status() === 200, "{{$url}} answered {{$response->status()}}.");
        $this->check(empty($response->json()), "{{$url}} read ".$this->shown($response->json()).', where the block was to be hidden.');
    }}

    /** A page as the browser asks for it once the app is loaded: what it draws, as JSON. */
    private function page(string $url): TestResponse
    {{
        $headers = ['X-Inertia' => 'true'];
        // The version the app's assets are at, so the page is not sent to be loaded again.
        if (class_exists(HandleInertiaRequests::class)) {{
            $headers['X-Inertia-Version'] = (string) app(HandleInertiaRequests::class)->version(Request::create($url));
        }}

        return $this->get($url, $headers);
    }}
}}
"#,
        short = short(&user),
    );
    GenFile::new("tests/Feature/Highlevel/PageTestCase.php", content)
}

/// What a page open to anyone is held to, for a visitor who is not signed in.
const VISITOR: &str = r#"    /** That a page open to anyone opens for a visitor who is not signed in. */
    protected function assertOpensForAnyone(string $url, string $component): void
    {
        $response = $this->page($url);
        $status = $response->status();
        $this->check($status === 200, "{$url} answered {$status} to a visitor, where it was to open.");
        $this->check($response->json('component') === $component, "{$url} drew ".$this->shown($response->json('component')).", where {$component} was expected.");
    }

"#;

/// The dry run of a page, from the sample records at the moment tests are played.
fn read(app: &AppManifest, page: &PageInfo, who: Option<String>, records: &Value) -> Result<Value, String> {
    let scenario = PageScenario {
        page: page.name.clone(),
        who,
        records: Some(records.clone()),
        now: Some(crate::dry::TEST_MOMENT.to_string()),
        ..PageScenario::default()
    };
    page_data(app, &scenario)
}

fn page_file(app: &AppManifest, page: &PageInfo, class: &str, records: &Value) -> GenFile {
    let mut uses: BTreeSet<String> = BTreeSet::new();
    uses.insert("Tests\\Feature\\Highlevel\\PageTestCase".into());
    let component = place(app, page).map(|p| p.page).unwrap_or_default();
    let moment = q(crate::dry::TEST_MOMENT);
    let mut taken = BTreeSet::new();
    let mut methods: Vec<String> = Vec::new();

    let first = read(app, page, None, records);
    let url = first.as_ref().ok().and_then(|f| f["url"].as_str()).unwrap_or_default().to_string();
    match &first {
        Err(message) => methods.push(format!(
            "    /** {} */\n    public function test_its_dry_run_plays(): void\n    {{\n        $this->fail({});\n    }}\n",
            page.name,
            q(&format!("It cannot be played: {message}"))
        )),
        Ok(first) => {
            // Who may open it: every user of the sample, as its dry run says.
            let users: Vec<(u64, String)> = first["scenario"]["users"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|u| Some((u["id"].as_u64()?, u["name"].as_str()?.to_string())))
                .collect();
            let blocks: Vec<String> = page.server_blocks().iter().filter_map(|b| b["id"].as_str()).map(|id| format!("{url}/data/{id}")).collect();
            let mut opened: Vec<(u64, String, Value)> = Vec::new();
            let mut opens = Map::new();
            for (id, name) in &users {
                match read(app, page, Some(id.to_string()), records) {
                    Ok(seen) => {
                        let open = seen["opens"] == true;
                        opens.insert(id.to_string(), json!(open));
                        if open {
                            opened.push((*id, name.clone(), seen));
                        }
                    }
                    Err(_) => {
                        opens.insert(id.to_string(), json!(false));
                    }
                }
            }
            // A visitor who is not signed in is let in only by a page open to anyone.
            let mut body = if page.is_public() {
                format!("        $this->startFrom({moment}, self::RECORDS);\n\n        $this->assertOpensForAnyone({}, {});\n", q(&url), q(&component))
            } else {
                format!("        $this->startFrom({moment}, self::RECORDS);\n\n        $this->getJson({})->assertUnauthorized();\n", q(&url))
            };
            for block in blocks.iter().filter(|_| !page.is_public()) {
                body.push_str(&format!("        $this->getJson({})->assertUnauthorized();\n", q(block)));
            }
            let listed: Vec<String> = opens.iter().map(|(id, open)| format!("{id} => {open}")).collect();
            let blocks_php: Vec<String> = blocks.iter().map(|b| q(b)).collect();
            let call = format!("        $this->assertOpensFor({}, {}, [{}], [{}]);\n", q(&url), q(&component), listed.join(", "), blocks_php.join(", "));
            body.push_str(&if call.len() > 120 {
                format!(
                    "        $this->assertOpensFor(\n            {},\n            {},\n            [{}],\n            {},\n        );\n",
                    q(&url),
                    q(&component),
                    listed.join(", "),
                    php(&Value::from(blocks.clone()), 3, 12)
                )
            } else {
                call
            });
            let rule = first["for"].as_str().unwrap_or_default();
            let said = if page.is_public() { "Anyone opens it, signed in or not.".to_string() } else { format!("A guest is let in nowhere; a user as the page's rule says: {}.", rule.replace("*/", "* /")) };
            methods.push(format!("    /** {said} */\n    public function {}(): void\n    {{\n{body}    }}\n", method_name("who may open it", &mut taken)));

            // What a visitor sees of a page open to anyone: each block as its model's policy lets a guest read it.
            let visitor = if page.is_public() { read(app, page, Some("guest".into()), records).ok() } else { None };
            if let Some(seen) = visitor.filter(|seen| seen["opens"] == true && seen["blocks"].as_object().is_some_and(|b| !b.is_empty())) {
                let mut body = format!("        $this->startFrom({moment}, self::RECORDS);\n\n");
                for (block, read) in seen["blocks"].as_object().into_iter().flatten() {
                    let address = q(&format!("{url}/data/{block}"));
                    if read.get("hidden").is_some() {
                        body.push_str(&format!("        $this->assertHidden({address});\n"));
                        continue;
                    }
                    let start = format!("        $this->assertReads({address}, ");
                    body.push_str(&format!("{start}{});\n", php(&read["data"], 2, start.len())));
                }
                methods.push(format!(
                    "    /** What a visitor sees, signed in as nobody: what the dry run reads for a guest. */\n    public function {}(): void\n    {{\n{body}    }}\n",
                    method_name("what a visitor sees", &mut taken)
                ));
            }

            // What each user it opens for sees: the record, and each block's records.
            let user_class = model_class(app, USER);
            for (id, name, seen) in &opened {
                let reading = seen["blocks"].as_object().is_some_and(|b| !b.is_empty());
                if !reading && seen["record"].is_null() {
                    continue;
                }
                uses.insert(user_class.clone());
                let mut body = format!("        $this->startFrom({moment}, self::RECORDS);\n        $this->actingAs({}::query()->findOrFail({id}));\n\n", short(&user_class));
                if !seen["record"].is_null() {
                    let start = format!("        $this->assertShows({}, ", q(&url));
                    body.push_str(&format!("{start}{});\n", php(&seen["record"], 2, start.len())));
                }
                for (block, read) in seen["blocks"].as_object().into_iter().flatten() {
                    let address = q(&format!("{url}/data/{block}"));
                    if read.get("hidden").is_some() {
                        body.push_str(&format!("        $this->assertHidden({address});\n"));
                        continue;
                    }
                    let start = format!("        $this->assertReads({address}, ");
                    body.push_str(&format!("{start}{});\n", php(&read["data"], 2, start.len())));
                }
                methods.push(format!(
                    "    /** What {name} sees: what the dry run shows and reads. */\n    public function {}(): void\n    {{\n{body}    }}\n",
                    method_name(&format!("what {name} sees"), &mut taken)
                ));
            }

            // Each table, read each way it can be, by the first user it is shown to.
            for b in page.server_blocks().into_iter().filter(|b| b["type"] == "table") {
                let block = b["id"].as_str().unwrap_or_default();
                let Some((id, name, _)) = opened.iter().find(|(_, _, seen)| seen["blocks"][block].get("hidden").is_none() && seen["blocks"].get(block).is_some()) else { continue };
                let user_class = model_class(app, USER);
                uses.insert(user_class.clone());
                let mut body = format!("        $this->startFrom({moment}, self::RECORDS);\n        $this->actingAs({}::query()->findOrFail({id}));\n", short(&user_class));
                for (how, ask) in crate::dry::page::table_asks(app, b, &records) {
                    let scenario = PageScenario {
                        page: page.name.clone(),
                        who: Some(id.to_string()),
                        records: Some(records.clone()),
                        now: Some(crate::dry::TEST_MOMENT.to_string()),
                        query: Some(json!({ block: ask })),
                        block: Some(block.to_string()),
                        ..PageScenario::default()
                    };
                    let Ok(seen) = page_data(app, &scenario) else { continue };
                    let data = &seen["blocks"][block]["data"];
                    let ids: Vec<String> = data["rows"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_u64()).map(|n| n.to_string()).collect();
                    let address = format!("{url}/data/{block}?{}", crate::conform::nested(block, &ask).replace("%5B", "[").replace("%5D", "]"));
                    let mut call = format!("        $this->assertRows({}, {}, [{}]", q(&address), data["total"].as_u64().unwrap_or(0), ids.join(", "));
                    // A grouping is held to its groups; a filter to how many each of its values has.
                    let also = if ask.get("group").is_some() { Some(("groups", &data["groups"])) } else if ask.get("filter").is_some() { Some(("facets", &data["facets"])) } else { None };
                    if let Some((key, want)) = also.filter(|(_, want)| want.as_object().is_some_and(|m| !m.is_empty())) {
                        let start = format!("{call}, [{} => ", q(key));
                        call = format!("{start}{}]", php(want, 2, start.len()));
                    }
                    body.push_str(&format!("\n        // {}.\n{call});\n", capital(&how)));
                }
                methods.push(format!(
                    "    /** The {block} table, as {name} reads it each way it can be: the records the dry run holds, in its order. */\n    public function {}(): void\n    {{\n{body}    }}\n",
                    method_name(&format!("how the {block} table reads"), &mut taken)
                ));
            }
        }
    }
    let uses: String = uses.iter().map(|u| format!("use {u};\n")).collect();
    let content = format!(
        "{HEADER}namespace Tests\\Feature\\Highlevel\\Pages;\n\n{uses}\n/**\n * {} ({}), at {}, held to its dry run\n * (`highlevel page data {}`), played from the same records at the same moment.\n */\nclass {class} extends PageTestCase\n{{\n{}}}\n",
        page.title,
        page.name,
        if url.is_empty() { page.path.clone() } else { url.clone() },
        page.name,
        methods.join("\n"),
    );
    GenFile::new(format!("tests/Feature/Highlevel/Pages/{class}.php"), content)
}

/// `Sorted by total`, from `sorted by total`.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}
