//! Routes of the developer's own that take an address a generated route has.
//!
//! Laravel keeps one route per method and address, the one registered last,
//! so a route list after the fact shows only the winner. The check boots the
//! app with a route collection that notes every route another one replaces,
//! and the file each was registered from.

use std::path::Path;
use std::process::Command;

use serde::Serialize;

/// Two routes on one method and address, one generated and one not.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Clash {
    pub method: String,
    pub uri: String,
    /// The generated route's name.
    pub generated: String,
    /// The other route: its name, or its action when it has none.
    pub yours: String,
    /// The file the other route was registered from, from the app's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Which of the two Laravel keeps: `yours` or `generated`.
    pub kept: String,
}

impl Clash {
    pub fn describe(&self) -> String {
        let place = self.file.as_deref().map(|f| format!(" in {f}")).unwrap_or_default();
        let what = if self.yours == "Closure" { "a closure".to_string() } else { self.yours.clone() };
        let (kept, lost) = if self.kept == "yours" {
            ("yours".to_string(), format!("the generated one ({})", self.generated))
        } else {
            (format!("the generated one ({})", self.generated), "yours".to_string())
        };
        format!(
            "{} /{} is a route of your own{place} ({what}) and a generated one. Laravel keeps the one registered last, {kept}, so {lost} is never reached. Give one of them another address.",
            self.method,
            self.uri.trim_start_matches('/'),
        )
    }
}

/// Whether the check can run here: a Laravel app with its packages installed.
pub fn can_run(root: &Path) -> bool {
    root.join("artisan").exists() && root.join("vendor/autoload.php").exists() && !routes_cached(root)
}

/// Cached routes are read as one compiled list, and nothing is registered.
fn routes_cached(root: &Path) -> bool {
    std::fs::read_dir(root.join("bootstrap/cache"))
        .map(|dir| dir.flatten().any(|e| e.file_name().to_string_lossy().starts_with("routes-")))
        .unwrap_or(false)
}

const SCRIPT: &str = r#"
require 'vendor/autoload.php';
$app = require 'bootstrap/app.php';
$base = realpath(getcwd());
$noted = new class extends Illuminate\Routing\RouteCollection {
    public array $replaced = [];
    public array $origins = [];
    public string $base = '';
    public function add(Illuminate\Routing\Route $route)
    {
        $this->origins[spl_object_id($route)] = $this->origin();
        foreach ($route->methods() as $method) {
            $key = $route->getDomain().$route->uri();
            if ($method !== 'HEAD' && isset($this->routes[$method][$key])) {
                $this->replaced[] = [$method, $route->uri(), $this->routes[$method][$key], $route];
            }
        }
        return parent::add($route);
    }
    private function origin(): ?string
    {
        foreach (debug_backtrace(DEBUG_BACKTRACE_IGNORE_ARGS) as $frame) {
            $file = $frame['file'] ?? '';
            if ($file !== '' && $file !== __FILE__ && !str_contains($file, DIRECTORY_SEPARATOR.'vendor'.DIRECTORY_SEPARATOR) && str_starts_with($file, $this->base)) {
                return ltrim(substr($file, strlen($this->base)), DIRECTORY_SEPARATOR);
            }
        }
        return null;
    }
};
$noted->base = $base;
$app->booting(function ($app) use ($noted) { $app['router']->setRoutes($noted); });
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();
$ours = fn ($route) => str_starts_with((string) $route->getName(), 'highlevel.');
$found = [];
foreach ($noted->replaced as [$method, $uri, $earlier, $later]) {
    if ($ours($earlier) === $ours($later)) {
        continue;
    }
    $yours = $ours($earlier) ? $later : $earlier;
    $generated = $ours($earlier) ? $earlier : $later;
    $found[] = [
        'method' => $method,
        'uri' => $uri,
        'generated' => $generated->getName(),
        'yours' => $yours->getName() ?: $yours->getActionName(),
        'file' => $noted->origins[spl_object_id($yours)] ?? null,
        'kept' => $ours($later) ? 'generated' : 'yours',
    ];
}
echo json_encode($found);
"#;

/// Boots the app once and gives back the clashes found. An error names why
/// the app could not be started.
pub fn find(root: &Path) -> Result<Vec<Clash>, String> {
    let out = Command::new("php")
        .arg("-r")
        .arg(SCRIPT)
        .current_dir(root)
        .output()
        .map_err(|e| format!("php could not be started: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let json = text.trim().rsplit('\n').next().unwrap_or("");
    if !out.status.success() || !json.starts_with('[') {
        let err = String::from_utf8_lossy(&out.stderr);
        let why = err.lines().chain(text.lines()).map(str::trim).find(|l| !l.is_empty()).unwrap_or("it stopped without saying why");
        return Err(why.chars().take(300).collect());
    }
    let rows: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|e| format!("its answer was not read: {e}"))?;
    let s = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    Ok(rows
        .iter()
        .map(|r| Clash {
            method: s(r, "method"),
            uri: s(r, "uri"),
            generated: s(r, "generated"),
            yours: s(r, "yours"),
            file: r["file"].as_str().map(str::to_string),
            kept: s(r, "kept"),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clash_says_which_route_wins_and_where_the_other_is() {
        let mut clash = Clash {
            method: "GET".into(),
            uri: "api/v1/orders".into(),
            generated: "highlevel.api.v1.orders.index".into(),
            yours: "Closure".into(),
            file: Some("routes/api.php".into()),
            kept: "yours".into(),
        };
        assert_eq!(
            clash.describe(),
            "GET /api/v1/orders is a route of your own in routes/api.php (a closure) and a generated one. Laravel keeps the one registered last, yours, so the generated one (highlevel.api.v1.orders.index) is never reached. Give one of them another address."
        );
        clash.kept = "generated".into();
        clash.yours = "orders.mine".into();
        clash.file = None;
        assert!(clash.describe().contains("of your own (orders.mine)"));
        assert!(clash.describe().contains("the generated one (highlevel.api.v1.orders.index), so yours is never reached"));
    }

    #[test]
    fn the_check_needs_an_app_with_its_packages_and_no_route_cache() {
        let dir = std::env::temp_dir().join(format!("hl-clash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("vendor")).unwrap();
        std::fs::create_dir_all(dir.join("bootstrap/cache")).unwrap();
        assert!(!can_run(&dir));
        std::fs::write(dir.join("artisan"), "").unwrap();
        std::fs::write(dir.join("vendor/autoload.php"), "").unwrap();
        assert!(can_run(&dir));
        std::fs::write(dir.join("bootstrap/cache/routes-v7.php"), "").unwrap();
        assert!(!can_run(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
