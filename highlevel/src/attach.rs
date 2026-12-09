//! What can be attached to a request to the agent, and where it is kept
//! until the agent reads it.
//!
//! Each kind is held to the most its readers take: images and PDFs as
//! Claude's API takes them, text as much as an agent reads in a few parts.
//! The files are kept outside the project, in a folder of the console's own
//! that only this user can open, for as long as the conversation. The agent
//! is told where they are, and reads them with its own Read tool.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MB: usize = 1024 * 1024;

/// A kind of file the agent reads.
#[derive(Debug)]
pub struct Kind {
    pub key: &'static str,
    /// Its name in a list, and in a sentence.
    pub label: &'static str,
    pub plural: &'static str,
    /// What a file of it holds, said when one does not.
    pub holds: &'static str,
    pub endings: &'static [&'static str],
    /// The most a file of it may weigh, in bytes.
    pub most: usize,
}

pub const KINDS: [Kind; 3] = [
    Kind { key: "image", label: said!("Images"), plural: said!("images"), holds: "an image, as PNG, JPEG, GIF or WebP", endings: &["png", "jpg", "jpeg", "gif", "webp"], most: 5 * MB },
    Kind { key: "pdf", label: "PDFs", plural: "PDFs", holds: "a PDF", endings: &["pdf"], most: 32 * MB },
    Kind {
        key: "text",
        label: said!("Text and code"),
        plural: said!("text and code files"),
        holds: "text, in UTF-8",
        endings: &[
            "txt", "md", "markdown", "csv", "tsv", "json", "jsonl", "yaml", "yml", "toml", "xml", "html", "htm", "css", "scss", "sql", "log", "php", "js", "mjs", "cjs", "ts", "tsx",
            "jsx", "vue", "svelte", "rs", "go", "py", "rb", "java", "kt", "swift", "c", "h", "cpp", "cs", "sh", "ini", "svg", "graphql", "proto",
        ],
        most: MB,
    },
];

/// The files one message may carry.
pub const MOST_FILES: usize = 10;
/// The most one file of any kind weighs: the most a request to attach one carries.
pub const MOST_BYTES: usize = 32 * MB;
/// The files one conversation keeps; a new conversation starts the count again.
const MOST_KEPT: usize = 100;

/// The kinds and their limits, as the console shows them and checks them before sending.
pub fn rules() -> Value {
    let kinds: Vec<Value> = KINDS.iter().map(|k| json!({ "key": k.key, "label": k.label, "plural": k.plural, "endings": k.endings, "most": k.most })).collect();
    json!({ "kinds": kinds, "files": MOST_FILES })
}

/// A size in the words a person reads it in: 820 bytes, 240 KB, 6.2 MB.
pub fn size_words(bytes: usize) -> String {
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    if bytes < MB {
        return format!("{} KB", bytes.div_ceil(1024));
    }
    let tenths = (bytes * 10).div_ceil(MB);
    if tenths % 10 == 0 {
        format!("{} MB", tenths / 10)
    } else {
        format!("{}.{} MB", tenths / 10, tenths % 10)
    }
}

/// The kind of a file, from its name and what it holds, or why it cannot be attached.
pub fn kind_of(name: &str, bytes: &[u8]) -> Result<&'static Kind, String> {
    let ending = Path::new(name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    let kind = KINDS
        .iter()
        .find(|k| k.endings.contains(&ending.as_str()))
        .ok_or_else(|| format!("{name} is not a kind of file the agent reads. It reads images (PNG, JPEG, GIF, WebP), PDFs, and text and code."))?;
    if bytes.is_empty() {
        return Err(format!("{name} is empty."));
    }
    if bytes.len() > kind.most {
        return Err(format!("{name} is {}; {} go up to {}.", size_words(bytes.len()), kind.plural, size_words(kind.most)));
    }
    let holds = match kind.key {
        "image" => {
            bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
                || bytes.starts_with(b"GIF87a")
                || bytes.starts_with(b"GIF89a")
                || (bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP")
        }
        "pdf" => bytes.starts_with(b"%PDF-"),
        _ => !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok(),
    };
    if !holds {
        return Err(format!("{name} does not hold what its name says: {}.", kind.holds));
    }
    Ok(kind)
}

/// A name that is safe to keep a file under: no folders, nothing hidden,
/// nothing a shell or another system reads as more than a name.
fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ') { c } else { '_' }).collect();
    let cleaned = cleaned.trim().trim_start_matches('.');
    let (stem, ending) = match cleaned.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => (stem, format!(".{ending}")),
        _ => (cleaned, String::new()),
    };
    let stem: String = stem.chars().take(60).collect();
    if stem.trim().is_empty() {
        format!("file{ending}")
    } else {
        format!("{}{ending}", stem.trim())
    }
}

/// A file kept for the agent.
#[derive(Debug)]
pub struct Attached {
    pub id: u64,
    pub name: String,
    pub kind: &'static str,
    pub size: usize,
    pub path: PathBuf,
}

impl Attached {
    pub fn summary(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "kind": self.kind, "size": self.size })
    }
}

/// Counts the folders made in this run of Highlevel: each project's agent has its own.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// The files attached in a conversation, and the folder they are kept in.
#[derive(Default)]
pub struct Attachments {
    folder: Option<PathBuf>,
    kept: Vec<Attached>,
    next: u64,
}

impl Attachments {
    /// Keep a file for the agent, once it is one the agent reads.
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<Value, String> {
        let name = name.trim();
        let name = if name.is_empty() { "file" } else { name };
        let kind = kind_of(name, bytes)?;
        if self.kept.len() >= MOST_KEPT {
            return Err(format!("This conversation holds {MOST_KEPT} files already. Start a new conversation to attach more."));
        }
        let folder = self.folder()?;
        self.next += 1;
        let path = folder.join(format!("{}-{}", self.next, safe_name(name)));
        std::fs::write(&path, bytes).map_err(|e| format!("cannot keep {name}: {e}"))?;
        let attached = Attached { id: self.next, name: name.to_string(), kind: kind.key, size: bytes.len(), path };
        let summary = attached.summary();
        self.kept.push(attached);
        Ok(summary)
    }

    /// The files a message names, or why it cannot carry them.
    pub fn named(&self, ids: &[u64]) -> Result<Vec<&Attached>, String> {
        if ids.len() > MOST_FILES {
            return Err(format!("A message carries up to {MOST_FILES} files."));
        }
        ids.iter().map(|id| self.kept.iter().find(|a| a.id == *id).ok_or_else(|| "A file attached to this message is no longer kept. Attach it again.".to_string())).collect()
    }

    /// The folder the files are kept in, once there are any.
    pub fn kept_in(&self) -> Option<&Path> {
        self.folder.as_deref().filter(|_| !self.kept.is_empty())
    }

    /// Forget every file, and remove the folder.
    pub fn clear(&mut self) {
        if let Some(folder) = self.folder.take() {
            let _ = std::fs::remove_dir_all(folder);
        }
        self.kept.clear();
    }

    /// The folder, made on the first file: under the computer's temporary
    /// folder, and opened by this user alone.
    fn folder(&mut self) -> Result<PathBuf, String> {
        if let Some(folder) = &self.folder {
            return Ok(folder.clone());
        }
        let mut last = String::new();
        for _ in 0..8 {
            let folder = std::env::temp_dir().join(format!("highlevel-attached-{}-{}", std::process::id(), FOLDERS.fetch_add(1, Ordering::Relaxed)));
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            match builder.create(&folder) {
                Ok(()) => {
                    self.folder = Some(folder.clone());
                    return Ok(folder);
                }
                Err(e) => last = e.to_string(),
            }
        }
        Err(format!("cannot make a folder to keep the files in: {last}"))
    }
}

impl Drop for Attachments {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_is_held_to_its_ending_what_it_holds_and_its_size() {
        let png = [b"\x89PNG\r\n\x1a\n".as_slice(), &[0; 16]].concat();
        assert_eq!(kind_of("Mockup.PNG", &png).unwrap().key, "image");
        assert_eq!(kind_of("scan.pdf", b"%PDF-1.7\n").unwrap().key, "pdf");
        assert_eq!(kind_of("brief.md", "# Gift wrap — for orders".as_bytes()).unwrap().key, "text");

        assert!(kind_of("setup.exe", b"MZ").unwrap_err().contains("not a kind of file the agent reads"));
        assert!(kind_of(".env", b"KEY=1").unwrap_err().contains("not a kind of file"));
        assert!(kind_of("empty.txt", b"").unwrap_err().contains("is empty"));
        assert_eq!(kind_of("photo.png", b"hello").unwrap_err(), "photo.png does not hold what its name says: an image, as PNG, JPEG, GIF or WebP.");
        assert!(kind_of("notes.txt", &[b'a', 0, b'b']).unwrap_err().contains("text, in UTF-8"));
        let big = [png.as_slice(), &vec![0; 5 * MB]].concat();
        assert_eq!(kind_of("big.png", &big).unwrap_err(), "big.png is 5.1 MB; images go up to 5 MB.");
        assert!(kind_of("big.txt", &vec![b'a'; MB + 1]).unwrap_err().ends_with("text and code files go up to 1 MB."));
    }

    #[test]
    fn sizes_are_said_as_a_person_reads_them() {
        assert_eq!(size_words(820), "820 bytes");
        assert_eq!(size_words(240 * 1024), "240 KB");
        assert_eq!(size_words(5 * MB), "5 MB");
        assert_eq!(size_words(6 * MB + MB / 5), "6.2 MB");
    }

    #[test]
    fn a_file_is_kept_under_a_safe_name_until_the_conversation_ends() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\Users\\me\\Order notes (v2).md"), "Order notes _v2_.md");
        assert_eq!(safe_name(".hidden.txt"), "hidden.txt");
        assert_eq!(safe_name("$(rm -rf).txt"), "__rm -rf_.txt");
        assert_eq!(safe_name("..."), "file");

        let mut kept = Attachments::default();
        assert!(kept.kept_in().is_none());
        let one = kept.add("brief.md", b"# Brief").unwrap();
        assert_eq!(one, json!({ "id": 1, "name": "brief.md", "kind": "text", "size": 7 }));
        let folder = kept.kept_in().unwrap().to_path_buf();
        assert_eq!(std::fs::read(folder.join("1-brief.md")).unwrap(), b"# Brief");
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&folder).unwrap().permissions()) & 0o777, 0o700);
        assert!(kept.add("photo.png", b"hello").is_err());
        assert_eq!(kept.named(&[1]).unwrap()[0].path, folder.join("1-brief.md"));
        assert!(kept.named(&[2]).unwrap_err().contains("Attach it again"));
        assert!(kept.named(&[1; 11]).unwrap_err().contains("up to 10 files"));
        kept.clear();
        assert!(!folder.exists());
    }
}
