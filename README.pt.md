# nAIce 🧊
### *Native Architecture for Interoperable Code Execution*

> Compile nativo. Escreva limpo. Interopere sem pedir licença.

[🇧🇷 Português](README.pt.md) | [🇺🇸 English](README.md)

**nAIce** é uma linguagem de programação compilada e estaticamente tipada que combina a ergonomia do Python com a performance e a segurança de memória do Rust — mais uma IA offline embarcada *planejada* que aprende *o seu* estilo de código.

---

## Por que nAIce?

Toda linguagem força uma escolha. Python é legível mas lento. Rust é rápido mas verboso. Go é simples mas limitado. C++ é poderoso mas doloroso.

A nAIce faz uma aposta diferente: **fundação rígida, superfície gentil.**

- Compila para binários nativos via LLVM (sem VM, sem interpretador, sem GIL)
- Segurança de memória por **Inferência de Propriedade** — sem `&`, `*` ou `'lifetimes` no código do dia a dia *(planejado)*
- Sintaxe familiar para ~89% dos desenvolvedores do mundo (família C + Python)
- Interop com C e Python hoje; Rust, Go, Swift, C++ e mais planejados via C ABI
- IA offline embarcada que aprende seu estilo — zero telemetria, zero nuvem *(planejado)*

---

## Sintaxe em resumo

O exemplo abaixo é `examples/glance.naice` e roda com o compilador atual:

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

Sem ponto e vírgula. Sem indentação forçada. Chaves. Interpolação de strings. Simplesmente legível.

---

## O marcador `#naice` — Sintaxe híbrida *(planejado)*

A nAIce vai introduzir o `#naice`: uma anotação semântica processada em tempo de compilação. Escreva sua intenção em linguagem natural; o compilador preenche o código. **Ainda não implementado** — os trechos abaixo descrevem o desenho pretendido.

```naice
fn sistema_pagamento() {
    let transacoes: List[Float]

    #naice inserir fila de prioridade ordenada pelo valor da transação
    #naice a fila deve chamar: processar_proximo(), adicionar_transacao(), ver_posicao()

    fn processar_proximo() -> Float {
        // você escreve esta parte
    }
}
```

Três níveis de usuário no mesmo arquivo:

```naice
// Iniciante — só intenções
#naice criar uma calculadora com histórico

// Intermediário — direciona a IA
#naice inserir validação de entrada | rejeitar strings e negativos

// Avançado — escreve código, usa #naice só para boilerplate
fn somar(a: Float, b: Float) -> Float { return a + b }
#naice inserir as outras operações seguindo este mesmo padrão
```

O compilador mostrará um diff antes de inserir qualquer código gerado por IA. Você sempre decide.

---

## IA offline embarcada — naice-ai *(planejado)*

Os comandos CLI abaixo fazem parte do roadmap; **não estão disponíveis** no binário atual.

```bash
naice ai --start                        # inicia o módulo de IA
naice ai --ram 2GB                      # define RAM dedicada
naice ai --export perfil.naiceai        # exporta seu perfil de aprendizado
naice ai --import perfil.naiceai        # importa em outra máquina
```

- Roda **100% offline** — nenhum dado sai da sua máquina, jamais
- Aprende seus padrões de código, não o seu código
- Perfil portátil: seu aprendizado te acompanha
- Opt-in na instalação — desativado por padrão
- Modelo padrão: **Qwen2.5-Coder 0.5B** (~400MB, ~1GB RAM)
- Traga o seu: `naice ai --model llama3.2-8b` ou qualquer GGUF

---

## Sinônimos de palavras-chave — Escreva na sua linguagem

O lexer aceita sinônimos de todas as grandes linguagens e normaliza com `naice fmt`:

| Conceito | Padrão nAIce | Também aceito |
|---|---|---|
| Função | `fn` | `def`, `func`, `function` |
| Texto | `String` | `str`, `string` |
| Inteiro | `Int` | `int`, `i32`, `i64` |
| Lista | `List` | `list`, `Vec`, `vector` |
| Importação | `use` | `import`, `include` |
| Booleanos | `true`/`false` | `True`/`False` |
| Nulo | `none` | `None`, `null`, `nil` |

---

## Interoperabilidade

### Funciona hoje

**`use c.math` / `use c.stdio`** — funções do catálogo:

| Módulo | Funções |
|---|---|
| `c.math` | `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `fabs`, `floor`, `ceil`, `pow` |
| `c.stdio` | `puts`, `putchar` |

**`extern c fn`** — declare qualquer símbolo C e chame direto. Tipos aceitos: `Int` (i64), `CInt` (`int` do C / i32), `Float`, `String`, `void`. Bibliotecas extras vêm de `[link]` no `naice.toml` e/ou `--link <lib>` na CLI (repetível; os valores se somam). `Bool` é recusado em assinaturas extern (prefira `CInt`).

```naice
extern c fn strlen(s: String) -> Int

fn main() {
    let n = strlen("oi")
    print("len = {n}")
}
```

Declare as bibliotecas do projeto uma vez no `naice.toml` (descoberta subindo a partir do arquivo `.naice`):

```toml
[package]
name = "meu-app"

[link]
libs = ["sqlite3"]              # → -lsqlite3
search = ["/opt/homebrew/lib"]  # → -L/opt/homebrew/lib (opcional)
```

Veja `examples/link_demo/` para um exemplo executável. Use `naice run --verbose …` para imprimir o comando completo do clang.

**`use python.<modulo>`** — chama funções Python que recebem e devolvem números (ex.: `python.math.sqrt`):

```naice
use python.math

fn main() {
    let r = python.math.sqrt(9.0)
    print("sqrt = {r}")
}
```

### Limitações atuais

- **Python:** só números; ainda não funciona no Windows; os binários da release não incluem a ponte Python (é preciso compilar do código-fonte)
- **Linker:** o nAIce usa `clang` para gerar o executável — é preciso ter `clang` instalado
- Strings dinâmicas (interpolação / concatenação) são alocadas no heap e **ainda não são liberadas**; o gerenciamento automático (ownership) está planejado

### Planejado

- Objetos Python (NumPy, pandas, …)
- Rust, Go, Swift e C++ via C ABI
- WebAssembly

---

## Arquitetura

```
naice/
├── crates/
│   ├── naice-lexer/     # tokenizador com tabela de sinônimos
│   ├── naice-parser/    # parser ({ } sem ;)
│   ├── naice-ast/       # AST + diagnósticos
│   ├── naice-codegen/   # backend LLVM via inkwell
│   ├── naice-bridge/    # catálogo C ABI · Python/pyo3 (números)
│   ├── naice-pkg/       # naice.toml + `naice add`
│   └── naice-cli/       # naice build · run · fmt · add
├── editors/vscode/      # gramática TextMate + extensão VS Code
└── examples/            # hello, calculadora, interop, extern_c, glance
```

**Planejado:** `naice-ai` (LLM offline), ponte Wasm/wasmtime

**Compilador:** escrito em Rust  
**Backend:** LLVM 19 (via inkwell)  
**Gerenciador de pacotes:** NPMX (`naice add <pacote>`, manifesto: `naice.toml`) — MVP inicial

---

## Status atual

| Fase | Descrição | Status |
|---|---|---|
| Fase 0 | Filosofia, ZEN, especificação | ✅ Concluída |
| Fase 1 | Lexer + Parser + binário Hello World | ✅ Concluída |
| Fase 2 | Codegen completo: let, if, for, fn, aritmética | ✅ Concluída |
| Fase 3 | C ABI + interop Python | 🔄 Parcial (C ABI + `extern c` ✅, Python só números) |
| Fase 4 | NPMX + `naice fmt` + tooling | ✅ Concluída (MVP inicial) |
| Fase 5.5 | naice-ai — IA offline embarcada | ⏳ Planejada |
| Fase 6 | Rede distribuída (naice-network) | ⏳ Planejada |
| Releases | Binários pré-compilados + extensão VS Code | ✅ Disponível |

---

## Início rápido

### Opção 1 — baixar o binário da release

1. Pegue um build em [GitHub Releases](https://github.com/revdf/naice/releases)
2. Instale o **clang** (necessário para linkar executáveis)
3. No **macOS**, instale também o LLVM 19: `brew install llvm@19`
4. Observação: os binários da release **não** incluem a ponte Python — use a Opção 2 para `use python.*`

### Opção 2 — compilar do código-fonte

```bash
# Pré-requisitos: rustc 1.75+, cargo, llvm-19-dev, python3-dev, clang

git clone https://github.com/revdf/naice
cd naice
cargo build --release

./target/release/naice run examples/hello.naice
# Hello, nAIce!
```

### Extensão do VS Code

Instale o `.vsix` em [`editors/vscode/`](editors/vscode/) (veja o README da pasta para empacotar) para highlight de `.naice`.

---

## Filosofia — O ZEN da nAIce

1. **Fundação rígida, superfície gentil** — compila como Rust, lê como Python
2. **Um binário, zero surpresas** — sem "na minha máquina funciona"
3. **Todos os núcleos, sem GIL** — paralelismo real é direito, não privilégio
4. **Familiaridade sem fragmentação** — seu sotaque de origem é bem-vindo
5. **Interoperar > reescrever** — o ecossistema vem até você
6. **Inferência no lugar de anotação ritual** — menos cerimônia, mais sinal
7. **Ferramentas como cidadãs de primeira classe** — build, fmt, add juntos
8. **Preparada para humanos e modelos** — gramática previsível para geração por IA
9. **Progresso em fases, pilares fechados** — MVP estreito, visão larga

> *Compile nativo. Escreva limpo. Interopere sem pedir licença. Seja nAIce.*

---

## Contribuindo

A nAIce está em desenvolvimento inicial. Todo feedback, issue e PR é bem-vindo.

A linguagem é construída em público — acompanhe a jornada.

---

## Licença

MIT License — Copyright (c) 2024 Rhaniere Evaristo Vieira

Veja [LICENSE](LICENSE)
