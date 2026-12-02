# ZEN.md — Princípios Filosóficos da nAIce

> *Native Architecture for Interoperable Code Execution*

A nAIce existe para eliminar falsas escolhas. Produtividade não precisa custar desempenho.
Segurança de memória não precisa custar legibilidade. Ecossistemas não precisam ser silos.

---

## 1. Fundação rígida, superfície gentil

Compilamos como Rust. Escrevemos como quem veio do Python, do Go ou do Swift.

A complexidade de *ownership*, *lifetimes* e ABI fica no compilador — não no código do dia a dia.
O programador descreve a intenção; o compilador garante a segurança.

**Inversão arquitetural:** base LLVM/Rust por baixo · ergonomia Python/C moderna por cima.

---

## 2. Um binário, zero surpresas

*"Na minha máquina funciona"* deixa de ser desculpa.

Todo programa nAIce deve poder virar um executável autossuficiente.
Sem interpretador na versão certa. Sem `venv`. Sem runtime pesado obrigatório na distribuição.

---

## 3. Todos os núcleos, sem GIL

Paralelismo real é direito, não privilégio de quem reescreve em C.

A ausência de trava global do interpretador não é otimização — é consequência de memória
segura em tempo de compilação. A nAIce herda essa liberdade.

---

## 4. Familiaridade sem fragmentação

Aceitamos sinônimos no *lexer* (`def`/`fn`/`func`, `import`/`use`, `list`/`List`/`Vec`).
Padronizamos na forma canônica com `naice fmt`.

A gramática é uma. O sotaque de origem é bem-vindo na porta de entrada.

---

## 5. Chaves, não indentação obrigatória; sem `;` obrigatório

Blocos com `{ }` evitam guerras de tabs e espaços.
Linhas sem ponto e vírgula obrigatório reduzem ruído visual.

Sintaxe que serve ~89% da base mundial (família C + Python), sem copiar os piores hábitos de nenhuma.

---

## 6. Interoperar > reescrever

O mundo já tem NumPy, crates Rust, bibliotecas C e componentes Wasm.

A nAIce não pede que o ecossistema venha até ela — ela vai até o ecossistema:
**C ABI**, **CPython/PyO3**, **Wasm Component Model**.

`use python.numpy` e `use rust.crypto` no mesmo arquivo não é magia: é ponte explícita e honesta.

---

## 7. Inferência no lugar de anotação ritual

Tipos quando ajudam. Inferência quando basta.
Propriedade de memória inferida. Anotações explícitas só quando a intenção precisa ser documentada.

Menos cerimônia. Mais sinal.

---

## 8. Ferramentas como cidadãs de primeira classe

O compilador, o formatador e o gerenciador de pacotes (**NPMX**) nascem juntos.

`naice build`, `naice fmt`, `naice add` — um fluxo, um manifesto (`naice.toml`), uma linguagem.

---

## 9. Preparada para humanos e para modelos

A gramática deve ser legível por pessoas e previsível para geração assistida por IA.
Clareza sintática é acessibilidade — inclusive para quem (ou o que) escreve o código ao seu lado.

O **AI** em nAIce não é marketing: é compromisso com dados, bibliotecas de ML e código gerado com responsabilidade.

---

## 10. Progresso em fases, decisões fechadas nos pilares

Experimentamos sintaxe. Não experimentamos os pilares:

| Pilar            | Decisão                              |
| ---------------- | ------------------------------------- |
| Execução         | AOT nativo via LLVM                   |
| Memória          | Ownership Inference                   |
| Sintaxe de bloco | `{ }` sem `;` obrigatório             |
| Pacotes          | NPMX + `naice.toml`                   |
| Pontes           | C ABI · Python · Wasm (nessa ordem)   |

O MVP é estreito. A visão é larga. Entregamos o estreito sem trair a visão.

---

## Mantra

> **Compile nativo. Escreva limpo. Interopere sem pedir licença.  
> Seja nAIce.**
