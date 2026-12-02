# naice-ai — Módulo de Inteligência Artificial Embarcada
## Especificação Técnica e Conceitual

**Status:** Planejado — Fase 5.5 (após Tooling, antes de Ecossistema v1.0)  
**Prioridade:** Alta (diferencial estratégico único)  
**Dependências:** Fases 1–4 completas (compilador + tooling funcionando)

---

## 1. A Ideia Original

Durante a concepção da linguagem nAIce, surgiu a ideia de embutir uma LLM (Large Language Model) pequena diretamente no motor da linguagem. A proposta central é:

- A LLM vem **junto com a instalação** (opcional, escolha do usuário)
- Roda **100% offline**, sem enviar nada para servidores externos
- **Aprende continuamente** com o estilo de código do próprio usuário
- O usuário controla **quanta RAM e memória** dedicar ao módulo
- O aprendizado pode ser **exportado e importado** entre máquinas
- Na IDE, funciona como **assistente offline de código** com contexto pessoal

---

## 2. Por Que Isso É Único

Nenhuma linguagem de programação hoje faz isso nativamente. O que existe:

| Ferramenta | Aprende seu estilo? | Offline? | Faz parte da linguagem? |
|---|---|---|---|
| GitHub Copilot | ❌ | ❌ | ❌ |
| Cursor AI | ❌ | ❌ | ❌ |
| Tabnine | ⚠️ parcial | ⚠️ parcial | ❌ |
| **naice-ai** | ✅ | ✅ | ✅ |

O diferencial real: **é parte do motor**, não um plugin externo.

---

## 3. Modelos Candidatos (LLMs Pequenas)

| Modelo | Tamanho | RAM Mínima | Foco | Viabilidade |
|---|---|---|---|---|
| **Qwen2.5-Coder 0.5B** | ~400MB | ~1GB | Código | ✅ **Escolha preferida** |
| TinyLlama 1.1B | ~700MB | ~1.5GB | Geral | ✅ |
| Phi-3 Mini | ~2GB | ~3GB | Geral/Código | ✅ boa |
| Llama 3.2 1B | ~800MB | ~2GB | Geral | ✅ |
| Gemma 2B | ~1.5GB | ~3GB | Geral | ⚠️ pesada |

**Recomendação inicial:** Qwen2.5-Coder 0.5B — menor, treinado especificamente para código.

---

## 4. O Que a naice-ai Faz (e Não Faz)

### Faz ✅
- Sugestões de código inline na IDE (via LSP), offline
- Aprende padrões de sintaxe que funcionaram no contexto do usuário
- Registra métricas locais: qual sintaxe foi usada, em qual contexto, se compilou sem erro
- Ajusta sugestões com base no histórico pessoal (fine-tuning leve via LoRA)
- Exporta o "perfil de aprendizado" para arquivo portátil
- Importa perfil em outra máquina
- Permite ao usuário configurar quanto de RAM dedicar

### Não Faz ❌
- Não salva o código do usuário (apenas padrões e métricas agregadas)
- Não envia dados para nenhum servidor
- Não aprende em "tempo real de compilação" (seria caro demais)
- Não substitui o compilador — é auxiliar

---

## 5. Arquitetura Técnica

```
naice/
├── naice-compiler/     ← compilador principal (Fases 1-4)
├── naice-ai/           ← este módulo
│   ├── runtime/        ← inferência via llama.cpp ou candle (Rust)
│   ├── metrics/        ← coleta de padrões (SQLite embutido)
│   ├── adapter/        ← LoRA adapter para fine-tuning local leve
│   ├── lsp/            ← integração com Language Server Protocol
│   └── profile/        ← export/import do perfil de aprendizado
└── naice-cli/          ← comandos `naice ai ...`
```

### Runtime de Inferência
Duas opções avaliadas:
- **`llama.cpp`** (via bindings Rust) — mais maduro, suporte amplo de modelos
- **`candle`** (Hugging Face, puro Rust) — mais integrado ao ecossistema Rust

### Sistema de Métricas (SQLite local)
O que é registrado (sem código, apenas padrões):
```
- tipo de construção usada (loop, fn, match, etc.)
- contexto (tipo de arquivo, imports presentes)
- resultado (compilou? erro? qual erro?)
- tempo até compilação bem-sucedida
- sintaxe escolhida entre sinônimos (ex: fn vs def)
```

### Fine-tuning com LoRA
- **LoRA** (Low-Rank Adaptation) — técnica que permite ajustes incrementais leves no modelo
- Muito menos custoso que fine-tuning completo
- Viável em hardware consumer (8GB RAM)
- O adapter LoRA pessoal é o que é exportado/importado

---

## 6. Interface do Usuário

### Instalação
```bash
naice install
# → instala compilador (~50MB)
# → pergunta: "Instalar naice-ai? (~600MB, requer 2GB RAM) [s/N]"
```

### Comandos CLI
```bash
naice ai --start              # inicia o módulo de IA
naice ai --ram 2GB            # define RAM dedicada
naice ai --ram 4GB            # mais RAM = sugestões mais rápidas
naice ai --status             # mostra status, métricas coletadas
naice ai --export meu_perfil.naiceai   # exporta aprendizado
naice ai --import meu_perfil.naiceai   # importa em outra máquina
naice ai --reset              # apaga todo o aprendizado local
naice ai --pause              # pausa coleta de métricas
```

### Na IDE (via LSP)
- Sugestões inline enquanto digita
- Badge mostrando "naice-ai ativo | offline"
- Sugestão com contexto: "Você costuma usar `fn` neste padrão"
- Nunca bloqueia o editor — roda em thread separada

---

## 7. Privacidade e Controle

Princípios inegociáveis:

1. **Zero telemetria** — nenhum dado sai da máquina, jamais
2. **O código nunca é salvo** — apenas padrões agregados e métricas
3. **O usuário pode pausar, resetar ou desinstalar a qualquer momento**
4. **O perfil exportado é do usuário** — pode inspecionar, deletar, compartilhar
5. **Opt-in, não opt-out** — desativado por padrão na instalação

---

## 8. Checklist — Fase 5.5 (naice-ai)

- [ ] Pesquisar e escolher runtime final (llama.cpp bindings vs candle)
- [ ] Baixar e testar Qwen2.5-Coder 0.5B localmente
- [ ] Criar crate `naice-ai` no Cargo Workspace
- [ ] Implementar módulo `metrics` com SQLite (crate `rusqlite`)
- [ ] Implementar inferência básica offline (sugestão de código)
- [ ] Integrar com LSP (`naice-lsp`) para sugestões na IDE
- [ ] Implementar LoRA adapter para fine-tuning local
- [ ] Implementar comandos `naice ai` no CLI
- [ ] Implementar export/import de perfil (`.naiceai`)
- [ ] Testes de uso de RAM com diferentes configurações
- [ ] Documentar política de privacidade do módulo
- [ ] Adicionar ao instalador como componente opcional

---

## 9. Posicionamento Estratégico

Este módulo transforma a nAIce de "mais uma linguagem compilada" em algo com diferencial difícil de copiar:

> *"A primeira linguagem de programação com IA embarcada que aprende seu estilo, roda offline e nunca toca seus dados."*

Isso cria um efeito de rede **pessoal** — quanto mais você usa, mais útil fica **para você especificamente**. E o perfil portátil significa que o aprendizado te acompanha para qualquer máquina.

---

**Documento criado em:** 2026-12-02  
**Baseado em:** discussão de concepção da linguagem nAIce  
**Próxima revisão:** após conclusão da Fase 4 (Tooling)
