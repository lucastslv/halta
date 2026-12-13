# Especificação do Formato `.jff` (XML) — Máquinas de Turing

Especificação completa do formato XML `.jff` (extensões `.jff` e `.xml`) para interoperabilidade de Máquinas de Turing de 1 fita, Multi-Fita e Building Blocks.

---

## 1. Estrutura Raiz do Documento

```xml
<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<structure>
    <type>turing</type>
    <!-- Opcional: presente somente quando tape_count > 1 -->
    <tapes>2</tapes>
    <automaton>
        <!-- <state> / <block>, <transition>, sub-máquinas de bloco, <note> -->
    </automaton>
</structure>
```

### 1.1 Identificação do Tipo na Leitura
Ao ler um documento `<structure>`:
1. Verificar `<type>`:
   - `"turing"`: Máquina de Turing padrão ou multi-fita.
   - `"turingbb"`: Máquina de Turing com Building Blocks.
   - Outros valores (`"fa"`, `"pda"`, `"grammar"`, `"re"`, `"mealy"`, `"moore"`, `"lsystem"`, etc.): retornar erro tipado `UnsupportedStructureType(String)`.
   - Ausência de `<type>` (salvo se inferível por `<tapes>` ou `<block>`): retornar erro `MissingTypeTag`.
2. Verificar `<tapes>` (filho direto de `<structure>`):
   - Se ausente: `tape_count = 1`.
   - Se presente: inteiro decimal $\ge 1$. Valor não numérico ou $< 1$ é erro. (Em modo de compatibilidade estrita, opcionalmente rejeitar $> 5$.)
3. Container de estados e transições:
   - Padrão: primeiro elemento `<automaton>` dentro de `<structure>`.
   - **Formato legado (plano):** se não existir `<automaton>`, o próprio `<structure>` contém diretamente os elementos `<state>`, `<transition>` e `<note>`.

### 1.2 Emissão na Escrita
- Sempre envolver estados, transições e notas dentro de `<automaton>`.
- Emitir `<type>turing</type>` (ou `<type>turingbb</type>` se usar building blocks).
- Emitir `<tapes>N</tapes>` **somente** se `tape_count > 1` (omitir para 1 fita).

---

## 2. Estados (`<state>`)

```xml
<state id="0" name="q0">
    <x>100.0</x>
    <y>150.0</y>
    <label>inicio</label>
    <initial/>
    <final/>
</state>
```

### Regras de Leitura
- **`@id`** (obrigatório): inteiro não-negativo único dentro da máquina. ID ausente, inválido ou duplicado deve retornar erro.
- **`@name`** (opcional): string de exibição. Se ausente ou vazio, assume `"q{id}"`. Se existir também um sub-elemento `<name>...</name>`, o texto do sub-elemento sobrescreve `@name`.
- **`<x>`, `<y>`** (opcionais): ponto flutuante (`f64`). Se ambos presentes, `position = Some((x, y))`; se ausentes, `position = None`; se presentes com valor não-numérico, retornar erro.
- **`<label>`** (opcional): string descritiva (pode conter `\n`).
- **`<initial/>`** (opcional): presença da tag (vazia) marca o estado como inicial.
- **`<final/>`** (opcional): presença da tag (vazia) marca o estado como final.

### Regras de Escrita
- Ordenar estados por `id` crescente.
- Emitir `@id` e `@name`.
- Emitir `<x>` e `<y>` quando `position` for `Some` (ou `0.0` se exigido por consumidores visuais).
- Emitir `<label>`, `<initial/>`, `<final/>` somente quando aplicáveis.

---

## 3. Transições (`<transition>`)

### 3.1 Máquina de 1 Fita (`tape_count == 1`)

```xml
<transition>
    <from>0</from>
    <to>1</to>
    <controlx>180</controlx>
    <controly>95</controly>
    <read>a</read>
    <write>b</write>
    <move>R</move>
</transition>
```

### 3.2 Máquina Multi-Fita (`tape_count > 1`)
Cada `<read>`, `<write>` e `<move>` recebe o atributo **`tape="1"` até `tape="k"` (1-indexado)**:

```xml
<transition>
    <from>0</from>
    <to>1</to>
    <read tape="1">a</read>
    <write tape="1">a</write>
    <move tape="1">R</move>
    <read tape="2"/>
    <write tape="2">a</write>
    <move tape="2">R</move>
    <read tape="3">~</read>
    <write tape="3">~</write>
    <move tape="3">S</move>
</transition>
```

### 3.3 Regras de Leitura e Defaults
- **`<from>` e `<to>`** (obrigatórios): inteiros referenciando `@id` de estados já definidos nesta máquina. Se ausentes ou apontando para ID inexistente, retornar erro.
- **`<controlx>`, `<controly>`** (opcionais): coordenadas do ponto de controle da curva visual (aceitar inteiros ou floats).
- **Atributo `@tape` em `<read>`, `<write>`, `<move>`:**
  - Se ausente ou vazio: assume `1` (índice interno `0`).
  - Se presente: inteiro em `1..=tape_count`; fora desse intervalo ou não numérico é erro.
- **Símbolo Branco (`□`, `\u{25A1}`):**
  - Tag vazia (`<read/>`, `<read></read>`, `<write/>`, `<write></write>`) representa `BLANK` (`□`).
  - Na escrita, `BLANK` **deve** ser serializado como tag vazia (`<read/>` / `<write/>` ou com `@tape`), **nunca** como o caractere literal `□` (para manter compatibilidade com outros leitores `.jff`).
- **Valores padrão quando alguma tag de uma fita está omitida:**
  - `read`: `BLANK` (`□`)
  - `write`: `BLANK` (`□`)
  - `move`: `R` (`Right`)
- **Padrões especiais em `<read>` / `<write>`:**
  - Wildcard: `~`
  - Negação: `!a`, `!` (este último normaliza para `!□`)
  - Atribuição de variável: `a,b}x`
  - Escape XML padrão (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`) é decodificado automaticamente pelo parser XML e re-escapado na escrita.
- **Direção (`<move>`):** apenas `"L"`, `"R"` ou `"S"`; qualquer outro valor é erro.

### 3.4 Regras de Escrita
- Para `tape_count == 1`: **omitir** o atributo `tape` nas tags `<read>`, `<write>`, `<move>`.
- Para `tape_count > 1`: emitir `tape="1"`, ..., `tape="k"` em cada fita, na ordem `1..=k`.
- `<controlx>` e `<controly>` **devem** ser emitidos como inteiros arredondados (sem ponto decimal, ex.: `<controlx>180</controlx>`), pois o JFLAP faz `Integer.parseInt` nessas tags e falha com `NumberFormatException` diante de floats como `180.0`.

---

## 4. Notas (`<note>`)

```xml
<note>
    <text>Texto da anotação</text>
    <x>240.0</x>
    <y>60.0</y>
</note>
```

- Se `<text>` estiver ausente, a nota pode ser ignorada.
- `<x>` e `<y>` são `f64` (erro se presentes mas não numéricos).

---

## 5. Building Blocks (`<type>turingbb</type>`) — P2

```xml
<structure>
    <type>turingbb</type>
    <automaton>
        <block id="0" name="ShiftRight">
            <tag>Machine0</tag>
            <x>120.0</x>
            <y>100.0</y>
            <initial/>
        </block>
        <block id="1" name="Done">
            <tag>Machine1</tag>
            <x>300.0</x>
            <y>100.0</y>
            <final/>
        </block>
        <transition block="true">
            <from>0</from>
            <to>1</to>
            <read>a</read>
        </transition>
        <Machine0>
            <!-- estados/blocos e transições internos -->
        </Machine0>
        <Machine1/>
    </automaton>
</structure>
```

### Regras Específicas de Building Blocks
- `<block>` tem os mesmos atributos/filhos de `<state>` mais `<tag>InternalName</tag>`.
- O texto de `<tag>` identifica o nome do elemento XML (dentro do documento) que contém a definição recursiva da sub-máquina daquele bloco.
- Se o elemento referenciado estiver vazio (sem estados/blocos internos), o bloco atua como um estado simples.
- Na escrita, nomes de tag de sub-máquina devem remover caracteres inválidos em nomes XML (`'`, `&`, `"`, `<`, `>`, espaço).
- **`<transition block="true">`:**
  - Na escrita: emitir atributo `block="true"` e apenas `<read>` (sem `<write>` nem `<move>`).
  - Na leitura: definir `is_block_transition = true`, `write = Keep ('~')` e `move = Stay ('S')` para todas as fitas.
