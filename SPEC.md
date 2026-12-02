# SPEC.md — Gramática Formal da Linguagem nAIce

**Versão:** 0.1 (MVP)  
**Notação:** EBNF (ISO/IEC 14977 estilo estendido)  
**Convenções:**

| Símbolo   | Significado                          |
| --------- | ------------------------------------ |
| `=`       | definição                            |
| `;`       | fim de regra (meta — não é sintaxe nAIce) |
| `\|`      | alternativa                          |
| `{ X }`   | zero ou mais X                       |
| `[ X ]`   | X opcional                           |
| `( X )`   | agrupamento                          |
| `"…"`     | literal terminal                     |
| (*…*)     | comentário da gramática              |

> **Nota de superfície:** o *lexer* aceita **sinônimos** (ver §6) e os normaliza para os terminais canônicos abaixo. O formatador `naice fmt` reescreve o código na forma padrão.

---

## 1. Programa

```ebnf
program        = { use_decl | fn_decl } ;

use_decl       = use_kw path [ "as" IDENT ] ;
path           = IDENT { "." IDENT } ;

fn_decl        = fn_kw IDENT "(" [ param_list ] ")" [ "->" type_expr ] block ;
param_list     = param { "," param } [ "," ] ;
param          = IDENT ":" type_expr ;
```

---

## 2. Tipos

```ebnf
type_expr      = named_type | generic_type ;
named_type     = type_name ;
generic_type   = type_name "[" type_list "]" ;
type_list      = type_expr { "," type_expr } [ "," ] ;

type_name      = "String" | "Int" | "Float" | "Bool" | "List"
               | IDENT ;   (* tipos de usuário / bridges *)
```

O retorno vazio é **implícito** (ausência de `-> type_expr`).  
Sinônimos `void` / `None` no lexer são aceitos como anotação explícita de retorno vazio e normalizados para ausência de tipo (ou tipo unitário interno).

---

## 3. Blocos e Statements

Blocos usam **chaves `{ }`**. Não há indentação significativa.  
**Ponto e vírgula `;` não é obrigatório** (newline ou `}` encerram o statement).

```ebnf
block          = "{" { statement } "}" ;

statement      = let_stmt
               | const_stmt
               | assign_stmt
               | return_stmt
               | if_stmt
               | for_stmt
               | while_stmt
               | expr_stmt ;

let_stmt       = let_kw IDENT [ ":" type_expr ] "=" expression ;
const_stmt     = "const" IDENT [ ":" type_expr ] "=" expression ;
assign_stmt    = IDENT "=" expression ;          (* atribuição / binding inferido no MVP *)
return_stmt    = "return" [ expression ] ;
expr_stmt      = expression ;

if_stmt        = "if" expression block [ "else" ( if_stmt | block ) ] ;
for_stmt       = "for" IDENT "in" expression block ;
while_stmt     = "while" expression block ;
```

---

## 4. Expressões (precedência crescente na árvore de parsing)

```ebnf
expression     = logic_or ;

logic_or       = logic_and { or_op logic_and } ;
logic_and      = equality { and_op equality } ;
equality       = comparison { ( "==" | "!=" ) comparison } ;
comparison     = term { ( "<" | "<=" | ">" | ">=" ) term } ;
term           = factor { ( "+" | "-" ) factor } ;
factor          = unary { ( "*" | "/" | "%" ) unary } ;
unary          = ( "-" | not_op ) unary | postfix ;
postfix        = primary { trailer } ;
trailer        = call | field | index ;

call           = "(" [ arg_list ] ")" ;
field          = "." IDENT ;
index          = "[" expression "]" ;
arg_list       = expression { "," expression } [ "," ] ;

primary        = literal
               | IDENT
               | "print" call          (* builtin normalizado *)
               | list_lit
               | "(" expression ")" ;

list_lit       = "[" [ arg_list ] "]" ;

literal        = INT | FLOAT | STRING | "true" | "false" | "none" ;
```

Operadores lógicos canônicos:

```ebnf
and_op         = "and" ;     (* sinonimo lexer: "&&" *)
or_op          = "or" ;      (* sinonimo lexer: "||" *)
not_op         = "not" ;     (* sinonimo lexer: "!"  *)
```

---

## 5. Léxico

```ebnf
IDENT          = letter { letter | digit | "_" } ;
letter         = "A"…"Z" | "a"…"z" | "_" ;
digit          = "0"…"9" ;

INT            = digit { digit } ;
FLOAT          = digit { digit } "." digit { digit } ;

STRING         = '"' { string_char | escape | interpolation } '"' ;
string_char    = (* qualquer caractere exceto '"' '\' '{' não escapados *) ;
escape         = "\" ( '"' | "\" | "n" | "t" | "r" | "{" | "}" ) ;
interpolation  = "{" expression "}" ;   (* "Ativo: {nome}" *)

fn_kw          = "fn" ;      (* aliases: def, func, function *)
let_kw         = "let" ;     (* aliases: var, mut *)
use_kw         = "use" ;     (* aliases: import, include *)

COMMENT_LINE   = "//" { qualquer_exceto_newline } ;
COMMENT_BLOCK  = "/*" { qualquer } "*/" ;
WHITESPACE     = espaço | tab | newline ;   (* sem significado estrutural *)
```

---

## 6. Tabela de Sinônimos Léxicos (normativa)

O lexer mapeia aliases → token interno. O parser só vê a forma canônica.

| Conceito | Forma padrão | Sinônimos aceitos | Token interno |
| -------- | ------------ | ----------------- | ------------- |
| Função | `fn` | `def`, `func`, `function` | `TOK_FN` |
| Retorno vazio | *(implícito)* | `void`, `None` | `TOK_VOID` |
| Texto | `String` | `str`, `string` | `TOK_TYPE_STR` |
| Inteiro | `Int` | `int`, `i32`, `i64` | `TOK_TYPE_INT` |
| Float | `Float` | `float`, `double`, `f64` | `TOK_TYPE_FLOAT` |
| Booleano | `Bool` | `bool` | `TOK_TYPE_BOOL` |
| Lista | `List` | `list`, `Vec`, `vector` | `TOK_TYPE_LIST` |
| Literais bool | `true` / `false` | `True` / `False` | `TOK_BOOL` |
| Nulo | `none` | `None`, `null`, `nil` | `TOK_NONE` |
| Importação | `use` | `import`, `include` | `TOK_IMPORT` |
| Variáveis | `let` / `const` | `var`, `mut` | `TOK_VAR` / `TOK_CONST` |
| Lógica | `and`, `or`, `not` | `&&`, `\|\|`, `!` | `TOK_AND` / `TOK_OR` / `TOK_NOT` |
| Saída | `print` | `println`, `printf` | `TOK_PRINT` |

---

## 7. Exemplos válidos (aceitados pela gramática)

```naice
use python.numpy as np
use rust.crypto

fn exibir_ativos(usuarios: List[String]) {
    for nome in usuarios {
        if nome != "" {
            print("Ativo: {nome}")
        }
    }
}

fn analisar_lote(valores: List[Float]) -> Float {
    if valores.len() == 0 {
        return 0.0
    }

    media = np.mean(valores)
    assinatura = crypto.sha256(str(media))
    print("Média: {media} | Hash: {assinatura}")

    return media
}
```

Forma com sinônimos (equivalente após o lexer; `naice fmt` reescreve para o padrão):

```naice
import python.numpy as np

def analisar_lote(valores: list[float]) -> float {
    if valores.len() == 0 {
        return 0.0
    }
    var media = np.mean(valores)
    print("Média: {media}")
    return media
}
```

---

## 8. Restrições do MVP (fora desta gramática por enquanto)

- Declarações `struct` / `enum` / `trait`
- Generics em funções (`fn id[T](x: T) -> T`)
- Pattern matching / `match`
- Async / `await`
- Macros
- Módulos aninhados além de `use path`

Esses itens entram em revisões posteriores de `SPEC.md` sem quebrar os pilares de `ZEN.md`.
