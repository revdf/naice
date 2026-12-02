//! nAIce CLI — compiler driver and NPMX entry point.

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use naice_codegen::compile_to_executable;
use naice_lexer::format_source;
use naice_parser::parse_source;
use naice_pkg::add_dependency;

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
                Ok((file, out)) => match cmd_build(&file, out.as_deref()) {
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

fn parse_build_args(args: &[String]) -> Result<(PathBuf, Option<String>), String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                let path = args
                    .get(i)
                    .ok_or_else(|| "uso: naice build <arquivo.naice> [-o <saida>]".to_string())?;
                output = Some(path.clone());
            }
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
    let input = input.ok_or_else(|| "uso: naice build <arquivo.naice> [-o <saida>]".to_string())?;
    Ok((input, output))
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

fn cmd_build(
    input: &Path,
    maybe_out: Option<&str>,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    if !input.exists() {
        return Err(format!("arquivo não encontrado: {}", input.display()).into());
    }

    let source = std::fs::read_to_string(input)?;
    let program = parse_source(&source)?;

    let output_stem = resolve_output_stem(input, maybe_out);
    if let Some(parent) = output_stem.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let module_name = output_stem
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("naice_module");

    let artifacts = compile_to_executable(&program, module_name, &output_stem)?;

    println!("compilado: {}", artifacts.binary_path.display());
    println!("IR LLVM:   {}", artifacts.ir_path.display());
    println!("objeto:    {}", artifacts.object_path.display());
    Ok(ExitCode::SUCCESS)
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
  build <arquivo.naice> [-o <saida>]
                          Compilar para binário nativo (LLVM)
  run <arquivo.naice>     Compilar e executar
  fmt <arquivo.naice> [--inplace]
                          Normalizar sinônimos e indentação
  add <pacote>            Adicionar dependência ao naice.toml (NPMX)
  version                 Mostrar versão
  help                    Mostrar esta ajuda
"
    );
}
