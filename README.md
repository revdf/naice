# nAIce 🧊
### *Native Architecture for Interoperable Code Execution*

> Compile native. Write clean. Interoperate without asking permission.

[🇧🇷 Português](README.pt.md) | [🇺🇸 English](README.md)

**nAIce** is a compiled, statically-typed programming language that combines the ergonomics of Python with the performance and memory safety of Rust — plus a planned embedded offline AI assistant that learns *your* coding style.

---

## Why nAIce?

Every language forces a trade-off. Python is readable but slow. Rust is fast but verbose. Go is simple but limited. C++ is powerful but painful.

nAIce makes a different bet: **rigid foundation, gentle surface.**

- Compiles to native binaries via LLVM (no VM, no interpreter, no GIL)
- Memory safety through **Ownership Inference** — no `&`, `*`, or `'lifetimes` in daily code *(planned)*
- Syntax familiar to ~89% of developers worldwide (C family + Python)
- Interop with C and Python today; Rust, Go, Swift, C++ and more planned via C ABI
- Embedded offline AI that learns your style — zero telemetry, zero cloud *(planned)*

---

## Syntax at a Glance

The example below is `examples/glance.naice` and runs with the current compiler:

```naice
use c.math

extern c fn strlen(s: String) -> Int

fn greet(name: String, times: Int) -> Int {
    if times <= 0 {
        print("skip")
        return 0
    } else {
        for i in 0..times {
            print("hello {name} #{i}")
        }
    }
    return strlen(name)
}

fn main() {
    let root = c.math.sqrt(144.0)
    print("sqrt(144) = {root}")

    let n = greet("nAIce", 3)
    print("strlen(\"nAIce\") = {n}")
}
```

No semicolons. No forced indentation. Curly braces. String interpolation. It just reads.

---

## The `#naice` Marker — Hybrid Syntax *(planned)*

nAIce will introduce `#naice`: a semantic annotation processed at compile time. Write your intent in natural language; the compiler fills in the code. **Not implemented yet** — the snippets below describe the intended design.

```naice
fn payment_system() {
    let transactions: List[Float]

    #naice insert a priority queue ordered by transaction value
    #naice the queue must call: process_next(), add_transaction(), get_position()

    fn process_next() -> Float {
        // you write this part
    }
}
```

Three levels of user in the same file:

```naice
// Beginner — just intentions
#naice create a calculator with history

// Intermediate — guides the AI
#naice insert input validation | reject strings and negatives

// Advanced — writes code, uses #naice only for boilerplate
fn add(a: Float, b: Float) -> Float { return a + b }
#naice insert the other operations following this same pattern
```

The compiler will show a diff before inserting any AI-generated code. You always decide.

---

## Embedded Offline AI — naice-ai *(planned)*

The CLI commands below are part of the roadmap; they are **not available** in the current binary.

```bash
naice ai --start              # starts the AI module
naice ai --ram 2GB            # set dedicated RAM
naice ai --export profile.naiceai   # export your learning profile
naice ai --import profile.naiceai   # import on another machine
```

- Runs **100% offline** — no data ever leaves your machine
- Learns your coding patterns, not your code
- Portable profile: your learning follows you
- Opt-in at install — disabled by default
- Default model: **Qwen2.5-Coder 0.5B** (~400MB, ~1GB RAM)
- Bring your own: `naice ai --model llama3.2-8b` or any GGUF

---

## Keyword Aliases — Write in Your Language

The lexer accepts synonyms from every major language and normalizes with `naice fmt`:

| Concept | nAIce Standard | Also Accepted |
|---|---|---|
| Function | `fn` | `def`, `func`, `function` |
| String type | `String` | `str`, `string` |
| Integer | `Int` | `int`, `i32`, `i64` |
| List | `List` | `list`, `Vec`, `vector` |
| Import | `use` | `import`, `include` |
| Boolean literals | `true`/`false` | `True`/`False` |
| Null | `none` | `None`, `null`, `nil` |

---

## Interoperability

### Works today

**`use c.math` / `use c.stdio`** — catalog functions:

| Module | Functions |
|---|---|
| `c.math` | `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `fabs`, `floor`, `ceil`, `pow` |
| `c.stdio` | `puts`, `putchar` |

**`extern c fn`** — declare any C symbol and call it directly. Accepted types: `Int` (i64), `CInt` (C `int` / i32), `Float`, `String`, `void`. Extra libraries come from `[link]` in `naice.toml` and/or `--link <lib>` on the CLI (repeatable; values are merged). `Bool` is rejected in extern signatures (prefer `CInt`).

```naice
extern c fn strlen(s: String) -> Int

fn main() {
    let n = strlen("oi")
    print("len = {n}")
}
```

Declare project libraries once in `naice.toml` (discovered by walking up from the `.naice` file):

```toml
[package]
name = "meu-app"

[link]
libs = ["sqlite3"]              # → -lsqlite3
search = ["/opt/homebrew/lib"]  # → -L/opt/homebrew/lib (optional)
```

See `examples/link_demo/` for a runnable sample. Use `naice run --verbose …` to print the full clang link command.

**`use python.<module>`** — call Python functions that take and return numbers (e.g. `python.math.sqrt`):

```naice
use python.math

fn main() {
    let r = python.math.sqrt(9.0)
    print("sqrt = {r}")
}
```

### Current limitations

- **Python:** numbers only; not supported on Windows yet; release binaries do not ship the Python bridge (build from source)
- **Linker:** nAIce uses `clang` to produce the executable — `clang` must be installed
- Dynamic strings (interpolation / concatenation) are heap-allocated and **not freed** yet; automatic memory management (ownership) is planned

### Planned

- Python objects (NumPy, pandas, …)
- Rust, Go, Swift, and C++ via C ABI
- WebAssembly

---

## Architecture

```
naice/
├── crates/
│   ├── naice-lexer/     # tokenizer with alias table
│   ├── naice-parser/    # parser ({ }  no ;)
│   ├── naice-ast/       # AST + diagnostics
│   ├── naice-codegen/   # LLVM backend via inkwell
│   ├── naice-bridge/    # C ABI catalog · Python/pyo3 (numbers)
│   ├── naice-pkg/       # naice.toml + `naice add`
│   └── naice-cli/       # naice build · run · fmt · add
├── editors/vscode/      # TextMate grammar + VS Code extension
└── examples/            # hello, calculadora, interop, extern_c, glance
```

**Planned:** `naice-ai` (offline LLM), Wasm/wasmtime bridge

**Compiler:** written in Rust  
**Backend:** LLVM 19 (via inkwell)  
**Package manager:** NPMX (`naice add <package>`, manifest: `naice.toml`) — early MVP

---

## Current Status

| Phase | Description | Status |
|---|---|---|
| Phase 0 | Philosophy, ZEN, spec | ✅ Done |
| Phase 1 | Lexer + Parser + Hello World binary | ✅ Done |
| Phase 2 | Full codegen: let, if, for, fn, arithmetic | ✅ Done |
| Phase 3 | C ABI + Python interop | 🔄 Partial (C ABI + `extern c` ✅, Python numbers only) |
| Phase 4 | NPMX + `naice fmt` + tooling | ✅ Done (early MVP) |
| Phase 5.5 | naice-ai embedded offline AI | ⏳ Planned |
| Phase 6 | Distributed network (naice-network) | ⏳ Planned |
| Releases | Prebuilt binaries + VS Code extension | ✅ Available |

---

## Quick Start

### Option 1 — download a release binary

1. Grab a build from [GitHub Releases](https://github.com/revdf/naice/releases)
2. Install **clang** (required to link executables)
3. On **macOS**, also install LLVM 19: `brew install llvm@19`
4. Note: release binaries do **not** include the Python bridge — use Option 2 for `use python.*`

### Option 2 — build from source

```bash
# Prerequisites: rustc 1.75+, cargo, llvm-19-dev, python3-dev, clang

git clone https://github.com/revdf/naice
cd naice
cargo build --release

./target/release/naice run examples/hello.naice
# Hello, nAIce!
```

### VS Code extension

Install the `.vsix` from [`editors/vscode/`](editors/vscode/) (see that folder’s README for packaging steps) for `.naice` syntax highlighting.

---

## Philosophy — The ZEN of nAIce

1. **Rigid foundation, gentle surface** — compiles like Rust, reads like Python
2. **One binary, zero surprises** — no "works on my machine"
3. **All cores, no GIL** — real parallelism is a right, not a privilege
4. **Familiarity without fragmentation** — your accent is welcome at the door
5. **Interoperate > rewrite** — the ecosystem comes to you
6. **Inference over ritual annotation** — less ceremony, more signal
7. **Tools as first-class citizens** — build, fmt, add born together
8. **Ready for humans and models** — grammar predictable for AI generation
9. **Progress in phases, pillars closed** — narrow MVP, wide vision

> *Compile native. Write clean. Interoperate without asking permission. Be nAIce.*

---

## Contributing

nAIce is in early development. All feedback, issues, and PRs are welcome.

The language is built in public — follow the journey.

---

## License

MIT License — Copyright (c) 2024 Rhaniere Evaristo Vieira

See [LICENSE](LICENSE)
