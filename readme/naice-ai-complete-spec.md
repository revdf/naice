# naice-ai — Especificação Completa do Sistema de Inteligência Embarcada
## Módulo Unificado: Motor de IA + Sintaxe Híbrida

**Status:** Planejado — Fase 5.5  
**Versão do documento:** 1.1  
**Data:** 2026-12-02  
**Dependências:** Fases 1–4 completas (compilador + tooling funcionando)

---

## 1. Visão Geral — De Onde Veio Esta Ideia

Duas ideias surgiram na concepção da nAIce e se revelaram a mesma coisa:

**Ideia A:** Embutir uma LLM pequena no motor da linguagem que aprende o estilo do usuário localmente, offline, sem enviar dados para nenhum servidor.

**Ideia B:** Permitir que o programador escreva intenções em linguagem natural dentro do código (`#naice`) e o compilador preencha com código real antes de compilar.

A conexão: **a mesma IA que aprende seu estilo é a que interpreta suas intenções.** Quanto mais você usa a linguagem, mais precisa ela fica ao interpretar seus `#naice`. São inseparáveis.

---

## 2. O Problema Que Isso Resolve

Hoje existem três perfis de pessoa que querem criar software:

| Perfil | Problema atual |
|---|---|
| **Iniciante** | Não sabe a sintaxe, desiste ou depende 100% de IA externa |
| **Intermediário** | Sabe o que quer, mas não sabe implementar partes específicas |
| **Avançado** | Sabe tudo, mas perde tempo em código repetitivo e boilerplate |

A nAIce com naice-ai resolve os três **no mesmo arquivo, ao mesmo tempo.**

---

## 3. Sintaxe Híbrida — O Marcador `#naice`

### 3.1 O que é

`#naice` é uma anotação semântica processada **antes da compilação**. Não é comentário — tem poder real. O compilador lê o arquivo inteiro, identifica todos os `#naice`, chama o módulo naice-ai, gera o código, mostra o diff para o dev revisar e só insere após confirmação.

### 3.2 Sintaxe Oficial

```naice
#naice <intenção em linguagem natural>
#naice <intenção> -> <referências a funções/tipos existentes no arquivo>
#naice <intenção> | <restrições>
```

### 3.3 Exemplos por Nível

**Nível 1 — Iniciante (só intenção):**
```naice
#naice criar uma calculadora com histórico das últimas 10 operações
```

**Nível 2 — Intermediário (intenção + referências):**
```naice
fn sistema_atendimento() {
    let clientes: List[String]

    #naice inserir algoritmo de fila FIFO
    #naice a fila deve chamar: chamar_proximo(), adicionar_cliente(), ver_posicao()

    fn chamar_proximo() -> String {
        // dev escreve normalmente
    }

    fn adicionar_cliente(nome: String) {
        // dev escreve normalmente
    }
}
```

**Nível 3 — Avançado (intenção precisa com restrições):**
```naice
fn calcular(valores: List[Float]) -> Float {
    let soma = fn(a: Float, b: Float) -> Float { return a + b }
    let subtracao = fn(a: Float, b: Float) -> Float { return a - b }

    #naice inserir logaritmo natural e logaritmo base 10 | usar apenas stdlib, sem dependências externas

    let potencia = fn(base: Float, exp: Int) -> Float {
        // dev escreve normalmente
    }
}
```

**Nível 4 — Arquivo de intenções puras (protótipo rápido):**
```naice
# ideia.naice — sem nenhum código, só intenções

#naice quero um sistema de cadastro de clientes
#naice com: adicionar, remover, buscar por nome, listar todos
#naice exportar para CSV
#naice validar: nome não vazio, email com @, telefone só números
```
Comando: `naice idea ideia.naice` → gera esqueleto completo do projeto.

### 3.4 Referência Cruzada — O Detalhe Mais Importante

Quando o dev escreve:
```naice
#naice a fila deve chamar: chamar_proximo(), adicionar_cliente()
```

O compilador **não inventa nomes** — ele lê o arquivo inteiro antes de gerar código, sabe que `chamar_proximo()` e `adicionar_cliente()` já existem, e gera código que as chama corretamente com os tipos certos.

Isso é possível porque a análise semântica acontece antes da geração de código. O `#naice` tem acesso ao contexto completo do arquivo.

### 3.5 Fluxo de Compilação com `#naice`

```
naice build meu_arquivo.naice
         │
         ▼
   1. Lê arquivo inteiro
   2. Mapeia todas as funções, tipos, variáveis declaradas
   3. Identifica todos os #naice
   4. Para cada #naice:
      a. Envia contexto para naice-ai (local, offline)
      b. naice-ai gera código candidato
      c. Mostra diff no terminal ou IDE
      d. Dev confirma (Enter) ou rejeita (n)
      e. Código aceito é inserido no arquivo permanentemente
   5. Compilação normal do arquivo completo
         │
         ▼
      binário executável
```

---

## 4. O Motor de IA — naice-ai

### 4.1 Por Que É Único

| Ferramenta | Aprende seu estilo? | Offline? | Parte da linguagem? | Referência cruzada? |
|---|---|---|---|---|
| GitHub Copilot | ❌ | ❌ | ❌ | ❌ |
| Cursor AI | ❌ | ❌ | ❌ | ❌ |
| Tabnine | ⚠️ parcial | ⚠️ parcial | ❌ | ❌ |
| **naice-ai** | ✅ | ✅ | ✅ | ✅ |

### 4.2 Modelos LLM Candidatos

| Modelo | Tamanho | RAM Mínima | Foco | Viabilidade |
|---|---|---|---|---|
| **Qwen2.5-Coder 0.5B** | ~400MB | ~1GB | Código | ✅ **Escolha preferida** |
| TinyLlama 1.1B | ~700MB | ~1.5GB | Geral | ✅ |
| Phi-3 Mini | ~2GB | ~3GB | Geral/Código | ✅ boa |
| Llama 3.2 1B | ~800MB | ~2GB | Geral | ✅ |
| Gemma 2B | ~1.5GB | ~3GB | Geral | ⚠️ pesada |

**Recomendação inicial:** Qwen2.5-Coder 0.5B — menor, treinado especificamente para código.

### 4.3 O Que a naice-ai Faz

✅ **Faz:**
- Interpreta marcadores `#naice` e gera código contextual
- Sugestões de código inline na IDE (via LSP), offline
- Aprende padrões de sintaxe que funcionaram para o usuário
- Registra métricas locais sem salvar código
- Ajusta sugestões via fine-tuning leve (LoRA)
- Exporta e importa perfil de aprendizado

❌ **Não Faz:**
- Não salva o código do usuário (apenas padrões e métricas)
- Não envia dados para nenhum servidor, jamais
- Não compila sozinho — sempre mostra diff para o dev confirmar
- Não substitui o compilador — é pré-processador e auxiliar

### 4.4 Como o Aprendizado Funciona

O naice-ai registra (sem o código em si, apenas padrões):

```
- qual intenção (#naice) foi escrita
- qual código foi gerado
- o dev aceitou ou rejeitou?
- se rejeitou, o que escreveu no lugar?
- qual sintaxe foi usada (fn vs def, let vs var, etc.)
- em qual contexto (tipo de projeto, imports presentes)
- o código compilou sem erro?
```

Com o tempo, as sugestões ficam cada vez mais alinhadas ao estilo do dev específico. Uma `#naice inserir validação` para um dev que sempre usa `Result` vai gerar código diferente de um dev que prefere `if none`.

---

## 5. Arquitetura Técnica Unificada

```
naice/
├── naice-compiler/          ← compilador principal (Fases 1-4)
│   ├── naice-lexer/
│   ├── naice-parser/        ← identifica #naice no AST
│   ├── naice-ast/           ← nó IntentNode para #naice
│   └── naice-codegen/
│
├── naice-ai/                ← este módulo (Fase 5.5)
│   ├── runtime/             ← inferência via llama.cpp ou candle (Rust)
│   ├── intent/              ← interpreta #naice com contexto do AST
│   ├── metrics/             ← coleta de padrões (SQLite embutido)
│   ├── adapter/             ← LoRA para fine-tuning local leve
│   ├── lsp/                 ← sugestões inline na IDE
│   └── profile/             ← export/import do perfil (.naiceai)
│
└── naice-cli/               ← comandos naice ai / naice idea
```

### 5.1 Novo Nó na AST: `IntentNode`

```rust
// em naice-ast
pub enum Node {
    Function(FunctionNode),
    Variable(VariableNode),
    // ... outros nós
    Intent(IntentNode),  // ← novo, representa #naice
}

pub struct IntentNode {
    pub text: String,              // "inserir algoritmo de fila FIFO"
    pub references: Vec<String>,   // ["chamar_proximo", "adicionar_cliente"]
    pub constraints: Vec<String>,  // ["sem dependências externas"]
    pub span: Span,                // posição no arquivo
}
```

O parser reconhece `#naice` e cria um `IntentNode`. O codegen, ao encontrar um `IntentNode`, pausa e chama o naice-ai em vez de gerar código diretamente.

### 5.2 Runtime de Inferência

Duas opções avaliadas:
- **`llama.cpp`** (via bindings Rust) — mais maduro, suporte amplo de modelos
- **`candle`** (Hugging Face, puro Rust) — mais integrado ao ecossistema Rust

### 5.3 Fine-tuning com LoRA

LoRA (Low-Rank Adaptation) permite ajustes incrementais leves no modelo — muito menos custoso que fine-tuning completo, viável em hardware consumer com 8GB RAM. O adapter LoRA pessoal é o que é exportado/importado como `.naiceai`.

---

## 6. Interface do Usuário

### 6.1 Instalação

```bash
naice install
# → instala compilador (~50MB)
# → pergunta: "Instalar naice-ai? (~600MB, requer 2GB RAM) [s/N]"
```

### 6.2 Comandos CLI

```bash
# Motor de IA
naice ai --start                           # inicia o módulo
naice ai --ram 2GB                         # define RAM dedicada
naice ai --status                          # mostra status e métricas
naice ai --export meu_perfil.naiceai       # exporta aprendizado
naice ai --import meu_perfil.naiceai       # importa em outra máquina
naice ai --reset                           # apaga aprendizado local
naice ai --pause                           # pausa coleta de métricas

# Sintaxe híbrida
naice idea ideia.naice                     # gera projeto a partir de intenções puras
naice preview meu_arquivo.naice            # mostra o que #naice geraria, sem confirmar
```

### 6.3 Fluxo no Terminal

```bash
$ naice build calculadora.naice

[naice-ai] Encontrei 2 marcadores #naice. Gerando código...

─── #naice linha 8: "inserir logaritmo natural e logaritmo base 10" ───

+ fn log_natural(x: Float) -> Float {
+     if x <= 0.0 { return none }
+     return std.math.ln(x)
+ }
+
+ fn log_base10(x: Float) -> Float {
+     if x <= 0.0 { return none }
+     return std.math.log10(x)
+ }

Aceitar? [Enter=sim / n=não / e=editar]
```

### 6.4 Na IDE (via LSP)

- Sugestões inline enquanto digita `#naice`
- Badge: `naice-ai ativo | offline | 847 padrões aprendidos`
- Preview do código gerado antes de confirmar
- Nunca bloqueia o editor — roda em thread separada

---

## 7. Privacidade e Controle

Princípios inegociáveis:

1. **Zero telemetria** — nenhum dado sai da máquina, jamais
2. **O código nunca é salvo** — apenas padrões agregados e métricas
3. **Sempre mostra diff antes de inserir** — o dev tem controle total
4. **O usuário pode pausar, resetar ou desinstalar a qualquer momento**
5. **O perfil exportado é do usuário** — pode inspecionar, deletar, compartilhar
6. **Opt-in, não opt-out** — desativado por padrão na instalação

---

## 8. Posicionamento Estratégico

> *"A primeira linguagem de programação com IA embarcada que aprende seu estilo, interpreta suas intenções em linguagem natural, roda 100% offline e nunca toca seus dados."*

### Por que é difícil de copiar

- Não é um plugin — está no compilador
- O aprendizado é pessoal e cresce com o uso
- A referência cruzada (`#naice` que conhece suas funções) exige integração profunda com a AST
- O perfil portátil cria fidelidade sem lock-in

### Os três usuários em um arquivo

```naice
// Iniciante — só escreve intenções
#naice quero uma calculadora com histórico

// Intermediário — mistura intenção e direção
#naice inserir validação de entrada | rejeitar strings e negativos

// Avançado — escreve código, usa #naice só para boilerplate
fn somar(a: Float, b: Float) -> Float { return a + b }
#naice inserir as outras operações no mesmo padrão desta função
```

---

## 9. Checklist — Fase 5.5 (naice-ai)

### Compilador (pré-requisito)
- [ ] Adicionar `IntentNode` à AST em naice-ast
- [ ] Parser reconhece `#naice` e cria `IntentNode`
- [ ] Codegen pausa ao encontrar `IntentNode` e chama naice-ai
- [ ] Sistema de diff e confirmação no terminal

### Motor de IA
- [ ] Escolher runtime final (llama.cpp bindings vs candle)
- [ ] Baixar e testar Qwen2.5-Coder 0.5B localmente
- [ ] Criar crate `naice-ai` no Cargo Workspace
- [ ] Implementar módulo `intent` — interpreta #naice com contexto do AST
- [ ] Implementar módulo `metrics` com SQLite (crate `rusqlite`)
- [ ] Implementar inferência básica offline
- [ ] Implementar LoRA adapter para fine-tuning local
- [ ] Integrar com LSP para sugestões na IDE
- [ ] Implementar export/import de perfil (`.naiceai`)

### CLI e Tooling
- [ ] Implementar `naice ai` com todas as flags
- [ ] Implementar `naice idea <arquivo>` para intenções puras
- [ ] Implementar `naice preview` (mostra sem confirmar)
- [ ] Adicionar ao instalador como componente opcional

### Qualidade
- [ ] Testes de uso de RAM com diferentes configurações
- [ ] Benchmark: tempo de resposta do #naice em arquivos grandes
- [ ] Documentar política de privacidade do módulo
- [ ] Testar fluxo completo: #naice → diff → confirmação → compilação

---

**Documento criado em:** 2026-12-02  
**Baseado em:** discussão de concepção da linguagem nAIce  
**Substitui:** naice-ai-spec.md (versão anterior)  
**Próxima revisão:** após conclusão da Fase 4 (Tooling)

--------------------------------------------------------------------

outra coisa , assim , coloqueoi este modelo pequeno , pois cabe nas maiorias de pc e notbooks , mas se as pessoas quiserem colocar outros modelos maiores e mais potentes , podem , e mesmo se quiserem criar um coletivo paralelizado ? poderia tambem ne ? como se meu pc estiver ocioso , a comunidade cria um server centrarl e la paralelizam uma fracao de seu poder comptacional para resolver problemas maiores e compartilhar o que quiserem , seria uma possibilidade clara  que tambem ai e ver a questao da segurabca

Sim, e você acabou de descrever três coisas distintas que se encaixam perfeitamente:

1. Modelos substituíveis — já estava implícito, agora torna explícito
bash
naice ai --model qwen2.5-coder-0.5b    # padrão, vem junto
naice ai --model llama3.2-8b           # usuário baixa
naice ai --model deepseek-coder-33b    # quem tem GPU forte
naice ai --model custom ./meu-modelo.gguf  # modelo próprio

O naice-ai vira um runtime agnóstico de modelo — qualquer GGUF compatível com llama.cpp funciona. O modelo padrão é o menor, mas o teto é o hardware do usuário.

2. Poder computacional coletivo — isso tem nome e é mais profundo

O que você descreveu é uma rede de computação distribuída voluntária, como:

SETI@home (anos 90) — PCs ociosos processando dados de rádio telescópio
Folding@home — proteínas
BOINC — framework genérico

Mas aplicado a inferência e fine-tuning de LLMs para a própria linguagem. Ninguém fez isso ainda integrado a uma linguagem de programação.

Como funcionaria:

bash
naice ai --contribute 20%   
# quando ocioso, doa 20% da CPU/GPU para a rede
# processa fragmentos de tarefas da comunidade
# nunca vê o dado completo — só o fragmento

A rede central coordena, fragmenta as tarefas, agrega os resultados. Nenhum nó individual vê o problema inteiro.

3. A questão de segurança — e é séria

Você tocou no ponto mais crítico. Numa rede assim existem vetores de ataque reais:

Riscos:

Risco	Descrição
Envenenamento de modelo	Nós maliciosos enviam gradientes corrompidos para influenciar o modelo coletivo
Inferência de dados	A partir dos fragmentos, reconstruir dados privados de outros nós
Nó falso	Participar da rede fingindo contribuir, só consumindo
Ataque ao servidor central	Ponto único de falha e alvo óbvio

Soluções existentes:

Federated Learning — cada nó treina localmente, só envia gradientes (nunca dados)
Differential Privacy — adiciona ruído matemático aos gradientes, impossibilitando reconstrução de dados originais
Verificação de contribuição — prova criptográfica de que o nó fez trabalho real (como proof-of-work, mas útil)
Arquitetura P2P — sem servidor central, mais resiliente
Como isso ficaria na nAIce

Três camadas separadas e opcionais:

naice-ai/
├── local/      # modelo local, offline, sempre disponível
├── network/    # rede coletiva, opt-in, contribuição voluntária  
└── private/    # servidor próprio da empresa/time, auto-hospedado

O usuário escolhe em qual camada quer operar — ou nas três ao mesmo tempo.

Isso transforma a nAIce em algo maior que uma linguagem — vira uma infraestrutura de IA distribuída e soberana, onde a comunidade de desenvolvedores é dona do modelo coletivo.

Adiciono isso como Fase 6 — naice-network na spec? Merece seção própria com os detalhes de segurança documentados desde o início.

======================================================================


