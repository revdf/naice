# nAIce Language — Extensão VS Code

Syntax highlighting para arquivos `.naice` via gramática TextMate (`source.naice`).

## O que faz

- Colore palavras-chave e aliases (`fn`/`def`, `let`/`var`, tipos, booleanos, nulos)
- Strings com escapes e interpolação `"Olá: {nome}"`
- Declarações e chamadas de função, parâmetros e anotações de tipo
- Comentários `//` e `/* */`
- Imports `use` / `import` / `include` (caminho do módulo só nessas linhas)
- Indentação automática ao abrir `{`

A gramática segue o que o lexer/compilador nAIce realmente aceita (MVP).

## Instalar via `.vsix`

1. Na pasta `editors/vscode/`, gere o pacote:
   ```bash
   npx @vscode/vsce package
   ```
2. No VS Code / Cursor: **Cmd/Ctrl+Shift+P** → `Extensions: Install from VSIX...`
3. Selecione o arquivo `naice-0.1.0.vsix` gerado
4. Abra qualquer `.naice` (por exemplo `examples/showcase.naice`)

## Usar a mesma gramática em outros editores

### Sublime Text

1. Copie `syntaxes/naice.tmLanguage.json` para o pacote de usuário do Sublime  
   (ex.: `Packages/User/naice.tmLanguage.json`)
2. Associe a extensão `.naice` a essa sintaxe em Preferences → Settings, ou via arquivo `.sublime-syntax` / rename se necessário
3. Reinicie o Sublime e abra um `.naice`

### JetBrains (IntelliJ, CLion, etc.)

1. **Settings → Editor → TextMate Bundles → +**
2. Aponte para a pasta que contém `syntaxes/naice.tmLanguage.json` (ou um bundle TextMate com esse arquivo)
3. Associe `*.naice` se o IDE pedir
4. Aplique e reabra o arquivo

## Desenvolvimento

Arquivos principais:

- `syntaxes/naice.tmLanguage.json` — gramática
- `language-configuration.json` — comentários, brackets, indentação
- `package.json` — registro da linguagem

Não publique no Marketplace a partir deste fluxo; use o `.vsix` local.

## Licença

MIT — Copyright (c) 2024 Rhaniere Evaristo Vieira
