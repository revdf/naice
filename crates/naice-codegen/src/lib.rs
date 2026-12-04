//! LLVM code generation backend for nAIce (inkwell / LLVM 19).
//!
//! Fase 2: `let`, aritmética Int/Float, `if`/`else`, `for` em ranges, funções tipadas.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use naice_bridge::c_abi::{self, BridgeType, CFunction};
use naice_pkg::merge_link_libs;

use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine,
};
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, FunctionType};
use inkwell::values::{
    BasicMetadataValueEnum, BasicValueEnum, FloatValue, FunctionValue, IntValue, PointerValue,
};
use inkwell::{AddressSpace, FloatPredicate, IntPredicate, OptimizationLevel};

use naice_ast::{
    BinaryOp, Block, Diagnostic, Expr, ExternCDecl, FnDecl, Item, Program, Stmt, StringPart,
    TypeExpr, UnaryOp, UseDecl,
};

#[derive(Debug)]
pub struct CodegenError {
    pub message: String,
    pub code: &'static str,
    /// Optional identifier to highlight in the source (e.g. undefined variable).
    pub name: Option<String>,
}

impl CodegenError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: "E003",
            name: None,
        }
    }

    fn undefined_var(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            message: "undefined variable".into(),
            code: "E002",
            name: Some(name),
        }
    }

    /// Convert into a colored, location-aware [`Diagnostic`].
    pub fn to_diagnostic(&self, file: &str, source: &str) -> Diagnostic {
        if self.code == "E002" {
            if let Some(ref name) = self.name {
                return Diagnostic::at_name(
                    "E002",
                    "undefined variable",
                    file,
                    source,
                    name,
                    format!("variable `{name}` not declared in this scope"),
                );
            }
        }
        Diagnostic::at_file(self.code, self.message.clone(), file)
    }
}

impl std::fmt::Display for CodegenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "erro de codegen: {}", self.message)
    }
}

impl std::error::Error for CodegenError {}

#[derive(Debug)]
pub struct CompileArtifacts {
    pub ir: String,
    pub ir_path: PathBuf,
    pub object_path: PathBuf,
    pub binary_path: PathBuf,
    pub uses_python: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NaiceType {
    Int,
    Float,
    Bool,
    Str,
}

#[derive(Debug, Clone)]
enum NaiceValue<'ctx> {
    Int(IntValue<'ctx>),
    Float(FloatValue<'ctx>),
    Bool(IntValue<'ctx>),
    Str(PointerValue<'ctx>),
}

impl<'ctx> NaiceValue<'ctx> {
    fn ty(&self) -> NaiceType {
        match self {
            Self::Int(_) => NaiceType::Int,
            Self::Float(_) => NaiceType::Float,
            Self::Bool(_) => NaiceType::Bool,
            Self::Str(_) => NaiceType::Str,
        }
    }

    fn as_basic(&self) -> BasicValueEnum<'ctx> {
        match self {
            Self::Int(v) => (*v).into(),
            Self::Float(v) => (*v).into(),
            Self::Bool(v) => (*v).into(),
            Self::Str(v) => (*v).into(),
        }
    }
}

struct Variable<'ctx> {
    ptr: PointerValue<'ctx>,
    ty: NaiceType,
}

/// Extra linker inputs from `naice.toml` `[link]` and CLI `--link`.
#[derive(Debug, Clone, Default)]
pub struct LinkRequest {
    pub toml_libs: Vec<String>,
    pub cli_libs: Vec<String>,
    pub search: Vec<String>,
    pub verbose: bool,
}

/// Compile a nAIce [`Program`] to native binary via LLVM.
///
/// Libraries are merged as catalog `link_lib` → toml → CLI (`merge_link_libs`).
/// `-lm` is always passed once. `search` paths become `-L` before all `-l`.
pub fn compile_to_executable(
    program: &Program,
    module_name: &str,
    output_stem: &Path,
    link: &LinkRequest,
) -> Result<CompileArtifacts, CodegenError> {
    let (ir, uses_python, catalog_libs) = emit_ir_and_object(program, module_name, output_stem)?;
    let ir_path = output_stem.with_extension("ll");
    let object_path = output_stem.with_extension("o");
    let binary_path = output_stem.to_path_buf();

    let extra = merge_link_libs(&catalog_libs, &link.toml_libs, &link.cli_libs);
    link_with_clang(
        &object_path,
        &binary_path,
        uses_python,
        &link.search,
        &extra,
        link.verbose,
    )?;
    Ok(CompileArtifacts {
        ir,
        ir_path,
        object_path,
        binary_path,
        uses_python,
    })
}

/// Build the clang argv after the program name (object, -o, -L*, -lm, -l*).
///
/// Used by the linker driver and unit-tested for order / dedup of `-l` flags.
pub fn build_link_argv(
    object_path: &Path,
    binary_path: &Path,
    search: &[String],
    extra_libs: &[String],
) -> Vec<String> {
    let mut args = Vec::new();
    args.push(object_path.display().to_string());
    args.push("-o".into());
    args.push(binary_path.display().to_string());
    for path in search {
        args.push(format!("-L{path}"));
    }
    args.push("-lm".into());
    for lib in extra_libs {
        args.push(format!("-l{lib}"));
    }
    args
}

/// Emit LLVM IR only (no object / link).
pub fn emit_ir(program: &Program, module_name: &str) -> Result<String, CodegenError> {
    let context = Context::create();
    let module = context.create_module(module_name);
    let builder = context.create_builder();
    let mut cg = Codegen::new(&context, &module, &builder);
    cg.emit_program(program)?;
    if let Err(err) = module.verify() {
        return Err(CodegenError::new(format!("módulo LLVM inválido: {err}")));
    }
    Ok(module.print_to_string().to_string())
}

fn emit_ir_and_object(
    program: &Program,
    module_name: &str,
    output_stem: &Path,
) -> Result<(String, bool, Vec<String>), CodegenError> {
    let context = Context::create();
    let module = context.create_module(module_name);
    let builder = context.create_builder();
    let mut cg = Codegen::new(&context, &module, &builder);
    cg.emit_program(program)?;
    if let Err(err) = module.verify() {
        return Err(CodegenError::new(format!("módulo LLVM inválido: {err}")));
    }

    let uses_python = cg.uses_python;
    let catalog_libs = cg.extra_link_libs.clone();
    let ir = module.print_to_string().to_string();
    let ir_path = output_stem.with_extension("ll");
    let object_path = output_stem.with_extension("o");
    std::fs::write(&ir_path, &ir)
        .map_err(|e| CodegenError::new(format!("falha ao escrever {}: {e}", ir_path.display())))?;
    write_object_file(&module, &object_path)?;
    Ok((ir, uses_python, catalog_libs))
}

fn write_object_file(module: &Module<'_>, object_path: &Path) -> Result<(), CodegenError> {
    Target::initialize_native(&InitializationConfig::default())
        .map_err(|e| CodegenError::new(format!("falha ao inicializar target nativo: {e}")))?;

    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple)
        .map_err(|e| CodegenError::new(format!("target inválido ({triple}): {e}")))?;

    let cpu = TargetMachine::get_host_cpu_name();
    let features = TargetMachine::get_host_cpu_features();
    let machine = target
        .create_target_machine(
            &triple,
            cpu.to_str().unwrap_or("generic"),
            features.to_str().unwrap_or(""),
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or_else(|| CodegenError::new("não foi possível criar TargetMachine"))?;

    module.set_triple(&triple);
    module.set_data_layout(&machine.get_data_layout());
    machine
        .write_to_file(module, FileType::Object, object_path)
        .map_err(|e| CodegenError::new(format!("falha ao emitir objeto: {e}")))?;
    Ok(())
}

fn link_with_clang(
    object_path: &Path,
    binary_path: &Path,
    uses_python: bool,
    search: &[String],
    extra_libs: &[String],
    verbose: bool,
) -> Result<(), CodegenError> {
    let clang = std::env::var("CC").unwrap_or_else(|_| "clang".into());
    let mut cmd = Command::new(&clang);
    for arg in build_link_argv(object_path, binary_path, search, extra_libs) {
        cmd.arg(arg);
    }

    if uses_python {
        let lib_dir = find_naice_bridge_lib_dir()?;
        let rpath = lib_dir.canonicalize().unwrap_or_else(|_| lib_dir.clone());
        cmd.arg(format!("-L{}", lib_dir.display()));
        cmd.arg("-lnaice_bridge");
        cmd.arg(format!("-Wl,-rpath,{}", rpath.display()));
    }

    if verbose {
        let mut shown = vec![clang.clone()];
        for arg in cmd.get_args() {
            shown.push(arg.to_string_lossy().into_owned());
        }
        eprintln!("verbose: link: {}", shown.join(" "));
    }

    let output = cmd
        .output()
        .map_err(|e| CodegenError::new(format!("falha ao executar {clang}: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if let Some(sym) = extract_undefined_symbol(&stderr) {
            return Err(CodegenError {
                message: format!(
                    "símbolo `{sym}` não encontrado no link — tente `naice build --link <lib>` \
                     (ex.: `--link m`) ou declare em `[link]` no naice.toml\n\n\
                     --- saída do linker ---\n{stderr}"
                ),
                code: "E004",
                name: Some(sym),
            });
        }
        return Err(CodegenError::new(format!(
            "linkagem com {clang} falhou:\n{stderr}"
        )));
    }
    Ok(())
}

/// Best-effort parse of common linker diagnostics for a missing symbol.
fn extract_undefined_symbol(stderr: &str) -> Option<String> {
    for line in stderr.lines() {
        // ld: undefined reference to `foo'
        if let Some(rest) = line.split("undefined reference to ").nth(1) {
            let sym = rest
                .trim()
                .trim_matches('`')
                .trim_matches('\'')
                .trim_matches('"');
            if !sym.is_empty() {
                return Some(sym.to_string());
            }
        }
        // ld: undefined symbol: foo
        if let Some(rest) = line.split("undefined symbol:").nth(1) {
            let sym = rest.trim().trim_matches('`').trim_matches('\'').trim_matches('"');
            if !sym.is_empty() {
                return Some(sym.to_string());
            }
        }
    }
    None
}

/// Localiza o diretório que contém `libnaice_bridge.so` (cdylib).
fn find_naice_bridge_lib_dir() -> Result<PathBuf, CodegenError> {
    if let Ok(dir) = std::env::var("NAICE_BRIDGE_LIB_DIR") {
        let p = PathBuf::from(dir);
        if p.join("libnaice_bridge.so").exists() || p.join("libnaice_bridge.dylib").exists() {
            return Ok(p);
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.to_path_buf());
            // cargo target/<profile>/deps → sobe um nível
            if let Some(grand) = parent.parent() {
                candidates.push(grand.to_path_buf());
            }
        }
    }

    if let Ok(target) = std::env::var("CARGO_TARGET_DIR") {
        candidates.push(PathBuf::from(&target).join("debug"));
        candidates.push(PathBuf::from(&target).join("release"));
    }

    let manifest_target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    candidates.push(manifest_target.join("debug"));
    candidates.push(manifest_target.join("release"));

    for dir in candidates {
        let so = dir.join("libnaice_bridge.so");
        let dylib = dir.join("libnaice_bridge.dylib");
        if so.exists() || dylib.exists() {
            return Ok(dir);
        }
    }

    Err(CodegenError::new(
        "libnaice_bridge.so não encontrado — compile o workspace (`cargo build -p naice-bridge`) \
         ou defina NAICE_BRIDGE_LIB_DIR",
    ))
}

struct Codegen<'ctx, 'a> {
    context: &'ctx Context,
    module: &'a Module<'ctx>,
    builder: &'a Builder<'ctx>,
    printf: FunctionValue<'ctx>,
    functions: HashMap<String, FunctionValue<'ctx>>,
    /// Declared return types (None = void/unit).
    fn_returns: HashMap<String, Option<NaiceType>>,
    variables: HashMap<String, Variable<'ctx>>,
    current_fn: Option<FunctionValue<'ctx>>,
    /// Imported C modules from `use c.math` / `use c.stdio`.
    c_modules: HashSet<String>,
    /// Imported Python modules from `use python.math` / `use python.numpy as np`.
    python_modules: HashSet<String>,
    /// `use c.math as m` / `use python.numpy as np` → alias expansion.
    use_aliases: HashMap<String, Vec<String>>,
    /// Whether the program needs linking against `libnaice_bridge` (PyO3).
    uses_python: bool,
    py_runtime: Option<FunctionValue<'ctx>>,
    str_counter: usize,
    block_counter: usize,
    /// Return BridgeType for `extern c fn` / catalog symbols registered for direct calls.
    c_bridge_rets: HashMap<String, BridgeType>,
    /// Extra linker libs from catalog `link_lib` (excluding the always-linked `m`), insertion order.
    extra_link_libs: Vec<String>,
}

impl<'ctx, 'a> Codegen<'ctx, 'a> {
    fn new(context: &'ctx Context, module: &'a Module<'ctx>, builder: &'a Builder<'ctx>) -> Self {
        let ptr_ty = context.ptr_type(AddressSpace::default());
        let i32_ty = context.i32_type();
        let printf_ty = i32_ty.fn_type(&[BasicMetadataTypeEnum::from(ptr_ty)], true);
        let printf = module.add_function("printf", printf_ty, None);
        Self {
            context,
            module,
            builder,
            printf,
            functions: HashMap::new(),
            fn_returns: HashMap::new(),
            variables: HashMap::new(),
            current_fn: None,
            c_modules: HashSet::new(),
            python_modules: HashSet::new(),
            use_aliases: HashMap::new(),
            uses_python: false,
            py_runtime: None,
            str_counter: 0,
            block_counter: 0,
            c_bridge_rets: HashMap::new(),
            extra_link_libs: Vec::new(),
        }
    }

    fn i64(&self) -> inkwell::types::IntType<'ctx> {
        self.context.i64_type()
    }

    fn i32(&self) -> inkwell::types::IntType<'ctx> {
        self.context.i32_type()
    }

    fn f64(&self) -> inkwell::types::FloatType<'ctx> {
        self.context.f64_type()
    }

    fn bool_ty(&self) -> inkwell::types::IntType<'ctx> {
        self.context.bool_type()
    }

    fn ptr_ty(&self) -> inkwell::types::PointerType<'ctx> {
        self.context.ptr_type(AddressSpace::default())
    }

    fn fresh(&mut self, prefix: &str) -> String {
        self.block_counter += 1;
        format!("{prefix}.{}", self.block_counter)
    }

    fn map_type_expr(ty: &TypeExpr) -> Result<NaiceType, CodegenError> {
        match ty {
            TypeExpr::Named(name) => match name.as_str() {
                "Int" | "int" | "i32" | "i64" => Ok(NaiceType::Int),
                "Float" | "float" | "double" | "f64" => Ok(NaiceType::Float),
                "Bool" | "bool" => Ok(NaiceType::Bool),
                "String" | "str" | "string" => Ok(NaiceType::Str),
                "void" => Err(CodegenError::new("void não é um tipo de valor")),
                other => Err(CodegenError::new(format!("tipo desconhecido: {other}"))),
            },
            TypeExpr::Generic { name, .. } => Err(CodegenError::new(format!(
                "tipo genérico ainda não suportado no codegen: {name}"
            ))),
        }
    }

    fn llvm_type(&self, ty: NaiceType) -> BasicTypeEnum<'ctx> {
        match ty {
            NaiceType::Int => self.i64().into(),
            NaiceType::Float => self.f64().into(),
            NaiceType::Bool => self.bool_ty().into(),
            NaiceType::Str => self.ptr_ty().into(),
        }
    }

    fn emit_program(&mut self, program: &Program) -> Result<(), CodegenError> {
        // Pass 0: register bridges (`use c.math`, …).
        for item in &program.items {
            if let Item::Use(u) = item {
                self.register_use(u)?;
            }
        }
        // Pass 1: declare `extern c fn` (before user fns so collisions are detected).
        for item in &program.items {
            if let Item::ExternC(e) = item {
                self.declare_extern_c(e)?;
            }
        }
        // Pass 2: declare nAIce functions.
        for item in &program.items {
            if let Item::Fn(f) = item {
                self.declare_function(f)?;
            }
        }
        // Pass 3: emit bodies.
        for item in &program.items {
            if let Item::Fn(f) = item {
                self.emit_function_body(f)?;
            }
        }
        Ok(())
    }

    /// Map a type in an `extern c fn` signature to a [`BridgeType`].
    fn map_extern_bridge_type(ty: &TypeExpr) -> Result<BridgeType, CodegenError> {
        match ty {
            TypeExpr::Named(name) => match name.as_str() {
                "Int" | "int" | "i64" => Ok(BridgeType::Int),
                "CInt" => Ok(BridgeType::CInt),
                "Float" | "float" | "f64" | "double" => Ok(BridgeType::Float),
                "String" | "str" | "string" => Ok(BridgeType::Str),
                "void" => Ok(BridgeType::Void),
                "Bool" | "bool" => Err(CodegenError {
                    message: "Bool não é aceito em `extern c` — o `_Bool` do C tem 1 byte; \
                              use `CInt` (int do C) para valores booleanos"
                        .into(),
                    code: "E005",
                    name: Some(name.clone()),
                }),
                // i32 is the same lexer token as i64 — steer users to CInt.
                "i32" => Err(CodegenError {
                    message: "em `extern c`, use `CInt` para o int do C (i32) ou `Int` para i64; \
                              o lexer não distingue `i32` de `i64`"
                        .into(),
                    code: "E005",
                    name: Some(name.clone()),
                }),
                other => Err(CodegenError {
                    message: format!(
                        "tipo `{other}` não é aceito em `extern c` — use Int, CInt, Float, \
                         String ou void"
                    ),
                    code: "E005",
                    name: Some(other.to_string()),
                }),
            },
            TypeExpr::Generic { name, .. } => Err(CodegenError {
                message: format!(
                    "tipo genérico `{name}` não é aceito em `extern c` — use Int, CInt, Float, \
                     String ou void"
                ),
                code: "E005",
                name: Some(name.clone()),
            }),
        }
    }

    fn declare_extern_c(&mut self, decl: &ExternCDecl) -> Result<(), CodegenError> {
        if self.functions.contains_key(&decl.name) {
            return Err(CodegenError {
                message: format!(
                    "nome `{}` já declarado — colisão entre `extern c fn` e outra declaração",
                    decl.name
                ),
                code: "E006",
                name: Some(decl.name.clone()),
            });
        }

        let mut params: Vec<BridgeType> = Vec::with_capacity(decl.params.len());
        for p in &decl.params {
            let bt = Self::map_extern_bridge_type(&p.ty)?;
            if bt == BridgeType::Void {
                return Err(CodegenError {
                    message: "parâmetro `void` inválido em `extern c fn`".into(),
                    code: "E005",
                    name: Some(p.name.clone()),
                });
            }
            params.push(bt);
        }

        let ret = match &decl.return_type {
            None => BridgeType::Void,
            Some(TypeExpr::Named(n)) if n == "void" => BridgeType::Void,
            Some(ty) => Self::map_extern_bridge_type(ty)?,
        };

        let function = self.ensure_c_symbol(&decl.name, &params, ret)?;
        self.functions.insert(decl.name.clone(), function);
        self.c_bridge_rets.insert(decl.name.clone(), ret);
        // nAIce-side return for calls: CInt widens to Int.
        let naice_ret = match ret {
            BridgeType::Void => None,
            BridgeType::CInt | BridgeType::Int => Some(NaiceType::Int),
            BridgeType::Float => Some(NaiceType::Float),
            BridgeType::Str => Some(NaiceType::Str),
        };
        self.fn_returns.insert(decl.name.clone(), naice_ret);
        Ok(())
    }

    fn register_use(&mut self, use_decl: &UseDecl) -> Result<(), CodegenError> {
        if use_decl.path.is_empty() {
            return Err(CodegenError::new("`use` sem caminho"));
        }
        match use_decl.path[0].as_str() {
            "c" => {
                if use_decl.path.len() < 2 {
                    return Err(CodegenError::new(
                        "esperado `use c.<modulo>` (ex.: `use c.math`)",
                    ));
                }
                let module = &use_decl.path[1];
                if !c_abi::is_known_c_module(module) {
                    return Err(CodegenError::new(format!(
                        "módulo C desconhecido: c.{module}"
                    )));
                }
                if use_decl.path.len() > 2 {
                    return Err(CodegenError::new(
                        "use C MVP importa o módulo inteiro (`use c.math`), não funções individuais",
                    ));
                }
                self.c_modules.insert(module.clone());
                if let Some(alias) = &use_decl.alias {
                    self.use_aliases
                        .insert(alias.clone(), use_decl.path.clone());
                }
                Ok(())
            }
            "python" => {
                if use_decl.path.len() < 2 {
                    return Err(CodegenError::new(
                        "esperado `use python.<modulo>` (ex.: `use python.math`)",
                    ));
                }
                let module = &use_decl.path[1];
                if use_decl.path.len() > 2 {
                    return Err(CodegenError::new(
                        "use Python MVP importa o módulo inteiro (`use python.math`)",
                    ));
                }
                self.python_modules.insert(module.clone());
                self.uses_python = true;
                if let Some(alias) = &use_decl.alias {
                    self.use_aliases
                        .insert(alias.clone(), use_decl.path.clone());
                }
                Ok(())
            }
            "rust" | "wasm" => Err(CodegenError::new(format!(
                "ponte `{}` ainda não habilitada",
                use_decl.path[0]
            ))),
            other => Err(CodegenError::new(format!(
                "ecossistema de `use` desconhecido: {other} — tente `use python.{other}` \
                 ou `use c.{other}`"
            ))),
        }
    }

    /// `c.math.sqrt` / `m.sqrt` → path segments.
    fn expr_path(expr: &Expr) -> Option<Vec<String>> {
        match expr {
            Expr::Ident(name) => Some(vec![name.clone()]),
            Expr::Field { object, field } => {
                let mut path = Self::expr_path(object)?;
                path.push(field.clone());
                Some(path)
            }
            _ => None,
        }
    }

    fn expand_path(&self, path: &[String]) -> Vec<String> {
        if path.is_empty() {
            return Vec::new();
        }
        if let Some(base) = self.use_aliases.get(&path[0]) {
            let mut expanded = base.clone();
            expanded.extend_from_slice(&path[1..]);
            expanded
        } else {
            path.to_vec()
        }
    }

    fn bridge_llvm_type(&self, ty: BridgeType) -> Option<BasicTypeEnum<'ctx>> {
        match ty {
            BridgeType::CInt => Some(self.i32().into()),
            BridgeType::Int => Some(self.i64().into()),
            BridgeType::Float => Some(self.f64().into()),
            BridgeType::Str => Some(self.ptr_ty().into()),
            BridgeType::Void => None,
        }
    }

    fn bridge_fn_type(
        &self,
        params: &[BridgeType],
        ret: BridgeType,
    ) -> Result<FunctionType<'ctx>, CodegenError> {
        let llvm_params: Result<Vec<_>, _> = params
            .iter()
            .map(|p| {
                self.bridge_llvm_type(*p)
                    .map(BasicMetadataTypeEnum::from)
                    .ok_or_else(|| CodegenError::new("parâmetro void inválido"))
            })
            .collect();
        let llvm_params = llvm_params?;
        Ok(match self.bridge_llvm_type(ret) {
            Some(r) => r.fn_type(&llvm_params, false),
            None => self.context.void_type().fn_type(&llvm_params, false),
        })
    }

    fn record_link_lib(&mut self, lib: Option<&str>) {
        if let Some(lib) = lib {
            // `-lm` is always passed by the linker driver; skip duplicates.
            if lib != "m" && !self.extra_link_libs.iter().any(|x| x == lib) {
                self.extra_link_libs.push(lib.to_string());
            }
        }
    }

    fn ensure_c_symbol(
        &mut self,
        c_name: &str,
        params: &[BridgeType],
        ret: BridgeType,
    ) -> Result<FunctionValue<'ctx>, CodegenError> {
        if let Some(existing) = self.module.get_function(c_name) {
            return Ok(existing);
        }
        let fn_ty = self.bridge_fn_type(params, ret)?;
        Ok(self.module.add_function(c_name, fn_ty, None))
    }

    fn ensure_c_extern(&mut self, spec: &CFunction) -> Result<FunctionValue<'ctx>, CodegenError> {
        self.record_link_lib(spec.link_lib);
        self.ensure_c_symbol(spec.c_name, spec.params, spec.ret)
    }

    fn emit_c_call(
        &mut self,
        module_and_fn: &[String],
        args: &[Expr],
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        if module_and_fn.len() < 2 {
            return Err(CodegenError::new(
                "chamada C incompleta — esperado c.<modulo>.<fn>(…)",
            ));
        }
        let module = &module_and_fn[0];
        if !self.c_modules.contains(module) {
            return Err(CodegenError::new(format!(
                "módulo `c.{module}` não importado — adicione `use c.{module}`"
            )));
        }

        let key: Vec<&str> = module_and_fn.iter().map(String::as_str).collect();
        let spec = c_abi::lookup_c_function(&key).ok_or_else(|| {
            CodegenError::new(format!(
                "função C desconhecida: c.{}",
                module_and_fn.join(".")
            ))
        })?;

        if args.len() != spec.params.len() {
            return Err(CodegenError::new(format!(
                "{} espera {} argumento(s), recebeu {}",
                spec.c_name,
                spec.params.len(),
                args.len()
            )));
        }

        let function = self.ensure_c_extern(spec)?;
        let mut call_args: Vec<BasicMetadataValueEnum> = Vec::new();
        for (arg_expr, &pty) in args.iter().zip(spec.params.iter()) {
            let val = self.emit_expr(arg_expr)?;
            let llvm_ty = self
                .bridge_llvm_type(pty)
                .ok_or_else(|| CodegenError::new("tipo de parâmetro C inválido"))?;
            let coerced = self.coerce_to_llvm(val, llvm_ty)?;
            call_args.push(coerced.into());
        }

        let call = self
            .builder
            .build_call(function, &call_args, &format!("c.{}", spec.c_name))
            .map_err(|e| CodegenError::new(e.to_string()))?;

        match spec.ret {
            BridgeType::Void => Ok(NaiceValue::Int(self.i64().const_int(0, false))),
            BridgeType::Float => Ok(NaiceValue::Float(
                call.try_as_basic_value()
                    .basic()
                    .ok_or_else(|| CodegenError::new("retorno Float esperado"))?
                    .into_float_value(),
            )),
            BridgeType::Int => Ok(NaiceValue::Int(
                call.try_as_basic_value()
                    .basic()
                    .ok_or_else(|| CodegenError::new("retorno Int esperado"))?
                    .into_int_value(),
            )),
            BridgeType::CInt => {
                let v = call
                    .try_as_basic_value()
                    .basic()
                    .ok_or_else(|| CodegenError::new("retorno CInt esperado"))?
                    .into_int_value();
                let wide = self
                    .builder
                    .build_int_s_extend(v, self.i64(), "cint.i64")
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                Ok(NaiceValue::Int(wide))
            }
            BridgeType::Str => Ok(NaiceValue::Str(
                call.try_as_basic_value()
                    .basic()
                    .ok_or_else(|| CodegenError::new("retorno String esperado"))?
                    .into_pointer_value(),
            )),
        }
    }

    fn ensure_python_runtime(&mut self) -> Result<FunctionValue<'ctx>, CodegenError> {
        if let Some(f) = self.py_runtime {
            return Ok(f);
        }
        let ptr = self.ptr_ty();
        let f64 = self.f64();
        let i64 = self.i64();
        // double naice_py_call_nf64(const char*, const char*, uint64_t, const double*)
        let fn_ty = f64.fn_type(
            &[
                BasicMetadataTypeEnum::from(ptr),
                BasicMetadataTypeEnum::from(ptr),
                BasicMetadataTypeEnum::from(i64),
                BasicMetadataTypeEnum::from(ptr),
            ],
            false,
        );
        let f = if let Some(existing) = self.module.get_function("naice_py_call_nf64") {
            existing
        } else {
            self.module.add_function("naice_py_call_nf64", fn_ty, None)
        };
        self.py_runtime = Some(f);
        self.uses_python = true;
        Ok(f)
    }

    /// `python.math.sqrt(…)` → `naice_py_call_nf64("math", "sqrt", n, args)`.
    fn emit_python_call(
        &mut self,
        module_and_fn: &[String],
        args: &[Expr],
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        if module_and_fn.len() < 2 {
            return Err(CodegenError::new(
                "chamada Python incompleta — esperado python.<modulo>.<fn>(…)",
            ));
        }
        let module_name = &module_and_fn[0];
        if !self.python_modules.contains(module_name) {
            return Err(CodegenError::new(format!(
                "módulo `python.{module_name}` não importado — adicione `use python.{module_name}`"
            )));
        }
        // MVP: um nível de atributo (`math.sqrt`), não `os.path.join`.
        if module_and_fn.len() != 2 {
            return Err(CodegenError::new(
                "Python MVP só suporta python.<modulo>.<func>(…) com um nível de atributo",
            ));
        }
        let func_name = &module_and_fn[1];

        let runtime = self.ensure_python_runtime()?;

        self.str_counter += 1;
        let mod_g = self
            .builder
            .build_global_string_ptr(module_name, &format!("py.mod.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let fn_g = self
            .builder
            .build_global_string_ptr(func_name, &format!("py.fn.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?;

        // Empacota argumentos como double[] (Int é promovido a Float).
        let n = args.len();
        let array_ty = self.f64().array_type(n as u32);
        let args_alloca = self
            .builder
            .build_alloca(array_ty, "py.args")
            .map_err(|e| CodegenError::new(e.to_string()))?;

        for (i, arg_expr) in args.iter().enumerate() {
            let val = self.emit_expr(arg_expr)?;
            let as_f = self.to_float(val)?;
            let idx = self.i64().const_int(i as u64, false);
            let gep = unsafe {
                self.builder
                    .build_gep(
                        array_ty,
                        args_alloca,
                        &[self.i64().const_int(0, false), idx],
                        "py.arg.ptr",
                    )
                    .map_err(|e| CodegenError::new(e.to_string()))?
            };
            self.builder
                .build_store(gep, as_f)
                .map_err(|e| CodegenError::new(e.to_string()))?;
        }

        // Ponteiro para o primeiro elemento (decay de array).
        let args_ptr = if n == 0 {
            self.ptr_ty().const_null()
        } else {
            unsafe {
                self.builder
                    .build_gep(
                        array_ty,
                        args_alloca,
                        &[
                            self.i64().const_int(0, false),
                            self.i64().const_int(0, false),
                        ],
                        "py.args.ptr",
                    )
                    .map_err(|e| CodegenError::new(e.to_string()))?
            }
        };

        let call = self
            .builder
            .build_call(
                runtime,
                &[
                    mod_g.as_pointer_value().into(),
                    fn_g.as_pointer_value().into(),
                    self.i64().const_int(n as u64, false).into(),
                    args_ptr.into(),
                ],
                "py.call",
            )
            .map_err(|e| CodegenError::new(e.to_string()))?;

        let ret = call
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CodegenError::new("retorno Float esperado da ponte Python"))?
            .into_float_value();
        Ok(NaiceValue::Float(ret))
    }

    fn declare_function(&mut self, decl: &FnDecl) -> Result<(), CodegenError> {
        if self.functions.contains_key(&decl.name) {
            return Err(CodegenError {
                message: format!(
                    "nome `{}` já declarado — colisão entre `fn` e `extern c fn`",
                    decl.name
                ),
                code: "E006",
                name: Some(decl.name.clone()),
            });
        }

        let is_main = decl.name == "main";
        let ret_naice = match &decl.return_type {
            None => None,
            Some(TypeExpr::Named(n)) if n == "void" => None,
            Some(ty) => Some(Self::map_type_expr(ty)?),
        };
        self.fn_returns.insert(decl.name.clone(), ret_naice);

        let param_types: Result<Vec<_>, _> = decl
            .params
            .iter()
            .map(|p| {
                let nt = Self::map_type_expr(&p.ty)?;
                Ok(BasicMetadataTypeEnum::from(self.llvm_type(nt)))
            })
            .collect();
        let param_types = param_types?;

        let fn_ty: FunctionType<'ctx> = if is_main {
            self.i32().fn_type(&param_types, false)
        } else if let Some(rt) = ret_naice {
            self.llvm_type(rt).fn_type(&param_types, false)
        } else {
            self.context.void_type().fn_type(&param_types, false)
        };

        let function = self.module.add_function(&decl.name, fn_ty, None);
        for (i, param) in decl.params.iter().enumerate() {
            if let Some(pv) = function.get_nth_param(i as u32) {
                pv.set_name(&param.name);
            }
        }
        self.functions.insert(decl.name.clone(), function);
        Ok(())
    }

    fn emit_function_body(&mut self, decl: &FnDecl) -> Result<(), CodegenError> {
        let function = *self
            .functions
            .get(&decl.name)
            .ok_or_else(|| CodegenError::new(format!("função não declarada: {}", decl.name)))?;

        self.current_fn = Some(function);
        self.variables.clear();

        let entry = self.context.append_basic_block(function, "entry");
        self.builder.position_at_end(entry);

        // Params → alloca + store (para permitir load/assign).
        for (i, param) in decl.params.iter().enumerate() {
            let nt = Self::map_type_expr(&param.ty)?;
            let alloca = self
                .builder
                .build_alloca(self.llvm_type(nt), &param.name)
                .map_err(|e| CodegenError::new(e.to_string()))?;
            let arg = function
                .get_nth_param(i as u32)
                .ok_or_else(|| CodegenError::new("parâmetro LLVM ausente"))?;
            self.builder
                .build_store(alloca, arg)
                .map_err(|e| CodegenError::new(e.to_string()))?;
            self.variables.insert(
                param.name.clone(),
                Variable {
                    ptr: alloca,
                    ty: nt,
                },
            );
        }

        self.emit_block_stmts(&decl.body)?;

        // Implicit return if needed.
        if let Some(block) = self.builder.get_insert_block() {
            if block.get_terminator().is_none() {
                self.emit_implicit_return(&decl.name)?;
            }
        }

        self.current_fn = None;
        Ok(())
    }

    fn emit_implicit_return(&mut self, name: &str) -> Result<(), CodegenError> {
        if name == "main" {
            self.builder
                .build_return(Some(&self.i32().const_int(0, false)))
                .map_err(|e| CodegenError::new(e.to_string()))?;
            return Ok(());
        }
        match self.fn_returns.get(name).copied().flatten() {
            None => {
                self.builder
                    .build_return(None)
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
            Some(NaiceType::Int) => {
                self.builder
                    .build_return(Some(&self.i64().const_int(0, false)))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
            Some(NaiceType::Float) => {
                self.builder
                    .build_return(Some(&self.f64().const_float(0.0)))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
            Some(NaiceType::Bool) => {
                self.builder
                    .build_return(Some(&self.bool_ty().const_int(0, false)))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
            Some(NaiceType::Str) => {
                let empty = self
                    .builder
                    .build_global_string_ptr("", "empty")
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                self.builder
                    .build_return(Some(&empty.as_pointer_value()))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
        }
        Ok(())
    }

    fn emit_block_stmts(&mut self, block: &Block) -> Result<(), CodegenError> {
        for stmt in &block.stmts {
            // Stop if the current block already has a terminator (e.g. return).
            if let Some(bb) = self.builder.get_insert_block() {
                if bb.get_terminator().is_some() {
                    break;
                }
            }
            self.emit_stmt(stmt)?;
        }
        Ok(())
    }

    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<(), CodegenError> {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            }
            | Stmt::Const { name, ty, value } => {
                let val = self.emit_expr(value)?;
                let nt = if let Some(t) = ty {
                    Self::map_type_expr(t)?
                } else {
                    val.ty()
                };
                let coerced = self.coerce(val, nt)?;
                let alloca = self
                    .builder
                    .build_alloca(self.llvm_type(nt), name)
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                self.builder
                    .build_store(alloca, coerced.as_basic())
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                self.variables.insert(
                    name.clone(),
                    Variable {
                        ptr: alloca,
                        ty: nt,
                    },
                );
                Ok(())
            }
            Stmt::Assign { name, value } => {
                let var = self
                    .variables
                    .get(name)
                    .ok_or_else(|| CodegenError::undefined_var(name))?;
                let ty = var.ty;
                let ptr = var.ptr;
                let val = self.emit_expr(value)?;
                let coerced = self.coerce(val, ty)?;
                self.builder
                    .build_store(ptr, coerced.as_basic())
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                Ok(())
            }
            Stmt::Expr(expr) => {
                self.emit_expr(expr)?;
                Ok(())
            }
            Stmt::Return(None) => {
                let name = self
                    .current_fn
                    .map(|f| f.get_name().to_str().unwrap_or("").to_string())
                    .unwrap_or_default();
                self.emit_implicit_return(&name)
            }
            Stmt::Return(Some(expr)) => self.emit_return_value(expr),
            Stmt::If {
                condition,
                then_block,
                else_block,
            } => self.emit_if(condition, then_block, else_block.as_ref()),
            Stmt::For {
                binding,
                iterable,
                body,
            } => self.emit_for(binding, iterable, body),
            Stmt::While { condition, body } => self.emit_while(condition, body),
        }
    }

    fn emit_return_value(&mut self, expr: &Expr) -> Result<(), CodegenError> {
        let name = self
            .current_fn
            .map(|f| f.get_name().to_str().unwrap_or("").to_string())
            .unwrap_or_default();
        let val = self.emit_expr(expr)?;

        if name == "main" {
            let as_int = match val {
                NaiceValue::Int(v) => self
                    .builder
                    .build_int_truncate(v, self.i32(), "ret.i32")
                    .map_err(|e| CodegenError::new(e.to_string()))?,
                other => {
                    let c = self.coerce(other, NaiceType::Int)?;
                    let NaiceValue::Int(v) = c else {
                        unreachable!()
                    };
                    self.builder
                        .build_int_truncate(v, self.i32(), "ret.i32")
                        .map_err(|e| CodegenError::new(e.to_string()))?
                }
            };
            self.builder
                .build_return(Some(&as_int))
                .map_err(|e| CodegenError::new(e.to_string()))?;
            return Ok(());
        }

        let expected = self.fn_returns.get(&name).copied().flatten();
        match expected {
            None => {
                self.builder
                    .build_return(None)
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
            Some(ty) => {
                let coerced = self.coerce(val, ty)?;
                self.builder
                    .build_return(Some(&coerced.as_basic()))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
        }
        Ok(())
    }

    fn emit_if(
        &mut self,
        condition: &Expr,
        then_block: &Block,
        else_block: Option<&Block>,
    ) -> Result<(), CodegenError> {
        let function = self
            .current_fn
            .ok_or_else(|| CodegenError::new("if fora de função"))?;

        let cond_val = self.emit_expr(condition)?;
        let cond_i1 = self.to_bool(cond_val)?;

        let then_bb = self
            .context
            .append_basic_block(function, &self.fresh("then"));
        let else_bb = self
            .context
            .append_basic_block(function, &self.fresh("else"));
        let merge_bb = self
            .context
            .append_basic_block(function, &self.fresh("merge"));

        self.builder
            .build_conditional_branch(cond_i1, then_bb, else_bb)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        // then
        self.builder.position_at_end(then_bb);
        self.emit_block_stmts(then_block)?;
        if self
            .builder
            .get_insert_block()
            .and_then(|b| b.get_terminator())
            .is_none()
        {
            self.builder
                .build_unconditional_branch(merge_bb)
                .map_err(|e| CodegenError::new(e.to_string()))?;
        }

        // else
        self.builder.position_at_end(else_bb);
        if let Some(eb) = else_block {
            self.emit_block_stmts(eb)?;
        }
        if self
            .builder
            .get_insert_block()
            .and_then(|b| b.get_terminator())
            .is_none()
        {
            self.builder
                .build_unconditional_branch(merge_bb)
                .map_err(|e| CodegenError::new(e.to_string()))?;
        }

        self.builder.position_at_end(merge_bb);
        Ok(())
    }

    fn emit_for(
        &mut self,
        binding: &str,
        iterable: &Expr,
        body: &Block,
    ) -> Result<(), CodegenError> {
        let Expr::Range { start, end } = iterable else {
            return Err(CodegenError::new("for MVP só aceita ranges `start..end`"));
        };

        let function = self
            .current_fn
            .ok_or_else(|| CodegenError::new("for fora de função"))?;

        let start_v = self.emit_expr(start)?;
        let end_v = self.emit_expr(end)?;
        let start_i = match self.coerce(start_v, NaiceType::Int)? {
            NaiceValue::Int(v) => v,
            _ => unreachable!(),
        };
        let end_i = match self.coerce(end_v, NaiceType::Int)? {
            NaiceValue::Int(v) => v,
            _ => unreachable!(),
        };

        // alloca for loop variable
        let alloca = self
            .builder
            .build_alloca(self.i64(), binding)
            .map_err(|e| CodegenError::new(e.to_string()))?;
        self.builder
            .build_store(alloca, start_i)
            .map_err(|e| CodegenError::new(e.to_string()))?;
        self.variables.insert(
            binding.to_string(),
            Variable {
                ptr: alloca,
                ty: NaiceType::Int,
            },
        );

        let header = self
            .context
            .append_basic_block(function, &self.fresh("loop_header"));
        let body_bb = self
            .context
            .append_basic_block(function, &self.fresh("loop_body"));
        let exit_bb = self
            .context
            .append_basic_block(function, &self.fresh("loop_exit"));

        self.builder
            .build_unconditional_branch(header)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        // header: i < end
        self.builder.position_at_end(header);
        let cur = self
            .builder
            .build_load(self.i64(), alloca, binding)
            .map_err(|e| CodegenError::new(e.to_string()))?
            .into_int_value();
        let cmp = self
            .builder
            .build_int_compare(IntPredicate::SLT, cur, end_i, "loop.cmp")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        self.builder
            .build_conditional_branch(cmp, body_bb, exit_bb)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        // body
        self.builder.position_at_end(body_bb);
        self.emit_block_stmts(body)?;
        if self
            .builder
            .get_insert_block()
            .and_then(|b| b.get_terminator())
            .is_none()
        {
            let cur2 = self
                .builder
                .build_load(self.i64(), alloca, &format!("{binding}.inc"))
                .map_err(|e| CodegenError::new(e.to_string()))?
                .into_int_value();
            let next = self
                .builder
                .build_int_add(cur2, self.i64().const_int(1, false), "i.next")
                .map_err(|e| CodegenError::new(e.to_string()))?;
            self.builder
                .build_store(alloca, next)
                .map_err(|e| CodegenError::new(e.to_string()))?;
            self.builder
                .build_unconditional_branch(header)
                .map_err(|e| CodegenError::new(e.to_string()))?;
        }

        self.builder.position_at_end(exit_bb);
        Ok(())
    }

    fn emit_while(&mut self, condition: &Expr, body: &Block) -> Result<(), CodegenError> {
        let function = self
            .current_fn
            .ok_or_else(|| CodegenError::new("while fora de função"))?;

        let header = self
            .context
            .append_basic_block(function, &self.fresh("while_header"));
        let body_bb = self
            .context
            .append_basic_block(function, &self.fresh("while_body"));
        let exit_bb = self
            .context
            .append_basic_block(function, &self.fresh("while_exit"));

        self.builder
            .build_unconditional_branch(header)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        self.builder.position_at_end(header);
        let cond_val = self.emit_expr(condition)?;
        let cond = self.to_bool(cond_val)?;
        self.builder
            .build_conditional_branch(cond, body_bb, exit_bb)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        self.builder.position_at_end(body_bb);
        self.emit_block_stmts(body)?;
        if self
            .builder
            .get_insert_block()
            .and_then(|b| b.get_terminator())
            .is_none()
        {
            self.builder
                .build_unconditional_branch(header)
                .map_err(|e| CodegenError::new(e.to_string()))?;
        }

        self.builder.position_at_end(exit_bb);
        Ok(())
    }

    fn emit_expr(&mut self, expr: &Expr) -> Result<NaiceValue<'ctx>, CodegenError> {
        match expr {
            Expr::Int(v) => Ok(NaiceValue::Int(self.i64().const_int(*v as u64, true))),
            Expr::Float(v) => Ok(NaiceValue::Float(self.f64().const_float(*v))),
            Expr::Bool(v) => Ok(NaiceValue::Bool(
                self.bool_ty().const_int(u64::from(*v), false),
            )),
            Expr::None => Err(CodegenError::new("`none` como valor ainda não suportado")),
            Expr::String(s) => {
                self.str_counter += 1;
                let name = format!("str.{}", self.str_counter);
                let g = self
                    .builder
                    .build_global_string_ptr(s, &name)
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                Ok(NaiceValue::Str(g.as_pointer_value()))
            }
            Expr::InterpolatedString(parts) => {
                // Text-only → global literal; with exprs → heap via emit_str_alloc.
                let mut buf = String::new();
                let mut has_expr = false;
                for part in parts {
                    match part {
                        StringPart::Text(t) => buf.push_str(t),
                        StringPart::Expr(_) => {
                            has_expr = true;
                            break;
                        }
                    }
                }
                if !has_expr {
                    return self.emit_expr(&Expr::String(buf));
                }
                let (fmt, values) = self.build_interp_format(parts)?;
                self.materialize_formatted(&fmt, values)
            }
            Expr::Ident(name) => self.load_var(name),
            Expr::Unary { op, expr } => self.emit_unary(*op, expr),
            Expr::Binary { left, op, right } => self.emit_binary(left, *op, right),
            Expr::Call { callee, args } => self.emit_call(callee, args),
            Expr::Range { .. } => Err(CodegenError::new(
                "range só é válido em `for … in start..end`",
            )),
            Expr::List(_) | Expr::Field { .. } | Expr::Index { .. } => Err(CodegenError::new(
                "expressão ainda não suportada no codegen",
            )),
        }
    }

    fn load_var(&self, name: &str) -> Result<NaiceValue<'ctx>, CodegenError> {
        let var = self
            .variables
            .get(name)
            .ok_or_else(|| CodegenError::undefined_var(name))?;
        let loaded = self
            .builder
            .build_load(self.llvm_type(var.ty), var.ptr, name)
            .map_err(|e| CodegenError::new(e.to_string()))?;
        Ok(match var.ty {
            NaiceType::Int => NaiceValue::Int(loaded.into_int_value()),
            NaiceType::Float => NaiceValue::Float(loaded.into_float_value()),
            NaiceType::Bool => NaiceValue::Bool(loaded.into_int_value()),
            NaiceType::Str => NaiceValue::Str(loaded.into_pointer_value()),
        })
    }

    fn emit_unary(&mut self, op: UnaryOp, expr: &Expr) -> Result<NaiceValue<'ctx>, CodegenError> {
        let v = self.emit_expr(expr)?;
        match op {
            UnaryOp::Neg => match v {
                NaiceValue::Int(i) => Ok(NaiceValue::Int(
                    self.builder
                        .build_int_neg(i, "neg")
                        .map_err(|e| CodegenError::new(e.to_string()))?,
                )),
                NaiceValue::Float(f) => Ok(NaiceValue::Float(
                    self.builder
                        .build_float_neg(f, "fneg")
                        .map_err(|e| CodegenError::new(e.to_string()))?,
                )),
                _ => Err(CodegenError::new("negação unária exige Int ou Float")),
            },
            UnaryOp::Not => {
                let b = self.to_bool(v)?;
                Ok(NaiceValue::Bool(
                    self.builder
                        .build_not(b, "not")
                        .map_err(|e| CodegenError::new(e.to_string()))?,
                ))
            }
        }
    }

    fn emit_binary(
        &mut self,
        left: &Expr,
        op: BinaryOp,
        right: &Expr,
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        // Short-circuit and/or
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            return self.emit_logic(left, op, right);
        }

        let lv = self.emit_expr(left)?;
        let rv = self.emit_expr(right)?;

        // Comparisons
        if matches!(
            op,
            BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
        ) {
            return self.emit_compare(lv, op, rv);
        }

        // String concatenation / reject mixed + 
        if matches!(op, BinaryOp::Add)
            && (matches!(lv.ty(), NaiceType::Str) || matches!(rv.ty(), NaiceType::Str))
        {
            return match (lv.ty(), rv.ty()) {
                (NaiceType::Str, NaiceType::Str) => self.emit_str_concat(lv, rv),
                _ => Err(CodegenError::new(
                    "não é possível concatenar String com outro tipo — use interpolação \
                     `\"{a}{b}\"`",
                )),
            };
        }

        // Arithmetic: promote to float if either is float
        let use_float = matches!(lv.ty(), NaiceType::Float) || matches!(rv.ty(), NaiceType::Float);
        if use_float {
            let lf = self.to_float(lv)?;
            let rf = self.to_float(rv)?;
            let name = "fop";
            let res = match op {
                BinaryOp::Add => self.builder.build_float_add(lf, rf, name),
                BinaryOp::Sub => self.builder.build_float_sub(lf, rf, name),
                BinaryOp::Mul => self.builder.build_float_mul(lf, rf, name),
                BinaryOp::Div => self.builder.build_float_div(lf, rf, name),
                BinaryOp::Mod => {
                    return Err(CodegenError::new("módulo (%) em Float não suportado"));
                }
                _ => unreachable!(),
            }
            .map_err(|e| CodegenError::new(e.to_string()))?;
            Ok(NaiceValue::Float(res))
        } else {
            let li = self.to_int(lv)?;
            let ri = self.to_int(rv)?;
            let name = "iop";
            let res = match op {
                BinaryOp::Add => self.builder.build_int_add(li, ri, name),
                BinaryOp::Sub => self.builder.build_int_sub(li, ri, name),
                BinaryOp::Mul => self.builder.build_int_mul(li, ri, name),
                BinaryOp::Div => self.builder.build_int_signed_div(li, ri, name),
                BinaryOp::Mod => self.builder.build_int_signed_rem(li, ri, name),
                _ => unreachable!(),
            }
            .map_err(|e| CodegenError::new(e.to_string()))?;
            Ok(NaiceValue::Int(res))
        }
    }

    fn emit_logic(
        &mut self,
        left: &Expr,
        op: BinaryOp,
        right: &Expr,
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        // Non-short-circuit for MVP simplicity (still correct for pure exprs).
        let left_v = self.emit_expr(left)?;
        let right_v = self.emit_expr(right)?;
        let lv = self.to_bool(left_v)?;
        let rv = self.to_bool(right_v)?;
        let res = match op {
            BinaryOp::And => self.builder.build_and(lv, rv, "and"),
            BinaryOp::Or => self.builder.build_or(lv, rv, "or"),
            _ => unreachable!(),
        }
        .map_err(|e| CodegenError::new(e.to_string()))?;
        Ok(NaiceValue::Bool(res))
    }

    fn emit_compare(
        &mut self,
        lv: NaiceValue<'ctx>,
        op: BinaryOp,
        rv: NaiceValue<'ctx>,
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        let use_float = matches!(lv.ty(), NaiceType::Float) || matches!(rv.ty(), NaiceType::Float);
        if use_float {
            let lf = self.to_float(lv)?;
            let rf = self.to_float(rv)?;
            let pred = match op {
                BinaryOp::Eq => FloatPredicate::OEQ,
                BinaryOp::Ne => FloatPredicate::ONE,
                BinaryOp::Lt => FloatPredicate::OLT,
                BinaryOp::Le => FloatPredicate::OLE,
                BinaryOp::Gt => FloatPredicate::OGT,
                BinaryOp::Ge => FloatPredicate::OGE,
                _ => unreachable!(),
            };
            let c = self
                .builder
                .build_float_compare(pred, lf, rf, "fcmp")
                .map_err(|e| CodegenError::new(e.to_string()))?;
            Ok(NaiceValue::Bool(c))
        } else if matches!(lv.ty(), NaiceType::Str) || matches!(rv.ty(), NaiceType::Str) {
            let lp = match lv {
                NaiceValue::Str(p) => p,
                _ => return Err(CodegenError::new("comparação de string inválida")),
            };
            let rp = match rv {
                NaiceValue::Str(p) => p,
                _ => return Err(CodegenError::new("comparação de string inválida")),
            };
            match op {
                BinaryOp::Eq | BinaryOp::Ne => {
                    let eq = self.emit_str_eq(lp, rp)?;
                    if matches!(op, BinaryOp::Ne) {
                        let n = self
                            .builder
                            .build_not(eq, "sneq")
                            .map_err(|e| CodegenError::new(e.to_string()))?;
                        Ok(NaiceValue::Bool(n))
                    } else {
                        Ok(NaiceValue::Bool(eq))
                    }
                }
                _ => Err(CodegenError::new(
                    "strings só suportam == e != — use comparação de conteúdo, não ordenação",
                )),
            }
        } else {
            let li = self.to_int(lv)?;
            let ri = self.to_int(rv)?;
            let pred = match op {
                BinaryOp::Eq => IntPredicate::EQ,
                BinaryOp::Ne => IntPredicate::NE,
                BinaryOp::Lt => IntPredicate::SLT,
                BinaryOp::Le => IntPredicate::SLE,
                BinaryOp::Gt => IntPredicate::SGT,
                BinaryOp::Ge => IntPredicate::SGE,
                _ => unreachable!(),
            };
            let c = self
                .builder
                .build_int_compare(pred, li, ri, "icmp")
                .map_err(|e| CodegenError::new(e.to_string()))?;
            Ok(NaiceValue::Bool(c))
        }
    }

    fn emit_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        let raw_path = Self::expr_path(callee).ok_or_else(|| {
            CodegenError::new("chamada com callee não suportado (esperado ident ou campo)")
        })?;
        let path = self.expand_path(&raw_path);

        if path.len() == 1 && path[0] == "print" {
            self.emit_print(args)?;
            return Ok(NaiceValue::Int(self.i64().const_int(0, false)));
        }

        // C ABI: c.math.sqrt(…)  or alias m.sqrt(…) after `use c.math as m`
        if path.first().map(String::as_str) == Some("c") {
            return self.emit_c_call(&path[1..], args);
        }

        // Python / PyO3: python.math.sqrt(…) or np.sqrt(…) after `use python.numpy as np`
        if path.first().map(String::as_str) == Some("python") {
            return self.emit_python_call(&path[1..], args);
        }

        if path.len() != 1 {
            return Err(CodegenError::new(format!(
                "chamada qualificada desconhecida: {}",
                path.join(".")
            )));
        }

        let name = &path[0];
        let function = *self
            .functions
            .get(name)
            .ok_or_else(|| CodegenError::new(format!("função desconhecida: {name}")))?;

        let mut call_args: Vec<BasicMetadataValueEnum> = Vec::new();
        for (i, arg) in args.iter().enumerate() {
            let val = self.emit_expr(arg)?;
            let expected = function
                .get_nth_param(i as u32)
                .map(|p| p.get_type())
                .ok_or_else(|| CodegenError::new("arity inválida"))?;
            let coerced = self.coerce_to_llvm(val, expected)?;
            call_args.push(coerced.into());
        }

        let call = self
            .builder
            .build_call(function, &call_args, "call")
            .map_err(|e| CodegenError::new(e.to_string()))?;

        // `extern c fn` may return CInt (i32) — widen to nAIce Int.
        if let Some(bt) = self.c_bridge_rets.get(name).copied() {
            return match bt {
                BridgeType::Void => Ok(NaiceValue::Int(self.i64().const_int(0, false))),
                BridgeType::Float => Ok(NaiceValue::Float(
                    call.try_as_basic_value()
                        .basic()
                        .ok_or_else(|| CodegenError::new("retorno Float esperado"))?
                        .into_float_value(),
                )),
                BridgeType::Int => Ok(NaiceValue::Int(
                    call.try_as_basic_value()
                        .basic()
                        .ok_or_else(|| CodegenError::new("retorno Int esperado"))?
                        .into_int_value(),
                )),
                BridgeType::CInt => {
                    let v = call
                        .try_as_basic_value()
                        .basic()
                        .ok_or_else(|| CodegenError::new("retorno CInt esperado"))?
                        .into_int_value();
                    let wide = self
                        .builder
                        .build_int_s_extend(v, self.i64(), "cint.i64")
                        .map_err(|e| CodegenError::new(e.to_string()))?;
                    Ok(NaiceValue::Int(wide))
                }
                BridgeType::Str => Ok(NaiceValue::Str(
                    call.try_as_basic_value()
                        .basic()
                        .ok_or_else(|| CodegenError::new("retorno String esperado"))?
                        .into_pointer_value(),
                )),
            };
        }

        match self.fn_returns.get(name).copied().flatten() {
            None => Ok(NaiceValue::Int(self.i64().const_int(0, false))),
            Some(NaiceType::Int) => Ok(NaiceValue::Int(
                call.try_as_basic_value()
                    .basic()
                    .ok_or_else(|| CodegenError::new("retorno Int esperado"))?
                    .into_int_value(),
            )),
            Some(NaiceType::Float) => Ok(NaiceValue::Float(
                call.try_as_basic_value()
                    .basic()
                    .ok_or_else(|| CodegenError::new("retorno Float esperado"))?
                    .into_float_value(),
            )),
            Some(NaiceType::Bool) => Ok(NaiceValue::Bool(
                call.try_as_basic_value()
                    .basic()
                    .ok_or_else(|| CodegenError::new("retorno Bool esperado"))?
                    .into_int_value(),
            )),
            Some(NaiceType::Str) => Ok(NaiceValue::Str(
                call.try_as_basic_value()
                    .basic()
                    .ok_or_else(|| CodegenError::new("retorno String esperado"))?
                    .into_pointer_value(),
            )),
        }
    }

    fn emit_print(&mut self, args: &[Expr]) -> Result<(), CodegenError> {
        match args {
            [Expr::String(s)] => self.printf_string_nl(s),
            [Expr::InterpolatedString(parts)] => self.printf_interpolated(parts),
            [expr] => {
                let val = self.emit_expr(expr)?;
                self.printf_value_nl(&val)
            }
            _ => Err(CodegenError::new("print() espera exatamente um argumento")),
        }
    }

    fn printf_string_nl(&mut self, s: &str) -> Result<(), CodegenError> {
        self.str_counter += 1;
        let fmt = self
            .builder
            .build_global_string_ptr("%s\n", &format!("fmt.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let msg = self
            .builder
            .build_global_string_ptr(s, &format!("str.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?;
        self.builder
            .build_call(
                self.printf,
                &[fmt.as_pointer_value().into(), msg.as_pointer_value().into()],
                "print",
            )
            .map_err(|e| CodegenError::new(e.to_string()))?;
        Ok(())
    }

    fn printf_value_nl(&mut self, val: &NaiceValue<'ctx>) -> Result<(), CodegenError> {
        self.str_counter += 1;
        match val {
            NaiceValue::Int(v) => {
                // `%lld` is portable for i64 on Linux/macOS/Windows (clang).
                let fmt = self
                    .builder
                    .build_global_string_ptr("%lld\n", &format!("fmt.{}", self.str_counter))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                self.builder
                    .build_call(
                        self.printf,
                        &[fmt.as_pointer_value().into(), (*v).into()],
                        "print.i",
                    )
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
            NaiceValue::Float(v) => {
                let fmt = self
                    .builder
                    .build_global_string_ptr("%g\n", &format!("fmt.{}", self.str_counter))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                self.builder
                    .build_call(
                        self.printf,
                        &[fmt.as_pointer_value().into(), (*v).into()],
                        "print.f",
                    )
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
            NaiceValue::Bool(v) => {
                let fmt = self
                    .builder
                    .build_global_string_ptr("%s\n", &format!("fmt.{}", self.str_counter))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                let word = self.bool_cstr(*v)?;
                self.builder
                    .build_call(
                        self.printf,
                        &[fmt.as_pointer_value().into(), word.into()],
                        "print.b",
                    )
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
            NaiceValue::Str(p) => {
                let fmt = self
                    .builder
                    .build_global_string_ptr("%s\n", &format!("fmt.{}", self.str_counter))
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                self.builder
                    .build_call(
                        self.printf,
                        &[fmt.as_pointer_value().into(), (*p).into()],
                        "print.s",
                    )
                    .map_err(|e| CodegenError::new(e.to_string()))?;
            }
        }
        Ok(())
    }

    fn printf_interpolated(&mut self, parts: &[StringPart]) -> Result<(), CodegenError> {
        let (mut fmt, values) = self.build_interp_format(parts)?;
        fmt.push('\n');

        self.str_counter += 1;
        let fmt_g = self
            .builder
            .build_global_string_ptr(&fmt, &format!("fmt.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?;

        let mut call_args: Vec<BasicMetadataValueEnum> = vec![fmt_g.as_pointer_value().into()];
        for v in values {
            call_args.push(self.printf_arg(v)?.into());
        }

        self.builder
            .build_call(self.printf, &call_args, "print.interp")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        Ok(())
    }

    /// Shared format builder for `print("…{x}…")` and `let s = "…{x}…"`.
    fn build_interp_format(
        &mut self,
        parts: &[StringPart],
    ) -> Result<(String, Vec<NaiceValue<'ctx>>), CodegenError> {
        let mut fmt = String::new();
        let mut values: Vec<NaiceValue<'ctx>> = Vec::new();
        for part in parts {
            match part {
                StringPart::Text(t) => {
                    for ch in t.chars() {
                        if ch == '%' {
                            fmt.push_str("%%");
                        } else {
                            fmt.push(ch);
                        }
                    }
                }
                StringPart::Expr(e) => {
                    let v = self.emit_expr(e)?;
                    match v.ty() {
                        NaiceType::Int => fmt.push_str("%lld"),
                        NaiceType::Float => fmt.push_str("%g"),
                        NaiceType::Bool => fmt.push_str("%s"),
                        NaiceType::Str => fmt.push_str("%s"),
                    }
                    values.push(v);
                }
            }
        }
        Ok((fmt, values))
    }

    /// Single allocation point for dynamic strings (MVP: libc `malloc`, never freed).
    ///
    /// Limitation: heap strings leak until process exit. Future ownership inference
    /// should replace only this helper — all dynamic string paths must call it.
    fn emit_str_alloc(
        &mut self,
        size: IntValue<'ctx>,
    ) -> Result<PointerValue<'ctx>, CodegenError> {
        let malloc = self.ensure_malloc();
        let call = self
            .builder
            .build_call(malloc, &[size.into()], "str.alloc")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        Ok(call
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CodegenError::new("malloc sem retorno"))?
            .into_pointer_value())
    }

    fn ensure_malloc(&mut self) -> FunctionValue<'ctx> {
        if let Some(f) = self.module.get_function("malloc") {
            return f;
        }
        let ty = self
            .ptr_ty()
            .fn_type(&[BasicMetadataTypeEnum::from(self.i64())], false);
        self.module.add_function("malloc", ty, None)
    }

    fn ensure_snprintf(&mut self) -> FunctionValue<'ctx> {
        if let Some(f) = self.module.get_function("snprintf") {
            return f;
        }
        let ptr = self.ptr_ty();
        let ty = self.i32().fn_type(
            &[
                BasicMetadataTypeEnum::from(ptr),
                BasicMetadataTypeEnum::from(self.i64()),
                BasicMetadataTypeEnum::from(ptr),
            ],
            true,
        );
        self.module.add_function("snprintf", ty, None)
    }

    /// Materialize an interpolated / formatted string as a NUL-terminated heap value.
    fn materialize_formatted(
        &mut self,
        fmt: &str,
        values: Vec<NaiceValue<'ctx>>,
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        self.str_counter += 1;
        let fmt_g = self
            .builder
            .build_global_string_ptr(fmt, &format!("mfmt.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?;

        let mut var_args: Vec<BasicMetadataValueEnum> = Vec::new();
        for v in values {
            var_args.push(self.printf_arg(v)?.into());
        }

        let snprintf = self.ensure_snprintf();
        let null_ptr = self.ptr_ty().const_null();
        let mut measure_args: Vec<BasicMetadataValueEnum> = vec![
            null_ptr.into(),
            self.i64().const_int(0, false).into(),
            fmt_g.as_pointer_value().into(),
        ];
        measure_args.extend_from_slice(&var_args);

        let measure = self
            .builder
            .build_call(snprintf, &measure_args, "snprintf.len")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let needed_i32 = measure
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CodegenError::new("snprintf sem retorno"))?
            .into_int_value();
        // Treat negative as 0; then +1 for NUL.
        let zero = self.i32().const_int(0, false);
        let is_neg = self
            .builder
            .build_int_compare(IntPredicate::SLT, needed_i32, zero, "sn.neg")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let nonneg = self
            .builder
            .build_select(is_neg, zero, needed_i32, "sn.nonneg")
            .map_err(|e| CodegenError::new(e.to_string()))?
            .into_int_value();
        let needed64 = self
            .builder
            .build_int_z_extend(nonneg, self.i64(), "sn.i64")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let size = self
            .builder
            .build_int_add(needed64, self.i64().const_int(1, false), "sn.size")
            .map_err(|e| CodegenError::new(e.to_string()))?;

        let buf = self.emit_str_alloc(size)?;
        let mut write_args: Vec<BasicMetadataValueEnum> = vec![
            buf.into(),
            size.into(),
            fmt_g.as_pointer_value().into(),
        ];
        write_args.extend_from_slice(&var_args);
        self.builder
            .build_call(snprintf, &write_args, "snprintf.write")
            .map_err(|e| CodegenError::new(e.to_string()))?;

        Ok(NaiceValue::Str(buf))
    }

    /// `true` / `false` C strings for Bool formatting (`%s`).
    fn bool_cstr(&mut self, v: IntValue<'ctx>) -> Result<PointerValue<'ctx>, CodegenError> {
        self.str_counter += 1;
        let t = self
            .builder
            .build_global_string_ptr("true", &format!("bool.t.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?
            .as_pointer_value();
        let f = self
            .builder
            .build_global_string_ptr("false", &format!("bool.f.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?
            .as_pointer_value();
        self.builder
            .build_select(v, t, f, "bool.cstr")
            .map_err(|e| CodegenError::new(e.to_string()))
            .map(|v| v.into_pointer_value())
    }

    fn printf_arg(
        &mut self,
        v: NaiceValue<'ctx>,
    ) -> Result<BasicMetadataValueEnum<'ctx>, CodegenError> {
        match v {
            NaiceValue::Bool(b) => Ok(self.bool_cstr(b)?.into()),
            other => Ok(other.as_basic().into()),
        }
    }

    fn ensure_strcmp(&mut self) -> FunctionValue<'ctx> {
        if let Some(f) = self.module.get_function("strcmp") {
            return f;
        }
        let ptr = self.ptr_ty();
        let ty = self.i32().fn_type(
            &[
                BasicMetadataTypeEnum::from(ptr),
                BasicMetadataTypeEnum::from(ptr),
            ],
            false,
        );
        self.module.add_function("strcmp", ty, None)
    }

    fn ensure_strlen(&mut self) -> FunctionValue<'ctx> {
        if let Some(f) = self.module.get_function("strlen") {
            return f;
        }
        // size_t strlen(const char*) — model size_t as i64.
        let ty = self
            .i64()
            .fn_type(&[BasicMetadataTypeEnum::from(self.ptr_ty())], false);
        self.module.add_function("strlen", ty, None)
    }

    /// Null pointer → pointer to global `""` (safe for strlen / concat).
    fn str_or_empty(
        &mut self,
        p: PointerValue<'ctx>,
    ) -> Result<PointerValue<'ctx>, CodegenError> {
        self.str_counter += 1;
        let empty = self
            .builder
            .build_global_string_ptr("", &format!("empty.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?
            .as_pointer_value();
        let is_null = self
            .builder
            .build_int_compare(
                IntPredicate::EQ,
                self.builder
                    .build_ptr_to_int(p, self.i64(), "p.i")
                    .map_err(|e| CodegenError::new(e.to_string()))?,
                self.i64().const_int(0, false),
                "p.null",
            )
            .map_err(|e| CodegenError::new(e.to_string()))?;
        self.builder
            .build_select(is_null, empty, p, "str.or.empty")
            .map_err(|e| CodegenError::new(e.to_string()))
            .map(|v| v.into_pointer_value())
    }

    fn emit_str_concat(
        &mut self,
        left: NaiceValue<'ctx>,
        right: NaiceValue<'ctx>,
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        let NaiceValue::Str(lp0) = left else {
            return Err(CodegenError::new("concat espera String"));
        };
        let NaiceValue::Str(rp0) = right else {
            return Err(CodegenError::new("concat espera String"));
        };
        let lp = self.str_or_empty(lp0)?;
        let rp = self.str_or_empty(rp0)?;
        let strlen = self.ensure_strlen();
        let la = self
            .builder
            .build_call(strlen, &[lp.into()], "strlen.a")
            .map_err(|e| CodegenError::new(e.to_string()))?
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CodegenError::new("strlen sem retorno"))?
            .into_int_value();
        let lb = self
            .builder
            .build_call(strlen, &[rp.into()], "strlen.b")
            .map_err(|e| CodegenError::new(e.to_string()))?
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CodegenError::new("strlen sem retorno"))?
            .into_int_value();
        let sum = self
            .builder
            .build_int_add(la, lb, "cat.len")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let size = self
            .builder
            .build_int_add(sum, self.i64().const_int(1, false), "cat.size")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let buf = self.emit_str_alloc(size)?;
        self.str_counter += 1;
        let fmt = self
            .builder
            .build_global_string_ptr("%s%s", &format!("cat.fmt.{}", self.str_counter))
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let snprintf = self.ensure_snprintf();
        self.builder
            .build_call(
                snprintf,
                &[
                    buf.into(),
                    size.into(),
                    fmt.as_pointer_value().into(),
                    lp.into(),
                    rp.into(),
                ],
                "cat.snprintf",
            )
            .map_err(|e| CodegenError::new(e.to_string()))?;
        Ok(NaiceValue::Str(buf))
    }

    /// Null-safe content equality: both null → equal; one null → unequal; else `strcmp == 0`.
    fn emit_str_eq(
        &mut self,
        left: PointerValue<'ctx>,
        right: PointerValue<'ctx>,
    ) -> Result<IntValue<'ctx>, CodegenError> {
        let function = self
            .current_fn
            .ok_or_else(|| CodegenError::new("strcmp fora de função"))?;

        let both_bb = self.context.append_basic_block(function, "str.both_null");
        let check_one_bb = self.context.append_basic_block(function, "str.check_one");
        let one_bb = self.context.append_basic_block(function, "str.one_null");
        let cmp_bb = self.context.append_basic_block(function, "str.strcmp");
        let merge_bb = self.context.append_basic_block(function, "str.eq.merge");

        let l_null = self
            .builder
            .build_int_compare(
                IntPredicate::EQ,
                self.builder
                    .build_ptr_to_int(left, self.i64(), "l.i")
                    .map_err(|e| CodegenError::new(e.to_string()))?,
                self.i64().const_int(0, false),
                "l.null",
            )
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let r_null = self
            .builder
            .build_int_compare(
                IntPredicate::EQ,
                self.builder
                    .build_ptr_to_int(right, self.i64(), "r.i")
                    .map_err(|e| CodegenError::new(e.to_string()))?,
                self.i64().const_int(0, false),
                "r.null",
            )
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let both = self
            .builder
            .build_and(l_null, r_null, "both.null")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let either = self
            .builder
            .build_or(l_null, r_null, "either.null")
            .map_err(|e| CodegenError::new(e.to_string()))?;

        self.builder
            .build_conditional_branch(both, both_bb, check_one_bb)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        self.builder.position_at_end(both_bb);
        self.builder
            .build_unconditional_branch(merge_bb)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        self.builder.position_at_end(check_one_bb);
        self.builder
            .build_conditional_branch(either, one_bb, cmp_bb)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        self.builder.position_at_end(one_bb);
        self.builder
            .build_unconditional_branch(merge_bb)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        self.builder.position_at_end(cmp_bb);
        let strcmp = self.ensure_strcmp();
        let call = self
            .builder
            .build_call(strcmp, &[left.into(), right.into()], "strcmp")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        let cmp_i32 = call
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CodegenError::new("strcmp sem retorno"))?
            .into_int_value();
        let cmp_eq = self
            .builder
            .build_int_compare(
                IntPredicate::EQ,
                cmp_i32,
                self.i32().const_int(0, false),
                "strcmp.eq",
            )
            .map_err(|e| CodegenError::new(e.to_string()))?;
        self.builder
            .build_unconditional_branch(merge_bb)
            .map_err(|e| CodegenError::new(e.to_string()))?;

        self.builder.position_at_end(merge_bb);
        let phi = self
            .builder
            .build_phi(self.bool_ty(), "str.eq")
            .map_err(|e| CodegenError::new(e.to_string()))?;
        phi.add_incoming(&[
            (&self.bool_ty().const_int(1, false), both_bb),
            (&self.bool_ty().const_int(0, false), one_bb),
            (&cmp_eq, cmp_bb),
        ]);
        Ok(phi.as_basic_value().into_int_value())
    }

    fn coerce(
        &self,
        val: NaiceValue<'ctx>,
        target: NaiceType,
    ) -> Result<NaiceValue<'ctx>, CodegenError> {
        if val.ty() == target {
            return Ok(val);
        }
        match (val, target) {
            (NaiceValue::Int(i), NaiceType::Float) => Ok(NaiceValue::Float(
                self.builder
                    .build_signed_int_to_float(i, self.f64(), "i2f")
                    .map_err(|e| CodegenError::new(e.to_string()))?,
            )),
            (NaiceValue::Float(f), NaiceType::Int) => Ok(NaiceValue::Int(
                self.builder
                    .build_float_to_signed_int(f, self.i64(), "f2i")
                    .map_err(|e| CodegenError::new(e.to_string()))?,
            )),
            (NaiceValue::Bool(b), NaiceType::Int) => Ok(NaiceValue::Int(
                self.builder
                    .build_int_z_extend(b, self.i64(), "b2i")
                    .map_err(|e| CodegenError::new(e.to_string()))?,
            )),
            (v, t) => Err(CodegenError::new(format!(
                "não é possível converter {:?} → {:?}",
                v.ty(),
                t
            ))),
        }
    }

    fn coerce_to_llvm(
        &self,
        val: NaiceValue<'ctx>,
        llvm_ty: BasicTypeEnum<'ctx>,
    ) -> Result<BasicValueEnum<'ctx>, CodegenError> {
        if llvm_ty.is_int_type() {
            let width = llvm_ty.into_int_type().get_bit_width();
            if width == 1 {
                return Ok(self.to_bool(val)?.into());
            }
            let i = self.to_int(val)?;
            if width == 64 {
                return Ok(i.into());
            }
            if width < 64 {
                return Ok(self
                    .builder
                    .build_int_truncate(i, llvm_ty.into_int_type(), "trunc")
                    .map_err(|e| CodegenError::new(e.to_string()))?
                    .into());
            }
            return Ok(self
                .builder
                .build_int_s_extend(i, llvm_ty.into_int_type(), "sext")
                .map_err(|e| CodegenError::new(e.to_string()))?
                .into());
        }
        if llvm_ty.is_float_type() {
            return Ok(self.to_float(val)?.into());
        }
        if llvm_ty.is_pointer_type() {
            match val {
                NaiceValue::Str(p) => Ok(p.into()),
                _ => Err(CodegenError::new("esperado ponteiro/string")),
            }
        } else {
            Err(CodegenError::new("tipo LLVM de parâmetro não suportado"))
        }
    }

    fn to_int(&self, val: NaiceValue<'ctx>) -> Result<IntValue<'ctx>, CodegenError> {
        match val {
            NaiceValue::Int(v) => Ok(v),
            NaiceValue::Bool(v) => self
                .builder
                .build_int_z_extend(v, self.i64(), "b2i")
                .map_err(|e| CodegenError::new(e.to_string())),
            NaiceValue::Float(v) => self
                .builder
                .build_float_to_signed_int(v, self.i64(), "f2i")
                .map_err(|e| CodegenError::new(e.to_string())),
            NaiceValue::Str(_) => Err(CodegenError::new("não é possível converter String → Int")),
        }
    }

    fn to_float(&self, val: NaiceValue<'ctx>) -> Result<FloatValue<'ctx>, CodegenError> {
        match val {
            NaiceValue::Float(v) => Ok(v),
            NaiceValue::Int(v) => self
                .builder
                .build_signed_int_to_float(v, self.f64(), "i2f")
                .map_err(|e| CodegenError::new(e.to_string())),
            NaiceValue::Bool(v) => {
                let i = self
                    .builder
                    .build_int_z_extend(v, self.i64(), "b2i")
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                self.builder
                    .build_signed_int_to_float(i, self.f64(), "i2f")
                    .map_err(|e| CodegenError::new(e.to_string()))
            }
            NaiceValue::Str(_) => Err(CodegenError::new("não é possível converter String → Float")),
        }
    }

    fn to_bool(&self, val: NaiceValue<'ctx>) -> Result<IntValue<'ctx>, CodegenError> {
        match val {
            NaiceValue::Bool(v) => Ok(v),
            NaiceValue::Int(v) => self
                .builder
                .build_int_compare(IntPredicate::NE, v, self.i64().const_int(0, false), "i2b")
                .map_err(|e| CodegenError::new(e.to_string())),
            NaiceValue::Float(v) => self
                .builder
                .build_float_compare(FloatPredicate::ONE, v, self.f64().const_float(0.0), "f2b")
                .map_err(|e| CodegenError::new(e.to_string())),
            NaiceValue::Str(p) => {
                let i = self
                    .builder
                    .build_ptr_to_int(p, self.i64(), "p2i")
                    .map_err(|e| CodegenError::new(e.to_string()))?;
                self.builder
                    .build_int_compare(IntPredicate::NE, i, self.i64().const_int(0, false), "p2b")
                    .map_err(|e| CodegenError::new(e.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naice_parser::parse_source;

    fn ir(src: &str) -> String {
        let program = parse_source(src).unwrap_or_else(|e| panic!("parse: {e}"));
        emit_ir(&program, "test").unwrap_or_else(|e| panic!("codegen: {e}"))
    }

    #[test]
    fn emit_ir_for_hello() {
        let out = ir(r#"
            fn main() {
                print("Hello, nAIce!")
            }
        "#);
        assert!(out.contains("declare i32 @printf"), "{out}");
        assert!(out.contains("Hello, nAIce!"), "{out}");
        assert!(out.contains("define i32 @main"), "{out}");
    }

    #[test]
    fn interpolated_value_uses_malloc_snprintf() {
        let out = ir(r#"
            fn main() {
                let n = 3
                let s = "x={n}"
                print(s)
            }
        "#);
        assert!(out.contains("@malloc"), "{out}");
        assert!(out.contains("@snprintf"), "{out}");
        assert!(out.contains("call ptr @malloc"), "{out}");
    }

    #[test]
    fn string_eq_uses_strcmp() {
        let out = ir(r#"
            fn main() {
                let a = "oi"
                let b = "oi"
                if a == b {
                    print("eq")
                }
            }
        "#);
        assert!(out.contains("declare i32 @strcmp"), "{out}");
        assert!(out.contains("call i32 @strcmp"), "{out}");
    }

    #[test]
    fn print_uses_lld_and_bool_words() {
        let out = ir(r#"
            fn main() {
                let n = 9000000000
                print("{n}")
                print(true)
                print(false)
            }
        "#);
        assert!(out.contains("%lld"), "{out}");
        assert!(!out.contains("%ld\n") && !out.contains("\"%ld\""), "{out}");
        assert!(out.contains("true"), "{out}");
        assert!(out.contains("false"), "{out}");
    }

    #[test]
    fn codegen_let_alloca_store_load() {
        let out = ir(r#"
            fn main() {
                let x = 42
                let nome = "nAIce"
                print(nome)
                print("{x}")
            }
        "#);
        assert!(out.contains("alloca i64"), "{out}");
        assert!(out.contains("store i64 42"), "{out}");
        assert!(out.contains("load i64"), "{out}");
        assert!(out.contains("nAIce"), "{out}");
    }

    #[test]
    fn codegen_arithmetic_int_and_float() {
        // Operands via `let` to avoid LLVM constant-folding away the ops.
        let out = ir(r#"
            fn main() {
                let a = 10
                let b = 5
                let c = 2
                let resultado = a + b * c
                let x = 1.5
                let y = 2.0
                let z = 0.5
                let f = x * y + z
                print("{resultado}")
                print("{f}")
            }
        "#);
        assert!(out.contains("mul"), "{out}");
        assert!(out.contains("add"), "{out}");
        assert!(out.contains("fmul"), "{out}");
        assert!(out.contains("fadd"), "{out}");
    }

    #[test]
    fn codegen_if_else_blocks() {
        let out = ir(r#"
            fn main() {
                let x = 1
                if x > 0 {
                    print("positivo")
                } else {
                    print("negativo")
                }
            }
        "#);
        assert!(out.contains("then."), "{out}");
        assert!(out.contains("else."), "{out}");
        assert!(out.contains("merge."), "{out}");
        assert!(out.contains("positivo"), "{out}");
        assert!(out.contains("negativo"), "{out}");
        assert!(out.contains("icmp"), "{out}");
    }

    #[test]
    fn codegen_for_range_loop() {
        let out = ir(r#"
            fn main() {
                for i in 0..10 {
                    print("{i}")
                }
            }
        "#);
        assert!(out.contains("loop_header"), "{out}");
        assert!(out.contains("loop_body"), "{out}");
        assert!(out.contains("loop_exit"), "{out}");
        assert!(out.contains("icmp slt"), "{out}");
    }

    #[test]
    fn codegen_function_params_and_return() {
        let out = ir(r#"
            fn somar(a: Int, b: Int) -> Int {
                return a + b
            }
            fn main() {
                let r = somar(10, 5)
                print("{r}")
            }
        "#);
        assert!(
            out.contains("define i64 @somar(i64 %a, i64 %b)")
                || out.contains("define i64 @somar(i64 %a, i64 %b)"),
            "{out}"
        );
        assert!(out.contains("call i64 @somar"), "{out}");
        assert!(out.contains("ret i64"), "{out}");
    }

    #[test]
    fn codegen_c_math_sqrt() {
        let out = ir(r#"
            use c.math
            fn main() {
                let r = c.math.sqrt(144.0)
                print("raiz de 144 = {r}")
            }
        "#);
        assert!(
            out.contains("declare double @sqrt(double)") || out.contains("declare double @sqrt"),
            "{out}"
        );
        assert!(out.contains("call double @sqrt"), "{out}");
    }

    #[test]
    fn codegen_c_stdio_puts() {
        let out = ir(r#"
            use c.stdio
            fn main() {
                c.stdio.puts("ponte C ABI ok")
            }
        "#);
        assert!(out.contains("declare i32 @puts"), "{out}");
        assert!(out.contains("call i32 @puts"), "{out}");
    }

    #[test]
    fn codegen_c_requires_use() {
        let program = parse_source(
            r#"
            fn main() {
                let r = c.math.sqrt(9.0)
            }
        "#,
        )
        .expect("parse");
        let err = emit_ir(&program, "test").expect_err("deve exigir use");
        assert!(
            err.message.contains("não importado") || err.message.contains("use c.math"),
            "{err}"
        );
    }

    #[test]
    fn codegen_python_math_sqrt() {
        let out = ir(r#"
            use python.math
            fn main() {
                let r = python.math.sqrt(144.0)
                print("python.math.sqrt(144) = {r}")
            }
        "#);
        assert!(out.contains("declare double @naice_py_call_nf64"), "{out}");
        assert!(out.contains("call double @naice_py_call_nf64"), "{out}");
        assert!(out.contains("math"), "{out}");
        assert!(out.contains("sqrt"), "{out}");
    }

    #[test]
    fn codegen_python_requires_use() {
        let program = parse_source(
            r#"
            fn main() {
                let r = python.math.sqrt(9.0)
            }
        "#,
        )
        .expect("parse");
        let err = emit_ir(&program, "test").expect_err("deve exigir use");
        assert!(
            err.message.contains("não importado") || err.message.contains("use python.math"),
            "{err}"
        );
    }

    #[test]
    fn codegen_python_alias_numpy() {
        let out = ir(r#"
            use python.math as m
            fn main() {
                let r = m.sqrt(9.0)
                print("{r}")
            }
        "#);
        assert!(out.contains("naice_py_call_nf64"), "{out}");
    }

    #[test]
    fn codegen_extern_c_fn_declares() {
        let out = ir(r#"
            extern c fn strlen(s: String) -> Int
            extern c fn abs(x: CInt) -> CInt
            fn main() {
                let n = strlen("oi")
                let a = abs(0 - 5)
                print("{n}")
                print("{a}")
            }
        "#);
        assert!(
            out.contains("declare i64 @strlen(ptr)") || out.contains("declare i64 @strlen("),
            "{out}"
        );
        assert!(
            out.contains("declare i32 @abs(i32)") || out.contains("declare i32 @abs("),
            "{out}"
        );
        assert!(out.contains("call i64 @strlen"), "{out}");
        assert!(out.contains("call i32 @abs"), "{out}");
    }

    #[test]
    fn codegen_extern_rejects_bool() {
        let program = parse_source(
            r#"
            extern c fn flag(x: Bool) -> Bool
            fn main() {}
        "#,
        )
        .expect("parse");
        let err = emit_ir(&program, "test").expect_err("Bool em extern");
        assert!(
            err.message.contains("Bool") && err.message.contains("CInt"),
            "{err}"
        );
        assert_eq!(err.code, "E005");
    }

    #[test]
    fn codegen_extern_fn_name_collision() {
        let program = parse_source(
            r#"
            extern c fn strlen(s: String) -> Int
            fn strlen(s: String) -> Int {
                return 0
            }
            fn main() {}
        "#,
        )
        .expect("parse");
        let err = emit_ir(&program, "test").expect_err("colisão");
        assert!(err.message.contains("colisão") || err.message.contains("já declarado"), "{err}");
        assert_eq!(err.code, "E006");
    }

    #[test]
    fn codegen_fn_extern_name_collision_reverse() {
        let program = parse_source(
            r#"
            fn strlen(s: String) -> Int {
                return 0
            }
            extern c fn strlen(s: String) -> Int
            fn main() {}
        "#,
        )
        .expect("parse");
        let err = emit_ir(&program, "test").expect_err("colisão");
        assert!(err.message.contains("colisão") || err.message.contains("já declarado"), "{err}");
        assert_eq!(err.code, "E006");
    }

    #[test]
    fn string_literals_are_nul_terminated_in_ir() {
        // build_global_string_ptr emits a NUL-terminated constant (needed for C strlen).
        let out = ir(r#"
            fn main() {
                let s = "oi"
                print(s)
            }
        "#);
        assert!(
            out.contains("c\"oi\\00\"") || out.contains("\\00"),
            "literal deve terminar em \\0 no IR:\n{out}"
        );
    }

    #[test]
    fn text_only_interpolated_string_is_nul_terminated() {
        let out = ir(r#"
            fn main() {
                let s = "x=1"
                print(s)
            }
        "#);
        // Text-only interpolated strings lower to the same String path.
        assert!(
            out.contains("\\00"),
            "string deve terminar em \\0 no IR:\n{out}"
        );
    }

    #[test]
    fn use_unknown_ecosystem_hints_python_or_c() {
        let program = parse_source(
            r#"
            use math
            fn main() {}
        "#,
        )
        .expect("parse");
        let err = emit_ir(&program, "test").expect_err("ecossistema");
        assert!(
            err.message.contains("use python.math") && err.message.contains("use c.math"),
            "{err}"
        );
    }

    #[test]
    fn build_link_argv_search_before_libs_and_merge_order() {
        let catalog = vec!["foo".to_string()];
        let toml = vec!["bar".to_string(), "m".to_string()];
        let cli = vec!["bar".to_string(), "baz".to_string()];
        let libs = merge_link_libs(&catalog, &toml, &cli);
        assert_eq!(libs, vec!["foo", "bar", "baz"]);

        let args = build_link_argv(
            Path::new("out.o"),
            Path::new("out"),
            &["/opt/lib".into(), "/usr/local/lib".into()],
            &libs,
        );
        assert_eq!(
            args,
            vec![
                "out.o".to_string(),
                "-o".to_string(),
                "out".to_string(),
                "-L/opt/lib".to_string(),
                "-L/usr/local/lib".to_string(),
                "-lm".to_string(),
                "-lfoo".to_string(),
                "-lbar".to_string(),
                "-lbaz".to_string(),
            ]
        );
    }
}
