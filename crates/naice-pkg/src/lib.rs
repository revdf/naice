//! NPMX — nAIce Package Manager (Phase 4: local registry via `naice.toml`).

use std::fs;
use std::path::Path;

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

/// Minimal project manifest backed by `naice.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub dependencies: Vec<(String, String)>,
}

impl Manifest {
    /// Parse package metadata and `[dependencies]` from TOML text.
    pub fn parse(contents: &str) -> Result<Self, PkgError> {
        let name = find_string_field(contents, "package", "name")
            .unwrap_or_else(|| "unnamed".into());
        let version = find_string_field(contents, "package", "version")
            .unwrap_or_else(|| "0.0.0".into());
        let author = find_string_field(contents, "package", "author")
            .or_else(|| find_first_author_array(contents));
        let dependencies = parse_dependencies(contents)?;
        Ok(Self {
            name,
            version,
            author,
            dependencies,
        })
    }
}

/// Read `naice.toml` from `dir` (or `path` if it points at the file itself).
pub fn read_manifest(path: &Path) -> Result<(String, Manifest), PkgError> {
    let file = resolve_manifest_path(path);
    let contents = fs::read_to_string(&file).map_err(|e| PkgError {
        message: format!("não foi possível ler {}: {e}", file.display()),
    })?;
    let manifest = Manifest::parse(&contents)?;
    Ok((contents, manifest))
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

fn resolve_manifest_path(path: &Path) -> std::path::PathBuf {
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
    (&s[..range.start], &s[range.start..range.end], &s[range.end..])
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
    s.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string()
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
        assert!(manifest
            .dependencies
            .iter()
            .any(|(k, _)| k == "crypto"));
    }

    #[test]
    fn appends_dependencies_section_when_missing() {
        let toml = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n";
        let updated = insert_dependency(toml, "numpy").unwrap();
        assert!(updated.contains("[dependencies]"));
        assert!(updated.contains("numpy = \"*\""));
    }
}
