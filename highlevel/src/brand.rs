//! The app's brand: the images of its mark, its lucide icons, and the
//! browser's icon drawn from them.
//!
//! An image is kept in `highlevel/brand/` as SVG, whatever it came as: a PNG,
//! JPEG, WebP or GIF is wrapped in an SVG that holds it, so every file the
//! brand needs is text, generated and compared like any other. An SVG is
//! kept as it is, once it is known to be only a picture: nothing in it may
//! run, or reach outside it.
//!
//! Icons are lucide's, read from the app's own `node_modules/lucide-react`,
//! so the browser's icon is drawn from the same lines as the mark in the page
//! (before it is installed, from the version `icons.rs` holds), or the app's
//! own, from `highlevel/icons/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Where the brand's images are kept.
pub const DIR: &str = "highlevel/brand";
/// The largest image brought in.
pub const MAX_BYTES: usize = 1024 * 1024;

// ---------------------------------------------------------------- images

/// An image as the brand keeps it: an SVG. A raster image is wrapped in one,
/// at its own size; an SVG is kept as it is, once it is safe.
pub fn import(bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("the image is empty".into());
    }
    if bytes.len() > MAX_BYTES {
        return Err(format!("the image is {} KB; a mark may be at most 1024 KB", bytes.len() / 1024));
    }
    if let Some((mime, w, h)) = raster(bytes) {
        return Ok(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\"><image width=\"{w}\" height=\"{h}\" href=\"data:{mime};base64,{}\"/></svg>\n",
            base64(bytes)
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "the image is not an SVG, PNG, JPEG, WebP or GIF".to_string())?
        .trim_start_matches('\u{feff}');
    if !text.to_ascii_lowercase().contains("<svg") {
        return Err("the image is not an SVG, PNG, JPEG, WebP or GIF".into());
    }
    if let Some(problem) = svg_problem(text) {
        return Err(problem);
    }
    let mut out = text.trim().to_string();
    out.push('\n');
    Ok(out)
}

/// Why an SVG cannot be the brand's, if it cannot. It is served from the
/// app's own address, so nothing in it may run or load from elsewhere.
pub fn svg_problem(text: &str) -> Option<String> {
    svg_problem_of(text, "a mark")
}

/// Why an SVG cannot be `what` (a mark, an icon), if it cannot.
pub fn svg_problem_of(text: &str, what: &str) -> Option<String> {
    if text.len() > MAX_BYTES * 2 {
        return Some("the SVG is larger than 2 MB".into());
    }
    let lower = text.to_ascii_lowercase();
    if !lower.contains("<svg") {
        return Some("the file is not an SVG".into());
    }
    if !lower.contains("http://www.w3.org/2000/svg") {
        return Some("the SVG does not say it is one: its <svg> needs xmlns=\"http://www.w3.org/2000/svg\"".into());
    }
    // What a browser reads: its characters written as references (`&#106;`)
    // read as themselves, and without the whitespace and control characters
    // it passes over inside a link (`java\tscript:`).
    let read = as_read(&lower);
    for (bad, held) in [
        ("<script", "a script"),
        ("<foreignobject", "HTML inside it (foreignObject)"),
        ("<iframe", "a frame"),
        ("<embed", "an embedded object"),
        ("<object", "an embedded object"),
        ("<!entity", "an XML entity"),
        ("javascript:", "a javascript: link"),
        ("vbscript:", "a vbscript: link"),
        ("data:text/", "a link to a document of its own"),
        ("@import", "a stylesheet it loads"),
    ] {
        if lower.contains(bad) || read.contains(bad) {
            return Some(format!("the SVG holds {held}; {what} may only be a picture"));
        }
    }
    if handler(&lower) {
        return Some(format!("the SVG has an event handler (an on… attribute); {what} may only be a picture"));
    }
    // An animation that changes where a link goes would make one the checks below do not see.
    for (at, _) in read.match_indices("attributename=") {
        let name = read[at + "attributename=".len()..].trim_start_matches(['"', '\'']);
        if name.starts_with("href") || name.starts_with("xlink:href") {
            return Some(format!("the SVG holds an animation that changes a link; {what} may only be a picture"));
        }
    }
    // Links stay inside the file: to its own parts, or to an image it holds.
    for key in ["href=", "url("] {
        for (at, _) in read.match_indices(key) {
            let rest = read[at + key.len()..].trim_start_matches(['"', '\'']);
            if !(rest.starts_with('#') || rest.starts_with("data:image/")) {
                return Some(format!("the SVG reaches outside itself (a link or url() to another file); {what} must hold everything it shows"));
            }
        }
    }
    None
}

/// Markup as a browser reads it, for the checks above: character
/// references read as their characters, and no whitespace or control
/// characters, which a browser passes over inside a link's scheme.
fn as_read(lower: &str) -> String {
    let mut out = String::with_capacity(lower.len());
    let mut rest = lower;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (ch, used) = reference(rest).unwrap_or(('&', 1));
        out.push(ch);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect()
}

/// The character a reference at the start of `text` stands for, and how
/// long the reference is: `&#106;`, `&#x6a;`, with or without its `;`, and
/// the named ones a link can be spelled with.
fn reference(text: &str) -> Option<(char, usize)> {
    for (name, ch) in [("&colon;", ':'), ("&tab;", '\t'), ("&newline;", '\n'), ("&sol;", '/'), ("&lpar;", '('), ("&rpar;", ')'), ("&period;", '.')] {
        if text.starts_with(name) {
            return Some((ch, name.len()));
        }
    }
    let body = text.strip_prefix("&#")?;
    let (digits, radix, skip) = match body.strip_prefix('x') {
        Some(hex) => (hex.bytes().take_while(u8::is_ascii_hexdigit).count(), 16, 3),
        None => (body.bytes().take_while(u8::is_ascii_digit).count(), 10, 2),
    };
    let number = &text[skip..skip + digits];
    let ch = u32::from_str_radix(number, radix).ok().and_then(char::from_u32)?;
    let end = skip + digits;
    Some((ch, if text[end..].starts_with(';') { end + 1 } else { end }))
}

/// Whether an `on…=` attribute is in the markup.
fn handler(lower: &str) -> bool {
    let b = lower.as_bytes();
    let mut i = 0;
    while let Some(at) = lower[i..].find("on") {
        let start = i + at;
        i = start + 2;
        if start == 0 || !matches!(b[start - 1], b' ' | b'\n' | b'\t' | b'\r' | b'\x0c' | b'/' | b'"' | b'\'') {
            continue;
        }
        let mut j = start + 2;
        while j < b.len() && b[j].is_ascii_alphabetic() {
            j += 1;
        }
        if j == start + 2 {
            continue;
        }
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < b.len() && b[j] == b'=' {
            return true;
        }
    }
    false
}

/// A raster image's type and size, from its first bytes.
fn raster(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    let be16 = |i: usize| u32::from(b[i]) << 8 | u32::from(b[i + 1]);
    let le16 = |i: usize| u32::from(b[i]) | u32::from(b[i + 1]) << 8;
    let le24 = |i: usize| u32::from(b[i]) | u32::from(b[i + 1]) << 8 | u32::from(b[i + 2]) << 16;
    if b.len() > 24 && b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
        let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
        return Some(("image/png", w, h));
    }
    if b.len() > 10 && (b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")) {
        return Some(("image/gif", le16(6), le16(8)));
    }
    if b.len() > 30 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        return match &b[12..16] {
            b"VP8 " => Some(("image/webp", le16(26) & 0x3fff, le16(28) & 0x3fff)),
            b"VP8L" => {
                let bits = u32::from_le_bytes([b[21], b[22], b[23], b[24]]);
                Some(("image/webp", (bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
            }
            b"VP8X" => Some(("image/webp", le24(24) + 1, le24(27) + 1)),
            _ => None,
        };
    }
    if b.len() > 4 && b[0] == 0xff && b[1] == 0xd8 {
        // The frame header holds the size: walk the segments to it.
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xff {
                i += 1;
                continue;
            }
            let marker = b[i + 1];
            if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                return Some(("image/jpeg", be16(i + 7), be16(i + 5)));
            }
            if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
                i += 2;
                continue;
            }
            i += 2 + be16(i + 2) as usize;
        }
    }
    None
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = u32::from(chunk[0]) << 16 | u32::from(*chunk.get(1).unwrap_or(&0)) << 8 | u32::from(*chunk.get(2).unwrap_or(&0));
        for (k, shift) in [18, 12, 6, 0].iter().enumerate() {
            if k <= chunk.len() {
                out.push(B64[(n >> shift & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn unbase64(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = B64.iter().position(|x| *x == c).ok_or("the image's data is not base64")? as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits & 0xff) as u8);
        }
    }
    Ok(out)
}

/// The bytes of an image sent as a data URL (`data:image/png;base64,…`).
pub fn from_data_url(url: &str) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("data:").ok_or("the image is not a data URL (data:image/…;base64,…)")?;
    let (head, data) = rest.split_once(',').ok_or("the image is not a data URL (data:image/…;base64,…)")?;
    if head.ends_with(";base64") {
        unbase64(data)
    } else {
        Ok(percent_decoded(data).into_bytes())
    }
}

pub(crate) fn percent_decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The brand's images in a project, by file name.
pub fn images(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(entries) = fs::read_dir(root.join(DIR)) else { return out };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".svg") && entry.path().is_file() {
            if let Ok(text) = fs::read_to_string(entry.path()) {
                out.insert(name, text);
            }
        }
    }
    out
}

/// Whether a name can be an image's: a plain `.svg` file name.
pub fn image_name_ok(name: &str) -> bool {
    name.ends_with(".svg")
        && name.len() > 4
        && name.len() <= 60
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.')
}

// ---------------------------------------------------------------- lucide

fn lucide_dir(root: &Path) -> PathBuf {
    root.join("node_modules/lucide-react/dist/esm/icons")
}

/// `shopping-bag` as lucide-react names it: `ShoppingBag`.
fn pascal(kebab: &str) -> String {
    kebab
        .split('-')
        .map(|part| {
            let mut c = part.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect()
}

/// Every icon the app's lucide-react has, by name, with the file it is in:
/// each name it exports, older names among them (`Home` for `House`), but
/// not the same icon again as `HomeIcon` or `LucideHome`. None when
/// lucide-react is not installed.
pub fn lucide_files(root: &Path) -> Option<BTreeMap<String, PathBuf>> {
    let dir = lucide_dir(root);
    let mut out = BTreeMap::new();
    // `export { default as House, default as HouseIcon, default as LucideHouse, … } from './icons/house.js';`
    let index = fs::read_to_string(dir.parent()?.join("lucide-react.js")).unwrap_or_default();
    for line in index.lines() {
        let Some((names, file)) = line.strip_prefix("export {").and_then(|l| l.split_once("} from './icons/")) else { continue };
        let Some(file) = file.strip_suffix(".js';") else { continue };
        let names: Vec<&str> = names.split(',').filter_map(|n| n.trim().strip_prefix("default as ")).map(str::trim).collect();
        for name in &names {
            let again = name.strip_suffix("Icon").or_else(|| name.strip_prefix("Lucide")).is_some_and(|n| names.contains(&n));
            if !again && name.chars().all(|c| c.is_ascii_alphanumeric()) {
                out.insert(name.to_string(), dir.join(format!("{file}.js")));
            }
        }
    }
    if out.is_empty() {
        for entry in fs::read_dir(&dir).ok()?.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(stem) = name.strip_suffix(".js").filter(|s| *s != "index") {
                out.insert(pascal(stem), entry.path());
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// An icon's lines, as SVG elements for a 24 by 24 box drawn with a 2px
/// stroke in the current colour, as lucide draws them. None when the app's
/// lucide-react does not have it.
pub fn lucide_icon(root: &Path, name: &str) -> Option<String> {
    let files = lucide_files(root)?;
    lucide_file(files.get(name)?)
}

pub fn lucide_icons(root: &Path, names: &[&str]) -> BTreeMap<String, String> {
    let Some(files) = lucide_files(root) else { return BTreeMap::new() };
    names.iter().filter_map(|n| Some((n.to_string(), lucide_file(files.get(*n)?)?))).collect()
}

/// The lines in an icon's file; an older name's file only points to the
/// icon it now names (`export { default } from './house.js';`).
fn lucide_file(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    if let Some(lines) = parse_node(&text) {
        return Some(lines);
    }
    let target = text.split("export { default } from './").nth(1)?.split('\'').next()?;
    if !target.ends_with(".js") || target.contains('/') {
        return None;
    }
    parse_node(&fs::read_to_string(path.parent()?.join(target)).ok()?)
}

/// The elements lucide's icons are drawn with, and what they are given.
const SHAPES: [&str; 7] = ["path", "circle", "rect", "line", "polyline", "polygon", "ellipse"];
const ATTRIBUTES: [&str; 13] = ["d", "cx", "cy", "r", "rx", "ry", "x", "y", "x1", "y1", "x2", "y2", "points"];
// `width` and `height` of a rect are kept too.
const SIZES: [&str; 2] = ["width", "height"];

/// The elements of `const __iconNode = [["path", { d: "…", key: "…" }], …]`.
fn parse_node(text: &str) -> Option<String> {
    let start = text.find("__iconNode = [")? + "__iconNode = [".len();
    let end = start + text[start..].find("];")?;
    let body = &text[start..end];
    let mut out = String::new();
    let mut rest = body;
    // An element is `["tag", {…}]`, on one line or broken over several.
    while let Some(open) = rest.find('[') {
        rest = rest[open + 1..].trim_start();
        let Some(after) = rest.strip_prefix('"') else { continue };
        rest = after;
        let tag_end = rest.find('"')?;
        let tag = &rest[..tag_end];
        // Only the shapes lucide draws with: nothing that could run or load.
        if !SHAPES.contains(&tag) {
            return None;
        }
        let attrs_start = rest.find('{')? + 1;
        let attrs_end = rest.find('}')?;
        let attrs = &rest[attrs_start..attrs_end];
        out.push('<');
        out.push_str(tag);
        let mut a = attrs;
        loop {
            a = a.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
            let Some(colon) = a.find(':') else { break };
            let key = a[..colon].trim();
            let after = a[colon + 1..].trim_start();
            let Some(after) = after.strip_prefix('"') else { break };
            let Some(close) = after.find('"') else { break };
            let value = &after[..close];
            if !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                return None;
            }
            if ATTRIBUTES.contains(&key) || SIZES.contains(&key) {
                out.push_str(&format!(" {key}=\"{}\"", xml(value)));
            }
            a = &after[close + 1..];
        }
        out.push_str("/>");
        rest = &rest[attrs_end + 1..];
    }
    (!out.is_empty()).then_some(out)
}

pub fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

// ---------------------------------------------------------------- favicon

/// The colours the mark is drawn in: the tile and what is on it.
pub struct Ink {
    pub tile: String,
    pub on: String,
}

/// What the browser's icon is drawn from.
pub enum Face<'a> {
    Letters(&'a str),
    /// A lucide icon's lines.
    Icon(&'a str),
    /// An icon of the app's own, as `highlevel/icons/` keeps it.
    Own(&'a str),
}

/// The browser's icon: the mark on its tile, at 32 by 32, in the light
/// colours and, where the browser is dark and the app has a dark mode, the
/// dark ones. `round` is the tile's corner in pixels, as the sidebar has it.
pub fn favicon(face: &Face, tile: bool, light: &Ink, dark: Option<&Ink>, round: f64) -> String {
    // An icon of the app's own is drawn in the current colour.
    let own = matches!(face, Face::Own(_));
    let style = |ink: &Ink| {
        let mark = if own { format!(".m{{color:{}}}", ink.on) } else { format!(".m{{fill:{on};stroke:{on}}}", on = ink.on) };
        if tile {
            format!(".t{{fill:{}}}{mark}", ink.tile)
        } else {
            mark
        }
    };
    let mut css = style(light);
    if let Some(dark) = dark {
        css.push_str(&format!("@media (prefers-color-scheme:dark){{{}}}", style(dark)));
    }
    let back = if tile { format!("<rect class=\"t\" width=\"32\" height=\"32\" rx=\"{}\"/>", trim(round)) } else { String::new() };
    let mark = match face {
        Face::Letters(letters) => {
            let size = if letters.chars().count() > 1 { 14 } else { 18 };
            let size = if tile { size } else { size + 6 };
            format!(
                "<text class=\"m\" x=\"16\" y=\"16\" stroke-width=\"0\" text-anchor=\"middle\" dominant-baseline=\"central\" font-family=\"system-ui,-apple-system,'Segoe UI',Roboto,sans-serif\" font-size=\"{size}\" font-weight=\"600\">{}</text>",
                xml(letters)
            )
        }
        Face::Icon(lines) => {
            let (at, scale) = if tile { (6.0, 20.0 / 24.0) } else { (1.0, 30.0 / 24.0) };
            format!(
                "<g class=\"m\" style=\"fill:none\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" transform=\"translate({at} {at}) scale({})\">{lines}</g>",
                trim(scale)
            )
        }
        Face::Own(svg) => {
            let (at, size) = if tile { (6, 20) } else { (1, 30) };
            let parts = crate::icons::own_parts(svg).unwrap_or_else(|| crate::icons::OwnParts { view_box: "0 0 24 24".into(), paint: Vec::new(), body: String::new() });
            let paint: String = parts.paint.iter().map(|(k, v)| format!(" {k}=\"{}\"", xml(v))).collect();
            format!("<svg class=\"m\" x=\"{at}\" y=\"{at}\" width=\"{size}\" height=\"{size}\" viewBox=\"{}\"{paint}>{}</svg>", xml(&parts.view_box), parts.body)
        }
    };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 32 32\"><style>{css}</style>{back}{mark}</svg>\n")
}

/// The browser's icon from the brand's image: on its tile, or alone, with
/// the dark image in its place where the browser is dark.
pub fn favicon_image(light_svg: &str, dark_svg: Option<&str>, tile: bool, light: &Ink, dark: Option<&Ink>, round: f64) -> String {
    let (at, size) = if tile { (5, 22) } else { (0, 32) };
    let image = |class: &str, svg: &str| {
        format!("<image class=\"{class}\" x=\"{at}\" y=\"{at}\" width=\"{size}\" height=\"{size}\" href=\"data:image/svg+xml;base64,{}\"/>", base64(svg.as_bytes()))
    };
    let mut css = String::new();
    if tile {
        css.push_str(&format!(".t{{fill:{}}}", light.tile));
    }
    let mut dark_css = String::new();
    if let (true, Some(d)) = (tile, dark) {
        dark_css.push_str(&format!(".t{{fill:{}}}", d.tile));
    }
    let mut marks = image("l", light_svg);
    if let Some(svg) = dark_svg {
        css.push_str(".d{display:none}");
        dark_css.push_str(".l{display:none}.d{display:inline}");
        marks.push_str(&image("d", svg));
    }
    if !dark_css.is_empty() {
        css.push_str(&format!("@media (prefers-color-scheme:dark){{{dark_css}}}"));
    }
    let back = if tile { format!("<rect class=\"t\" width=\"32\" height=\"32\" rx=\"{}\"/>", trim(round)) } else { String::new() };
    let style = if css.is_empty() { String::new() } else { format!("<style>{css}</style>") };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 32 32\">{style}{back}{marks}</svg>\n")
}

fn trim(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A length in CSS as pixels: `0.625rem` is 10. None for what is not a plain length.
pub fn px(value: &str) -> Option<f64> {
    let v = value.trim();
    if let Some(n) = v.strip_suffix("rem").or_else(|| v.strip_suffix("em")) {
        return n.trim().parse::<f64>().ok().map(|n| n * 16.0);
    }
    if let Some(n) = v.strip_suffix("px") {
        return n.trim().parse().ok();
    }
    if v == "0" {
        return Some(0.0);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasters_are_wrapped_at_their_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 0, 64, 0, 0, 0, 32, 8, 6, 0, 0, 0]);
        let svg = import(&png).unwrap();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 32\""), "{svg}");
        assert!(svg.contains("href=\"data:image/png;base64,iVBORw0KGgo"), "{svg}");
        assert_eq!(unbase64(&base64(&png)).unwrap(), png);
        assert_eq!(base64(b"hi"), "aGk=");
    }

    #[test]
    fn an_svg_must_be_only_a_picture() {
        let ok = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\" fill=\"url(#g)\"/></svg>";
        assert!(import(ok.as_bytes()).is_ok());
        for bad in [
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><image href=\"https://example.com/a.png\"/></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><a xlink:href=\"javascript:alert(1)\">x</a></svg>",
            "<svg viewBox=\"0 0 1 1\"></svg>",
        ] {
            assert!(import(bad.as_bytes()).is_err(), "{bad}");
        }
        assert!(import(b"hello").is_err());
    }

    /// Each of these runs a script when the SVG is drawn in a page and
    /// clicked, as a browser reads it: a link spelled with character
    /// references or whitespace inside its scheme, written with a space
    /// before its `=`, or set by an animation; a handler after a quote.
    #[test]
    fn a_link_is_read_as_a_browser_reads_it() {
        let svg = |body: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\">{body}</svg>");
        for (body, why) in [
            ("<a href =\"&#106;avascript:alert(1)\"><rect width=\"24\" height=\"24\"/></a>", "javascript: link"),
            ("<a href=\"&#x6A;avascript:alert(1)\"><rect width=\"24\" height=\"24\"/></a>", "javascript: link"),
            ("<a href=\"java\tscript:alert(1)\"><rect width=\"24\" height=\"24\"/></a>", "javascript: link"),
            ("<a href=\"java&#9;script:alert(1)\"><rect width=\"24\" height=\"24\"/></a>", "javascript: link"),
            ("<a href=\"javascript&colon;alert(1)\"><rect width=\"24\" height=\"24\"/></a>", "javascript: link"),
            ("<a><animate attributeName=\"href\" values=\"&#106;avascript:alert(1)\"/><rect width=\"24\" height=\"24\"/></a>", "javascript: link"),
            ("<a><set attributeName=\"xlink:href\" to=\"https://example.com\"/><rect width=\"24\" height=\"24\"/></a>", "animation that changes a link"),
            ("<a href\n=\"https://example.com\"><rect width=\"24\" height=\"24\"/></a>", "reaches outside itself"),
            ("<image href = \"https://example.com/p.png\" width=\"24\" height=\"24\"/>", "reaches outside itself"),
            ("<rect width=\"24\"onclick\t=\"alert(1)\" height=\"24\"/>", "event handler"),
            ("<a href=\"data:text/html,&lt;script&gt;alert(1)&lt;/script&gt;\"><rect width=\"24\" height=\"24\"/></a>", "document of its own"),
        ] {
            let problem = svg_problem(&svg(body)).unwrap_or_else(|| panic!("let through: {body}"));
            assert!(problem.contains(why), "{body}: {problem}");
            assert!(crate::icons::own_problem(&svg(body)).is_some(), "an icon: {body}");
        }
        // What is drawn inside the file, and pictures it holds, stay as they were.
        for body in [
            "<defs><linearGradient id=\"g\"><stop offset=\"0\"/></linearGradient></defs><rect fill=\"url( #g )\" width=\"24\" height=\"24\"/>",
            "<use href = \"#a\"/><path id=\"a\" d=\"M0 0h24\"/>",
            "<circle cx=\"12\" cy=\"12\" r=\"4\"><animate attributeName=\"r\" values=\"4;8;4\" dur=\"1s\"/></circle>",
            "<text x=\"2\" y=\"12\">Q&amp;A &#8212; one</text>",
        ] {
            assert_eq!(svg_problem(&svg(body)), None, "{body}");
        }
    }

    #[test]
    fn icons_are_read_as_lucide_writes_them() {
        let js = "const __iconNode = [\n  [\"path\", { d: \"M6 2 3 6v14\", key: \"hou9p0\" }],\n  [\"circle\", { cx: \"12\", cy: \"12\", r: \"3\", key: \"x\" }]\n];\n";
        assert_eq!(parse_node(js).unwrap(), "<path d=\"M6 2 3 6v14\"/><circle cx=\"12\" cy=\"12\" r=\"3\"/>");
        // A long element is broken over lines, as in `sparkles.js`.
        let js = "const __iconNode = [\n  [\n    \"path\",\n    {\n      d: \"M9.9 15.5A2 2 0 0 0 8.5 14z\",\n      key: \"4pj2yx\"\n    }\n  ],\n  [\"path\", { d: \"M20 3v4\", key: \"1olli1\" }]\n];\n";
        assert_eq!(parse_node(js).unwrap(), "<path d=\"M9.9 15.5A2 2 0 0 0 8.5 14z\"/><path d=\"M20 3v4\"/>");
        // Nothing but shapes and their geometry comes through.
        let js = "const __iconNode = [[\"rect\", { width: \"2\", height: \"2\", onload: \"alert(1)\", key: \"k\" }]];";
        assert_eq!(parse_node(js).unwrap(), "<rect width=\"2\" height=\"2\"/>");
        assert_eq!(parse_node("const __iconNode = [[\"script\", { src: \"x\" }]];"), None);
        assert_eq!(pascal("arrow-down-0-1"), "ArrowDown01");
        assert_eq!(pascal("shopping-bag"), "ShoppingBag");
    }

    #[test]
    fn the_favicon_follows_the_mark_and_the_modes() {
        let light = Ink { tile: "oklch(0.205 0 0)".into(), on: "oklch(0.985 0 0)".into() };
        let dark = Ink { tile: "oklch(0.488 0.243 264.376)".into(), on: "oklch(0.985 0 0)".into() };
        let svg = favicon(&Face::Letters("S&"), true, &light, Some(&dark), 8.0);
        assert!(svg.contains("<rect class=\"t\" width=\"32\" height=\"32\" rx=\"8\"/>"), "{svg}");
        assert!(svg.contains(">S&amp;</text>"), "{svg}");
        assert!(svg.contains("@media (prefers-color-scheme:dark){.t{fill:oklch(0.488 0.243 264.376)}"), "{svg}");
        let bare = favicon(&Face::Icon("<path d=\"M1 1\"/>"), false, &light, None, 8.0);
        assert!(!bare.contains("<rect") && bare.contains("scale(1.25)"), "{bare}");
        let own = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\" fill=\"currentColor\">\n<path d=\"M1 1h14v14z\"/>\n</svg>\n";
        let svg = favicon(&Face::Own(own), true, &light, None, 8.0);
        assert!(svg.contains(".m{color:oklch(0.985 0 0)}"), "{svg}");
        assert!(svg.contains("<svg class=\"m\" x=\"6\" y=\"6\" width=\"20\" height=\"20\" viewBox=\"0 0 16 16\" fill=\"currentColor\"><path d=\"M1 1h14v14z\"/></svg>"), "{svg}");
        assert_eq!(px("0.625rem"), Some(10.0));
    }
}
