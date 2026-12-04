//! NPMX — nAIce Package Manager (Phase 4: local registry via `naice.toml`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Errors from reading or updating a `naice.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkgError {
    pub message: String,
}

impl std::fmt::Display for PkgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for PkgError {}

/// `[link]` section — extra libraries and search paths for the native linker.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct LinkSection {
    #[serde(default)]
    pub libs: Vec<String>,
    #[serde(default)]
    pub search: Vec<String>,
}

impl LinkSection {
    /// Validate all entries; `file` is cited in error messages.
    pub fn validate(&self, file: &Path) -> Result<(), PkgError> {
        for lib in &self.libs {
            validate_link_lib(lib).map_err(|msg| PkgError {
                message: format!("{msg} — [link].libs em {}", file.display()),
            })?;
        }
        for path in &self.search {
            validate_search_path(path).map_err(|msg| PkgError {
                message: format!("{msg} — [link].search em {}", file.display()),
            })?;
        }
        Ok(())
    }
}

/// Minimal project manifest backed by `naice.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub dependencies: Vec<(String, String)>,
    pub link: LinkSection,
}

impl Manifest {
    /// Parse package metadata, `[dependencies]`, and `[link]` from TOML text.
    pub fn parse(contents: &str) -> Result<Self, PkgError> {
        let name =
            find_string_field(contents, "package", "name").unwrap_or_else(|| "unnamed".into());
        let version =
            find_string_field(contents, "package", "version").unwrap_or_else(|| "0.0.0".into());
        let author = find_string_field(contents, "package", "author")
            .or_else(|| find_first_author_array(contents));
        let dependencies = parse_dependencies(contents)?;
        let link = parse_link_section(contents)?;
        Ok(Self {
            name,
            version,
            author,
            dependencies,
            link,
        })
    }
}

/// Deserialize only the `[link]` table (missing → empty defaults).
fn parse_link_section(contents: &str) -> Result<LinkSection, PkgError> {
    #[derive(Deserialize, Default)]
    struct File {
        #[serde(default)]
        link: LinkSection,
    }
    let file: File = toml::from_str(contents).map_err(|e| PkgError {
        message: format!("erro ao parsear naice.toml: {e}"),
    })?;
    Ok(file.link)
}

/// Read `naice.toml` from `dir` (or `path` if it points at the file itself).
pub fn read_manifest(path: &Path) -> Result<(String, Manifest), PkgError> {
    let file = resolve_manifest_path(path);
    let contents = fs::read_to_string(&file).map_err(|e| PkgError {
        message: format!("não foi possível ler {}: {e}", file.display()),
    })?;
    let manifest = Manifest::parse(&contents).map_err(|e| PkgError {
        message: format!("{} ({})", e.message, file.display()),
    })?;
    manifest.link.validate(&file)?;
    Ok((contents, manifest))
}

/// Walk from `start` upward looking for `naice.toml` (first match wins).
///
/// `start` may be a `.naice` file or a directory.
pub fn find_naice_toml(start: &Path) -> Option<PathBuf> {
    let mut dir = if start.is_file() {
        start.parent()?.to_path_buf()
    } else {
        start.to_path_buf()
    };

    loop {
        let candidate = dir.join("naice.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

/// Reject empty names, leading `-`, spaces, and `/`.
pub fn validate_link_lib(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("nome de biblioteca inválido: valor vazio".into());
    }
    if name.starts_with('-') {
        return Err(format!(
            "nome de biblioteca inválido: `{name}` (não pode começar com `-`)"
        ));
    }
    if name.contains(' ') || name.contains('/') {
        return Err(format!(
            "nome de biblioteca inválido: `{name}` (sem espaços nem `/`)"
        ));
    }
    Ok(())
}

/// Reject empty paths and leading `-` (flag injection).
pub fn validate_search_path(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("caminho de busca inválido: valor vazio".into());
    }
    if path.starts_with('-') {
        return Err(format!(
            "caminho de busca inválido: `{path}` (não pode começar com `-`)"
        ));
    }
    Ok(())
}

/// Resolve `[link].search` entries relative to the directory that contains
/// `naice.toml`. Absolute paths are left unchanged. Prefer a canonical absolute
/// path when the filesystem entry exists.
pub fn resolve_search_paths(
    manifest_dir: &Path,
    search: &[String],
) -> Result<Vec<String>, String> {
    let base = manifest_dir
        .canonicalize()
        .unwrap_or_else(|_| absolutize(manifest_dir));

    let mut out = Vec::with_capacity(search.len());
    for path in search {
        validate_search_path(path)?;
        let p = Path::new(path);
        let joined = if p.is_absolute() {
            p.to_path_buf()
        } else {
            base.join(p)
        };
        let resolved = joined.canonicalize().unwrap_or(joined);
        out.push(resolved.to_string_lossy().into_owned());
    }
    Ok(out)
}

fn absolutize(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir()
        .map(|cwd| cwd.join(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

/// Merge link libraries: catalog → toml → CLI. Keep first occurrence; drop `m`
/// (`-lm` is always passed by the linker driver).
pub fn merge_link_libs(
    catalog: impl IntoIterator<Item = impl AsRef<str>>,
    toml_libs: &[String],
    cli_libs: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for lib in catalog
        .into_iter()
        .map(|s| s.as_ref().to_string())
        .chain(toml_libs.iter().cloned())
        .chain(cli_libs.iter().cloned())
    {
        if lib == "m" {
            continue;
        }
        if seen.insert(lib.clone()) {
            out.push(lib);
        }
    }
    out
}

/// Add `package` to `[dependencies]` in `naice.toml` and write it back.
///
/// Returns the package name on success.
pub fn add_dependency(manifest_path: &Path, package: &str) -> Result<String, PkgError> {
    let package = package.trim();
    if package.is_empty() {
        return Err(PkgError {
            message: "nome do pacote vazio".into(),
        });
    }
    if !is_valid_package_name(package) {
        return Err(PkgError {
            message: format!("nome de pacote inválido: {package}"),
        });
    }

    let file = resolve_manifest_path(manifest_path);
    let contents = fs::read_to_string(&file).map_err(|e| PkgError {
        message: format!("não foi possível ler {}: {e}", file.display()),
    })?;

    let updated = insert_dependency(&contents, package)?;
    fs::write(&file, updated).map_err(|e| PkgError {
        message: format!("não foi possível escrever {}: {e}", file.display()),
    })?;

    Ok(package.to_string())
}

fn resolve_manifest_path(path: &Path) -> PathBuf {
    if path.is_file()
        || path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "naice.toml")
    {
        path.to_path_buf()
    } else {
        path.join("naice.toml")
    }
}

fn is_valid_package_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
}

/// Insert `package = "*"` under `[dependencies]`, preserving the rest of the file.
pub fn insert_dependency(contents: &str, package: &str) -> Result<String, PkgError> {
    // Already present?
    if dependency_exists(contents, package) {
        return Ok(contents.to_string());
    }

    let entry = format!("{package} = \"*\"");

    if let Some(section_range) = find_section_range(contents, "dependencies") {
        let (before, section, after) = split_three(contents, section_range);
        let mut new_section = section.to_string();

        // Insert before the next blank-line-at-end or at end of section body.
        if !new_section.ends_with('\n') {
            new_section.push('\n');
        }
        new_section.push_str(&entry);
        new_section.push('\n');

        let mut out = String::with_capacity(contents.len() + entry.len() + 2);
        out.push_str(before);
        out.push_str(&new_section);
        out.push_str(after);
        return Ok(out);
    }

    // No [dependencies] section — append one.
    let mut out = contents.to_string();
    if !out.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    out.push('\n');
    out.push_str("[dependencies]\n");
    out.push_str(&entry);
    out.push('\n');
    Ok(out)
}

fn dependency_exists(contents: &str, package: &str) -> bool {
    let Some(range) = find_section_range(contents, "dependencies") else {
        return false;
    };
    let section = &contents[range];
    for line in section.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, _)) = trimmed.split_once('=') {
            if key.trim() == package {
                return true;
            }
        }
    }
    false
}

fn parse_dependencies(contents: &str) -> Result<Vec<(String, String)>, PkgError> {
    let Some(range) = find_section_range(contents, "dependencies") else {
        return Ok(Vec::new());
    };
    let section = &contents[range];
    let mut deps = Vec::new();
    for line in section.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim().to_string();
        let value = value.trim().trim_matches('"').to_string();
        deps.push((key, value));
    }
    Ok(deps)
}

/// Byte range covering `[name]` through the line before the next `[section]`.
fn find_section_range(contents: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let header = format!("[{name}]");
    let start = contents.find(&header)?;
    let after_header = start + header.len();
    let end = find_next_section_start(contents, after_header).unwrap_or(contents.len());
    Some(start..end)
}

fn find_next_section_start(contents: &str, from: usize) -> Option<usize> {
    let bytes = contents.as_bytes();
    let mut i = from;
    // Skip rest of header line
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    if i < bytes.len() {
        i += 1;
    }

    while i < bytes.len() {
        // Start of line
        if bytes[i] == b'[' {
            // Table header like [foo] or [foo.bar]
            return Some(i);
        }
        // Advance to next line
        while i < bytes.len() && bytes[i] != b'\n' {
            i += 1;
        }
        if i < bytes.len() {
            i += 1;
        }
    }
    None
}

fn split_three(s: &str, range: std::ops::Range<usize>) -> (&str, &str, &str) {
    (
        &s[..range.start],
        &s[range.start..range.end],
        &s[range.end..],
    )
}

fn find_string_field(contents: &str, section: &str, field: &str) -> Option<String> {
    let range = find_section_range(contents, section)?;
    let section_text = &contents[range];
    for line in section_text.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        if key.trim() == field {
            return Some(unquote(value.trim()));
        }
    }
    None
}

/// Support `authors = ["…"]` as a fallback for `author`.
fn find_first_author_array(contents: &str) -> Option<String> {
    let range = find_section_range(contents, "package")?;
    let section_text = &contents[range];
    for line in section_text.lines().skip(1) {
        let trimmed = line.trim();
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        if key.trim() != "authors" {
            continue;
        }
        let value = value.trim();
        // authors = ["Name"]
        if let Some(inner) = value.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let first = inner.split(',').next()?.trim();
            return Some(unquote(first));
        }
    }
    None
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('"').trim_matches('\'').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_into_existing_dependencies() {
        let toml = r#"
[package]
name = "demo"
version = "0.1.0"

[dependencies]
"#;
        let updated = insert_dependency(toml, "crypto").unwrap();
        assert!(updated.contains("crypto = \"*\""));
        let manifest = Manifest::parse(&updated).unwrap();
        assert!(manifest.dependencies.iter().any(|(k, _)| k == "crypto"));
    }

    #[test]
    fn appends_dependencies_section_when_missing() {
        let toml = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n";
        let updated = insert_dependency(toml, "numpy").unwrap();
        assert!(updated.contains("[dependencies]"));
        assert!(updated.contains("numpy = \"*\""));
    }

    #[test]
    fn parse_without_link_section() {
        let toml = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n";
        let m = Manifest::parse(toml).unwrap();
        assert!(m.link.libs.is_empty());
        assert!(m.link.search.is_empty());
    }

    #[test]
    fn parse_link_libs_only() {
        let toml = r#"
[package]
name = "demo"

[link]
libs = ["sqlite3", "ssl"]
"#;
        let m = Manifest::parse(toml).unwrap();
        assert_eq!(m.link.libs, vec!["sqlite3", "ssl"]);
        assert!(m.link.search.is_empty());
        m.link.validate(Path::new("naice.toml")).unwrap();
    }

    #[test]
    fn parse_link_libs_and_search() {
        let toml = r#"
[package]
name = "demo"

[link]
libs = ["sqlite3"]
search = ["/opt/homebrew/lib", "/usr/local/lib"]
"#;
        let m = Manifest::parse(toml).unwrap();
        assert_eq!(m.link.libs, vec!["sqlite3"]);
        assert_eq!(
            m.link.search,
            vec!["/opt/homebrew/lib", "/usr/local/lib"]
        );
        m.link.validate(Path::new("proj/naice.toml")).unwrap();
    }

    #[test]
    fn reject_lib_starting_with_dash() {
        let link = LinkSection {
            libs: vec!["-lm".into()],
            search: vec![],
        };
        let err = link.validate(Path::new("naice.toml")).unwrap_err();
        assert!(err.message.contains("-lm"), "{err}");
        assert!(err.message.contains("naice.toml"), "{err}");
    }

    #[test]
    fn reject_lib_with_space() {
        let err = validate_link_lib("bad lib").unwrap_err();
        assert!(err.contains("bad lib"), "{err}");
    }

    #[test]
    fn reject_lib_with_slash() {
        let err = validate_link_lib("foo/bar").unwrap_err();
        assert!(err.contains("foo/bar"), "{err}");
    }

    #[test]
    fn reject_empty_lib() {
        let err = validate_link_lib("").unwrap_err();
        assert!(err.contains("vazio"), "{err}");
    }

    #[test]
    fn reject_search_starting_with_dash() {
        let err = validate_search_path("-L/tmp").unwrap_err();
        assert!(err.contains("-L/tmp"), "{err}");
    }

    #[test]
    fn reject_empty_search() {
        let err = validate_search_path("").unwrap_err();
        assert!(err.contains("vazio"), "{err}");
    }

    #[test]
    fn merge_link_libs_order_and_dedup() {
        let catalog = vec!["foo".to_string(), "bar".to_string()];
        let toml = vec!["bar".to_string(), "baz".to_string(), "m".to_string()];
        let cli = vec!["baz".to_string(), "qux".to_string(), "foo".to_string()];
        let merged = merge_link_libs(&catalog, &toml, &cli);
        assert_eq!(merged, vec!["foo", "bar", "baz", "qux"]);
        assert!(!merged.iter().any(|l| l == "m"));
    }

    #[test]
    fn find_naice_toml_walks_up() {
        let dir = tempfile_dir();
        let nested = dir.join("a").join("b");
        fs::create_dir_all(&nested).unwrap();
        let manifest = dir.join("naice.toml");
        fs::write(&manifest, "[package]\nname = \"x\"\n").unwrap();
        let found = find_naice_toml(&nested.join("main.naice")).unwrap();
        assert_eq!(found, manifest);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_search_dot_relative_to_manifest_dir() {
        let dir = tempfile_dir();
        fs::write(dir.join("naice.toml"), "[package]\nname = \"x\"\n").unwrap();
        let abs = dir.canonicalize().unwrap();
        let resolved = resolve_search_paths(&dir, &[".".into()]).unwrap();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0], abs.to_string_lossy());
        // Absolute entries pass through (canonicalized when they exist).
        let abs_resolved = resolve_search_paths(&dir, &[abs.to_string_lossy().into()]).unwrap();
        assert_eq!(abs_resolved[0], abs.to_string_lossy());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_search_link_demo_style_from_repo() {
        // Mirrors examples/link_demo: search = ["."] must become the demo dir,
        // not the process cwd.
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/link_demo");
        let abs = manifest_dir.canonicalize().expect("examples/link_demo");
        let resolved = resolve_search_paths(&manifest_dir, &[".".into()]).unwrap();
        assert_eq!(resolved, vec![abs.to_string_lossy().into_owned()]);
        let argv = {
            // Sanity: linker argv would carry -L<abs>/…
            format!("-L{}", resolved[0])
        };
        assert!(
            argv.ends_with("examples/link_demo") || argv.contains("examples/link_demo"),
            "{argv}"
        );
    }

    fn tempfile_dir() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "naice-pkg-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }
}
