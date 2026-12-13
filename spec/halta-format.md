# Especificação do Formato Nativo `.halta` (JSON v1)

Especificação formal do formato nativo `.halta` do simulador **Halta**, projetado para armazenar projetos completos de Máquinas de Turing (1 fita, multi-fita com $k \ge 1$ sem limite de 5 fitas, e Building Blocks), configurações de simulação, suíte de testes embutidos, metadados do projeto e enquadramento do canvas, mantendo conversão bidirecional com `.jff`.

Esquema JSON correspondente: [halta.schema.json](halta.schema.json).

---

## 1. Codificação e Estrutura Raiz

Um arquivo `.halta` é um documento **JSON UTF-8** contendo um objeto raiz:

```json
{
  "format": "halta",
  "version": 1,
  "meta": {
    "title": "Cópia em 2 fitas",
    "description": "Copia a fita 1 para a fita 2.",
    "author": "Halta"
  },
  "machine": {
    "tapes": 2,
    "initial": 0,
    "finals": [2],
    "states": [
      { "id": 0, "name": "q0", "label": "copia", "x": 120.0, "y": 140.0 }
    ],
    "transitions": [
      {
        "from": 0,
        "to": 0,
        "control": [220.5, 95.0],
        "ops": [
          { "read": "0", "write": "0", "move": "R" },
          { "read": "",  "write": "0", "move": "R" }
        ]
      }
    ],
    "notes": [
      { "text": "Fita 2 inicia vazia", "x": 160.0, "y": 40.0 }
    ]
  },
  "simulation": {
    "accept_by_final_state": true,
    "accept_by_halting": false,
    "allow_transitions_from_final_state": false,
    "allow_stay": true,
    "max_steps": 10000,
    "max_configurations": 100000,
    "deduplicate_visited": false,
    "negation_else_priority": true
  },
  "tests": [
    {
      "name": "binário simples",
      "comment": "caso básico",
      "inputs": ["101", ""],
      "expected": "accepted",
      "expected_outputs": ["101", "101"]
    }
  ],
  "view": {
    "pan": [0.0, 0.0],
    "zoom": 1.0
  }
}
```

### Campos Raiz

| Campo | Tipo | Obrigatório | Regra |
|---|---|---|---|
| `format` | `string` | Sim | Deve ser exatamente `"halta"`. |
| `version` | `integer` | Sim | Versão do esquema. Atualmente `1`. Valores maiores que `1` ou `0` retornam erro `UnsupportedVersion`. |
| `meta` | `object` | Não | Metadados opcionais do projeto (`title`, `description`, `author`). Omitido na escrita quando vazio. |
| `machine` | `object` | Sim | Definição da Máquina de Turing raiz. |
| `simulation` | `object` | Não | Sobrescritas de `SimulationConfig`. Campos omitidos usam o padrão; a seção inteira é omitida na escrita quando igual ao padrão. |
| `tests` | `array` | Não | Suíte de casos de teste embutidos (*Multiple Run*). Omitido quando vazio. |
| `view` | `object` | Não | Estado salvo da câmera do canvas (`pan: [x, y]`, `zoom`). Omitido quando `None`. |

### Compatibilidade Futura
- Campos extras desconhecidos (como `"$schema"`) são ignorados na leitura dentro da mesma versão maior (`version == 1`).
- A serialização emite JSON formatado (indentação de 2 espaços) terminado com `\n`.

---

## 2. Máquina (`machine`) e Submáquinas (`inner`)

| Campo | Tipo | Obrigatório | Regra |
|---|---|---|---|
| `tapes` | `integer` | Sim | Número de fitas ($\ge 1$, sem limite artificial de 5). |
| `initial` | `integer \| null` | Não | ID do estado inicial; se presente, deve existir em `states`. |
| `finals` | `array<integer>` | Não | IDs de estados finais (default `[]`); cada ID deve existir em `states`. Serializado em ordem crescente sem duplicatas. |
| `states` | `array<State>` | Não | Lista de estados (default `[]`). IDs devem ser únicos dentro da máquina. Serializados em ordem crescente de `id`. |
| `transitions` | `array<Transition>` | Não | Lista de transições (default `[]`), preservando ordem de inserção. |
| `notes` | `array<Note>` | Não | Anotações visuais (default `[]`). Omitido na escrita quando vazio. |

### 2.1 Estado (`State`)

| Campo | Tipo | Obrigatório | Regra |
|---|---|---|---|
| `id` | `integer` (`u32`) | Sim | Identificador único não-negativo na máquina. |
| `name` | `string` | Não | Nome de exibição. Se ausente ou vazio, assume `"q{id}"`. |
| `label` | `string` | Não | Rótulo descritivo opcional (aceita múltiplas linhas). |
| `x`, `y` | `number` (`f64`) | Não | Coordenadas finitas no canvas. Se apenas uma for fornecida ou não-finita, é erro. |
| `tag` | `string` | Não | Nome interno de Building Block (`turingbb`) para interoperabilidade com `.jff`. |
| `inner` | `Machine` | Não | Submáquina embutida recursiva (mesma estrutura de `machine`). Sua contagem `tapes` deve coincidir com a máquina pai quando não-vazia. |

### 2.2 Transição (`Transition`)

| Campo | Tipo | Obrigatório | Regra |
|---|---|---|---|
| `from` | `integer` | Sim | ID de estado de origem existente. |
| `to` | `integer` | Sim | ID de estado de destino existente. |
| `block` | `boolean` | Não | `true` para transição de Building Block (default `false`). Omitido na escrita quando `false`. |
| `control` | `[number, number]` | Não | Ponto de controle Bézier `[cx, cy]` em precisão `f64` (coordenadas finitas). |
| `ops` | `array<TapeOp>` | Sim | Exatamente `machine.tapes` operações, uma por fita em ordem `1..=tapes`. |

### 2.3 Operação por Fita (`TapeOp`)

| Campo | Tipo | Obrigatório | Regra |
|---|---|---|---|
| `read` | `string` | Não (default `""`) | Padrão de leitura: `""` (branco `□`), caractere único, `"~"` (wildcard), `"!"` (`!□`), `"!c"`, ou `"s1,s2}v"`. |
| `write` | `string` | Não (default `""` em transições normais; `"~"` em transições `block: true`) | Ação de escrita: `""` (branco `□`), caractere único (ou variável), ou `"~"` (manter). |
| `move` | `"L" \| "R" \| "S"` | Não (default `"R"` em transições normais; `"S"` em transições `block: true`) | Direção do cabeçote. |

- **Regra do símbolo branco:** `BLANK` (`□`, `\u{25A1}`) **nunca** é escrito literalmente em `read`/`write`; deve ser sempre serializado como `""` (e `!□` como `"!"`).
- Em transições `block: true`, `write` e `move` são omitidos na escrita e normalizados para `Keep` (`"~"`) e `Stay` (`"S"`) na leitura.

### 2.4 Nota (`Note`)

| Campo | Tipo | Obrigatório | Regra |
|---|---|---|---|
| `text` | `string` | Sim | Conteúdo textual da nota. |
| `x`, `y` | `number` (`f64`) | Não | Coordenadas opcionais finitas (ambas presentes ou ambas ausentes). |

---

## 3. Configuração de Simulação (`simulation`)

Todos os campos são opcionais na leitura (herdando os valores padrão de `SimulationConfig`):

| Campo | Tipo | Padrão |
|---|---|---|
| `accept_by_final_state` | `boolean` | `true` |
| `accept_by_halting` | `boolean` | `false` |
| `allow_transitions_from_final_state` | `boolean` | `false` |
| `allow_stay` | `boolean` | `true` |
| `max_steps` | `integer` | `10000` |
| `max_configurations` | `integer` | `100000` |
| `deduplicate_visited` | `boolean` | `false` |
| `negation_else_priority` | `boolean` | `true` |

---

## 4. Casos de Teste Embutidos (`tests`)

Cada item de `tests` descreve um caso de teste (*Multiple Run* / validação automatizada):

| Campo | Tipo | Obrigatório | Regra |
|---|---|---|---|
| `name` | `string` | Não | Nome curto do caso de teste. |
| `comment` | `string` | Não | Observação explicativa. |
| `inputs` | `array<string>` | Sim | Entradas das fitas. Deve ter comprimento igual a `machine.tapes` (ou `1` para atalho na fita 1, normalizado com `""` nas demais). |
| `expected` | `"accepted" \| "rejected" \| "limit_exceeded"` | Não | Resultado esperado opcional. |
| `expected_outputs` | `array<string>` | Não | Saídas esperadas das fitas quando aceito; se presente, deve ter comprimento igual a `machine.tapes`. |

---

## 5. Câmera do Canvas (`view`)

| Campo | Tipo | Obrigatório | Regra |
|---|---|---|---|
| `pan` | `[number, number]` | Sim | Deslocamento `[x, y]` finito. |
| `zoom` | `number` | Sim | Fator de zoom estritamente positivo e finito (`> 0.0`). |

---

## 6. Detecção de Formato e Conversão `.halta` ↔ `.jff`

### Auto-detecção
Ao abrir um arquivo sem formato explícito:
1. Inspeciona o primeiro caractere não-branco do conteúdo (ignorando BOM UTF-8):
   - `{` → `ProjectFormat::Halta`
   - `<` → `ProjectFormat::Jff`
2. Em caso de conteúdo ambíguo, recorre à extensão do caminho (`.halta` → `Halta`; `.jff`/`.xml` → `Jff`).

### Avisos na Exportação para `.jff` (`JffExportWarning`)
Como `.jff` não representa todos os recursos de `.halta`, a exportação emite avisos explícitos quando aplicável:
- `TooManyTapesForJflap`: `machine.tapes > 5` (o JFLAP 7.1 rejeita arquivos com mais de 5 fitas).
- `MultiTapeBuildingBlocks`: `machine.has_building_blocks() && machine.tapes > 1` (o JFLAP 7.1 só suporta Building Blocks de 1 fita).
- `CustomSimulationConfigOmitted`: `simulation != SimulationConfig::default()`.
- `TestsOmitted`: `tests` não está vazio.
- `MetadataOmitted`: `meta` possui título, descrição ou autor.
- `ViewOmitted`: `view` está presente.
