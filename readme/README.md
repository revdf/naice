# nAIce 🧊
### *Native Architecture for Interoperable Code Execution*

> Compile native. Write clean. Interoperate without asking permission.

[🇧🇷 Português](README.pt.md) | [🇺🇸 English](README.md)

**nAIce** is a compiled, statically-typed programming language that combines the ergonomics of Python with the performance and memory safety of Rust — plus the first embedded offline AI assistant that learns *your* coding style.

---

## Why nAIce?

Every language forces a trade-off. Python is readable but slow. Rust is fast but verbose. Go is simple but limited. C++ is powerful but painful.

nAIce makes a different bet: **rigid foundation, gentle surface.**

- Compiles to native binaries via LLVM (no VM, no interpreter, no GIL)
- Memory safety through **Ownership Inference** — no `&`, `*`, or `'lifetimes` in daily code
- Syntax familiar to ~89% of developers worldwide (C family + Python)
- First-class interop with C, Python, Rust, Go, Java, C#, JS and Swift
- Embedded offline AI that learns your style — zero telemetry, zero cloud

---

## Syntax at a Glance

```naice
use python.numpy as np
use rust.crypto

fn analyze(values: List[Float]) -> Float {
    if values.len() == 0 {
        return 0.0
    }

    mean = np.mean(values)
    signature = crypto.sha256(str(mean))
    print("Mean: {mean} | Hash: {signature}")

    return mean
}

fn main() {
    let data = [1.5, 2.3, 4.1, 3.8, 2.9]
    let result = analyze(data)
    print("Result: {result}")
}
```

No semicolons. No forced indentation. Curly braces. String interpolation. It just reads.

---

## The `#naice` Marker — Hybrid Syntax

nAIce introduces `#naice`: a semantic annotation processed at compile time. Write your intent in natural language; the compiler fills in the code.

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

The compiler shows a diff before inserting any AI-generated code. You always decide.

---

## Embedded Offline AI — naice-ai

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

```naice
use c.stdio          // C standard library — zero-cost C ABI
use c.math           // libm functions
use python.numpy     // NumPy, pandas, PyTorch via embedded CPython
use rust.crypto      // Rust crates via C ABI
use wasm.component   // Any WebAssembly component
```

No rewrites. No FFI boilerplate. The bridge is part of the language.

---

## Architecture

```
naice/
├── naice-lexer/     # tokenizer with alias table
├── naice-parser/    # parser ({}  no ;)
├── naice-ast/       # AST with IntentNode for #naice
├── naice-codegen/   # LLVM backend via inkwell
├── naice-bridge/    # C ABI · Python/pyo3 · Wasm/wasmtime
├── naice-ai/        # offline LLM runtime + LoRA adapter + LSP
└── naice-cli/       # naice build · fmt · add · ai · idea
```

**Compiler:** written in Rust  
**Backend:** LLVM 19 (via inkwell)  
**Package manager:** NPMX (`naice add <package>`, manifest: `naice.toml`)

---

## Current Status

| Phase | Description | Status |
|---|---|---|
| Phase 0 | Philosophy, ZEN, spec | ✅ Done |
| Phase 1 | Lexer + Parser + Hello World binary | ✅ Done |
| Phase 2 | Full codegen: let, if, for, fn, arithmetic | ✅ Done |
| Phase 3 | C ABI + Python interop | ✅ Done |
| Phase 4 | NPMX + naice fmt + tooling | ⏳ Planned |
| Phase 5.5 | naice-ai embedded offline AI | ⏳ Planned |
| Phase 6 | Distributed network (naice-network) | ⏳ Planned |

---

## Quick Start

```bash
# Prerequisites: rustc 1.75+, cargo, llvm-19-dev, python3-dev, clang

git clone https://github.com/revdf/naice
cd naice
cargo build --release

# Compile your first nAIce program
./target/release/naice build examples/hello.naice -o hello
./hello
# Hello, nAIce!
```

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
