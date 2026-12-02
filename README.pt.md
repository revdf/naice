# nAIce 🧊
### *Native Architecture for Interoperable Code Execution*

> Compile nativo. Escreva limpo. Interopere sem pedir licença.

**nAIce** é uma linguagem de programação compilada e estaticamente tipada que combina a ergonomia do Python com a performance e segurança de memória do Rust — mais a primeira IA offline embarcada que aprende *o seu* estilo de código.

---

## Por que nAIce?

Toda linguagem força uma escolha. Python é legível mas lento. Rust é rápido mas verboso. Go é simples mas limitado. C++ é poderoso mas doloroso.

A nAIce faz uma aposta diferente: **fundação rígida, superfície gentil.**

- Compila para binários nativos via LLVM (sem VM, sem interpretador, sem GIL)
- Segurança de memória por **Inferência de Propriedade** — sem `&`, `*`, ou `'lifetimes` no código do dia a dia
- Sintaxe familiar para ~89% dos desenvolvedores do mundo (família C + Python)
- Interoperabilidade nativa com C, Python, Rust, Go, Java, C#, JS e Swift
- IA offline embarcada que aprende seu estilo — zero telemetria, zero nuvem

---

## Sintaxe em Destaque

```naice
use python.numpy as np
use rust.crypto

fn analisar(valores: List[Float]) -> Float {
    if valores.len() == 0 {
        return 0.0
    }

    media = np.mean(valores)
    assinatura = crypto.sha256(str(media))
    print("Média: {media} | Hash: {assinatura}")

    return media
}

fn main() {
    let dados = [1.5, 2.3, 4.1, 3.8, 2.9]
    let resultado = analisar(dados)
    print("Resultado: {resultado}")
}
```

Sem ponto e vírgula. Sem indentação forçada. Chaves. Interpolação de strings. Simplesmente legível.

---

## O Marcador `#naice` — Sintaxe Híbrida

A nAIce introduz o `#naice`: uma anotação semântica processada em tempo de compilação. Escreva sua intenção em linguagem natural; o compilador preenche o código.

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

O compilador mostra um diff antes de inserir qualquer código gerado por IA. Você sempre decide.

---

## IA Offline Embarcada — naice-ai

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

## Sinônimos de Palavras-Chave — Escreva na Sua Linguagem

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

```naice
use c.stdio          // biblioteca padrão C — C ABI sem custo
use c.math           // funções libm
use python.numpy     // NumPy, pandas, PyTorch via CPython embutido
use rust.crypto      // crates Rust via C ABI
use wasm.component   // qualquer componente WebAssembly
```

Sem reescritas. Sem boilerplate de FFI. A ponte é parte da linguagem.

---

## Arquitetura

```
naice/
├── naice-lexer/     # tokenizador com tabela de sinônimos
├── naice-parser/    # parser ({ } sem ;)
├── naice-ast/       # AST com IntentNode para #naice
├── naice-codegen/   # backend LLVM via inkwell
├── naice-bridge/    # C ABI · Python/pyo3 · Wasm/wasmtime
├── naice-ai/        # runtime LLM offline + LoRA adapter + LSP
└── naice-cli/       # naice build · fmt · add · ai · idea
```

**Compilador:** escrito em Rust  
**Backend:** LLVM 19 (via inkwell)  
**Gerenciador de pacotes:** NPMX (`naice add <pacote>`, manifesto: `naice.toml`)

---

## Status Atual

| Fase | Descrição | Status |
|---|---|---|
| Fase 0 | Filosofia, ZEN, especificação | ✅ Concluída |
| Fase 1 | Lexer + Parser + binário Hello World | ✅ Concluída |
| Fase 2 | Codegen completo: let, if, for, fn, aritmética | ✅ Concluída |
| Fase 3 | C ABI + interop Python | 🔄 Em andamento |
| Fase 4 | NPMX + naice fmt + tooling | ⏳ Planejada |
| Fase 5.5 | naice-ai — IA offline embarcada | ⏳ Planejada |
| Fase 6 | Rede distribuída (naice-network) | ⏳ Planejada |

---

## Início Rápido

```bash
# Pré-requisitos: rustc 1.75+, cargo, llvm-19-dev, python3-dev, clang

git clone https://github.com/SEU_USUARIO/naice
cd naice
cargo build --release

# Compile seu primeiro programa nAIce
./target/release/naice build examples/hello.naice -o hello
./hello
# Hello, nAIce!
```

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

MIT License — veja [LICENSE](LICENSE)
