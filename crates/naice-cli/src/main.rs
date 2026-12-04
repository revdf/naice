//! nAIce CLI — compiler driver and NPMX entry point.

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use naice_ast::Diagnostic;
use naice_codegen::{compile_to_executable, CompileArtifacts, LinkRequest};
use naice_lexer::format_source;
use naice_parser::parse_source_detailed;
use naice_pkg::{
    add_dependency, find_naice_toml, read_manifest, resolve_search_paths, validate_link_lib,
    LinkSection,
};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("version") | Some("--version") | Some("-V") => {
            println!("nAIce {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("help") | Some("--help") | Some("-h") | None => {
            print_help();
            ExitCode::SUCCESS
        }
        Some("build") => {
            let rest: Vec<String> = args.collect();
            match parse_build_args(&rest) {
                Ok(opts) => cmd_build(&opts),
                Err(msg) => {
                    eprintln!("{msg}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("run") => {
            let rest: Vec<String> = args.collect();
            match parse_run_args(&rest) {
                Ok(opts) => cmd_run(&opts),
                Err(msg) => {
                    eprintln!("{msg}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("fmt") => {
            let rest: Vec<String> = args.collect();
            match parse_fmt_args(&rest) {
                Ok((file, inplace)) => match cmd_fmt(&file, inplace) {
                    Ok(code) => code,
                    Err(err) => {
                        eprintln!("erro: {err}");
                        ExitCode::FAILURE
                    }
                },
                Err(msg) => {
                    eprintln!("{msg}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("add") => {
            let package = match args.next() {
                Some(p) => p,
                None => {
                    eprintln!("uso: naice add <pacote>");
                    return ExitCode::FAILURE;
                }
            };
            match cmd_add(&package) {
                Ok(code) => code,
                Err(err) => {
                    eprintln!("erro: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Some(cmd) => {
            eprintln!("comando ainda não implementado: {cmd}");
            eprintln!("execute `naice help` para ver os comandos planejados.");
            ExitCode::FAILURE
        }
    }
}

enum CompileError {
    /// Parser/codegen diagnostic already printed to stderr.
    Diagnosed,
    Other(String),
}

struct BuildOpts {
    input: PathBuf,
    output: Option<String>,
    link_libs: Vec<String>,
    verbose: bool,
}

struct RunOpts {
    input: PathBuf,
    link_libs: Vec<String>,
    verbose: bool,
}

fn parse_build_args(args: &[String]) -> Result<BuildOpts, String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<String> = None;
    let mut link_libs: Vec<String> = Vec::new();
    let mut verbose = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                let path = args.get(i).ok_or_else(|| {
                    "uso: naice build <arquivo.naice> [-o <saida>] [--link <lib>] [--verbose]"
                        .to_string()
                })?;
                output = Some(path.clone());
            }
            "--link" => {
                i += 1;
                let lib = args.get(i).ok_or_else(|| {
                    "uso: naice build <arquivo.naice> [--link <lib>]".to_string()
                })?;
                link_libs.push(lib.clone());
            }
            "--verbose" | "-v" => verbose = true,
            flag if flag.starts_with('-') => {
                return Err(format!("opção desconhecida: {flag}"));
            }
            path => {
                if input.is_some() {
                    return Err("apenas um arquivo de entrada é aceito".into());
                }
                input = Some(PathBuf::from(path));
            }
        }
        i += 1;
    }
    let input = input.ok_or_else(|| {
        "uso: naice build <arquivo.naice> [-o <saida>] [--link <lib>] [--verbose]".to_string()
    })?;
    Ok(BuildOpts {
        input,
        output,
        link_libs,
        verbose,
    })
}

fn parse_run_args(args: &[String]) -> Result<RunOpts, String> {
    let mut input: Option<PathBuf> = None;
    let mut link_libs: Vec<String> = Vec::new();
    let mut verbose = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--link" => {
                i += 1;
                let lib = args
                    .get(i)
                    .ok_or_else(|| "uso: naice run <arquivo.naice> [--link <lib>]".to_string())?;
                link_libs.push(lib.clone());
            }
            "--verbose" | "-v" => verbose = true,
            flag if flag.starts_with('-') => {
                return Err(format!("opção desconhecida: {flag}"));
            }
            path => {
                if input.is_some() {
                    return Err("apenas um arquivo de entrada é aceito".into());
                }
                input = Some(PathBuf::from(path));
            }
        }
        i += 1;
    }
    let input = input
        .ok_or_else(|| "uso: naice run <arquivo.naice> [--link <lib>] [--verbose]".to_string())?;
    Ok(RunOpts {
        input,
        link_libs,
        verbose,
    })
}

fn parse_fmt_args(args: &[String]) -> Result<(PathBuf, bool), String> {
    let mut input: Option<PathBuf> = None;
    let mut inplace = false;
    for arg in args {
        match arg.as_str() {
            "-i" | "--inplace" => inplace = true,
            flag if flag.starts_with('-') => {
                return Err(format!("opção desconhecida: {flag}"));
            }
            path => {
                if input.is_some() {
                    return Err("apenas um arquivo de entrada é aceito".into());
                }
                input = Some(PathBuf::from(path));
            }
        }
    }
    let input = input.ok_or_else(|| "uso: naice fmt <arquivo.naice> [--inplace]".to_string())?;
    Ok((input, inplace))
}

fn file_label(input: &Path) -> String {
    input
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_else(|| input.to_str().unwrap_or("<input>"))
        .to_string()
}

fn emit_e007(message: impl Into<String>, file: impl Into<String>) {
    Diagnostic::at_file("E007", message, file).emit();
}

fn validate_cli_libs(libs: &[String]) -> Result<(), CompileError> {
    for lib in libs {
        if let Err(msg) = validate_link_lib(lib) {
            emit_e007(msg, "<cli>");
            return Err(CompileError::Diagnosed);
        }
    }
    Ok(())
}

/// Load `[link]` from the nearest `naice.toml` above the source file (if any).
/// Relative `search` paths are resolved against the manifest directory.
fn load_project_link(input: &Path, verbose: bool) -> Result<LinkSection, CompileError> {
    let Some(manifest_path) = find_naice_toml(input) else {
        if verbose {
            eprintln!(
                "verbose: nenhum naice.toml encontrado a partir de {}",
                input.display()
            );
        }
        return Ok(LinkSection::default());
    };

    if verbose {
        eprintln!("verbose: naice.toml = {}", manifest_path.display());
    }

    let (_raw, mut manifest) = read_manifest(&manifest_path).map_err(|e| {
        emit_e007(e.message, manifest_path.display().to_string());
        CompileError::Diagnosed
    })?;

    let manifest_dir = manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let resolved = resolve_search_paths(manifest_dir, &manifest.link.search).map_err(|msg| {
        emit_e007(
            format!("{msg} — [link].search em {}", manifest_path.display()),
            manifest_path.display().to_string(),
        );
        CompileError::Diagnosed
    })?;
    manifest.link.search = resolved;

    if verbose && (!manifest.link.libs.is_empty() || !manifest.link.search.is_empty()) {
        eprintln!(
            "verbose: [link] libs={:?} search={:?}",
            manifest.link.libs, manifest.link.search
        );
    }
    Ok(manifest.link)
}

fn compile_program(
    input: &Path,
    output_stem: &Path,
    cli_libs: &[String],
    verbose: bool,
) -> Result<CompileArtifacts, CompileError> {
    if !input.exists() {
        return Err(CompileError::Other(format!(
            "arquivo não encontrado: {}",
            input.display()
        )));
    }

    let source = std::fs::read_to_string(input)
        .map_err(|e| CompileError::Other(format!("falha ao ler {}: {e}", input.display())))?;
    let label = file_label(input);

    let program = match parse_source_detailed(&source) {
        Ok(p) => p,
        Err(err) => {
            err.to_diagnostic(&label, &source).emit();
            return Err(CompileError::Diagnosed);
        }
    };

    if let Some(parent) = output_stem.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| CompileError::Other(format!("falha ao criar diretório: {e}")))?;
        }
    }

    let module_name = output_stem
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("naice_module");

    let project_link = load_project_link(input, verbose)?;
    let link = LinkRequest {
        toml_libs: project_link.libs,
        cli_libs: cli_libs.to_vec(),
        search: project_link.search,
        verbose,
    };

    match compile_to_executable(&program, module_name, output_stem, &link) {
        Ok(artifacts) => Ok(artifacts),
        Err(err) => {
            err.to_diagnostic(&label, &source).emit();
            Err(CompileError::Diagnosed)
        }
    }
}

fn report_compile_error(err: CompileError) -> ExitCode {
    if let CompileError::Other(msg) = err {
        eprintln!("erro: {msg}");
    }
    ExitCode::FAILURE
}

fn cmd_build(opts: &BuildOpts) -> ExitCode {
    if let Err(err) = validate_cli_libs(&opts.link_libs) {
        return report_compile_error(err);
    }
    let output_stem = resolve_output_stem(&opts.input, opts.output.as_deref());
    match compile_program(&opts.input, &output_stem, &opts.link_libs, opts.verbose) {
        Ok(artifacts) => {
            println!("compilado: {}", artifacts.binary_path.display());
            println!("IR LLVM:   {}", artifacts.ir_path.display());
            println!("objeto:    {}", artifacts.object_path.display());
            ExitCode::SUCCESS
        }
        Err(err) => report_compile_error(err),
    }
}

fn cmd_run(opts: &RunOpts) -> ExitCode {
    if let Err(err) = validate_cli_libs(&opts.link_libs) {
        return report_compile_error(err);
    }
    let stem = opts
        .input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("naice_run");
    let tmp_stem = env::temp_dir().join(format!(
        "naice-run-{}-{}-{}",
        std::process::id(),
        stem,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));

    let artifacts = match compile_program(&opts.input, &tmp_stem, &opts.link_libs, opts.verbose)
    {
        Ok(a) => a,
        Err(err) => return report_compile_error(err),
    };

    let binary = artifacts.binary_path.clone();
    let ir = artifacts.ir_path.clone();
    let obj = artifacts.object_path.clone();

    let status = match Command::new(&binary).status() {
        Ok(s) => s,
        Err(e) => {
            cleanup_temp(&binary, &ir, &obj);
            eprintln!("erro: falha ao executar {}: {e}", binary.display());
            return ExitCode::FAILURE;
        }
    };

    cleanup_temp(&binary, &ir, &obj);

    let code = status.code().unwrap_or(1);
    ExitCode::from(code.clamp(0, 255) as u8)
}

fn cleanup_temp(binary: &Path, ir: &Path, obj: &Path) {
    let _ = std::fs::remove_file(binary);
    let _ = std::fs::remove_file(ir);
    let _ = std::fs::remove_file(obj);
}

fn cmd_fmt(input: &Path, inplace: bool) -> Result<ExitCode, Box<dyn std::error::Error>> {
    if !input.exists() {
        return Err(format!("arquivo não encontrado: {}", input.display()).into());
    }

    let source = std::fs::read_to_string(input)?;
    let formatted = format_source(&source);

    if inplace {
        std::fs::write(input, &formatted)?;
        println!("formatado: {}", input.display());
    } else {
        print!("{formatted}");
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_add(package: &str) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let cwd = env::current_dir()?;
    let manifest = cwd.join("naice.toml");
    if !manifest.exists() {
        return Err("naice.toml não encontrado no diretório atual".into());
    }

    add_dependency(&manifest, package)?;
    println!("Added {package} to naice.toml");
    Ok(ExitCode::SUCCESS)
}

fn resolve_output_stem(input: &Path, maybe_out: Option<&str>) -> PathBuf {
    if let Some(out) = maybe_out {
        let out = PathBuf::from(out);
        // Accept `-o hello` or accidental `-o hello.ll` — strip known extensions.
        match out.extension().and_then(|e| e.to_str()) {
            Some("ll" | "o" | "naice") => out.with_extension(""),
            _ => out,
        }
    } else {
        // Default: ./<stem> in the current working directory.
        PathBuf::from(
            input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("a.out"),
        )
    }
}

fn print_help() {
    println!(
        "\
nAIce — Native Architecture for Interoperable Code Execution

Uso:
  naice <comando> [opções]

Comandos:
  build <arquivo.naice> [-o <saida>] [--link <lib>]… [--verbose]
                          Compilar para binário nativo (LLVM)
  run <arquivo.naice> [--link <lib>]… [--verbose]
                          Compilar e executar
  fmt <arquivo.naice> [--inplace]
                          Normalizar sinônimos e indentação
  add <pacote>            Adicionar dependência ao naice.toml (NPMX)
  version                 Mostrar versão
  help                    Mostrar esta ajuda

Linker: bibliotecas de `[link]` no naice.toml (descoberta a partir do .naice)
somam-se a `--link`. Use `--verbose` para ver o comando completo do clang.
"
    );
}
