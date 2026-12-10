# Especificação Comportamental: Máquina de Turing e Máquina de Turing Multi-Fita

## 1. Definição Formal e Estrutura da Máquina

Uma Máquina de Turing de $k$ fitas ($k \ge 1$) é composta por:

- **`tape_count: usize`** ($k \ge 1$): número fixo de fitas da máquina.
  - O motor deve suportar qualquer $k \ge 1$ (um modo opcional de validação estrita pode restringir $1 \le k \le 5$ quando interoperando com ferramentas legadas que impõem esse teto).
- **Estados ($Q$)**: conjunto finito de estados identificados por um ID inteiro único (`u32`). Cada estado possui:
  - `id`: identificador inteiro único (ao criar automaticamente, atribuir o menor inteiro $\ge 0$ disponível; listagens canônicas ordenam por `id` crescente).
  - `name`: nome exibível (padrão `"q{id}"`).
  - `label`: descrição textual opcional (pode ter múltiplas linhas separadas por `\n`).
  - `position`: coordenada 2D opcional `(f64, f64)` (metadado de layout; irrelevante para a semântica de execução).
  - `inner_machine`: sub-máquina opcional (apenas para Building Blocks, §8).
- **Estado inicial ($q_0$)**: no máximo um estado inicial. Pode estar ausente durante edição, mas é **obrigatório** para simular.
- **Estados finais ($F \subseteq Q$)**: conjunto (possivelmente vazio) de estados de aceitação.
- **Transições ($\delta$)**: conjunto de transições sem duplicatas exatas.
  - **Invariante de aridade:** toda transição pertencente à máquina deve definir exatamente $k$ operações (uma para cada fita $0 \dots k-1$). Adicionar uma transição com aridade diferente de $k$ deve retornar erro.
- **Alfabeto de fita ($\Gamma$)**: implícito — qualquer caractere escalar Unicode (`char`), mais o símbolo branco reservado `BLANK = '\u{25A1}'` (`□`).
- **Notas (`notes`)**: lista opcional de anotações livres `(text, x, y)` preservadas no formato de arquivo, sem efeito na simulação.

---

## 2. Semântica da Fita Bidirecional Infinita

Cada fita representa uma sequência de células **infinita em ambas as direções** (esquerda e direita), preenchida inicialmente com `BLANK` (`□`, `\u{25A1}`) fora da região escrita.

### 2.1 Inicialização
Dada uma string de entrada `input` para uma fita:
- Se `input` estiver vazia (`""`), a fita contém apenas `BLANK` e a cabeça aponta para a posição `0` (lendo `BLANK`).
- Se `input` for não-vazia (ex.: `"abb"`), os caracteres de `input` ocupam as posições consecutivas a partir de `0` e a cabeça inicia na posição `0` (sobre o primeiro caractere `'a'`).
- Em uma máquina de $k$ fitas, o simulador recebe um vetor de $k$ strings `[input_0, ..., input_{k-1}]`, inicializando cada fita independentemente.
  - Se o chamador fornecer apenas uma string única para conveniência, definir claramente se todas as fitas recebem `""` exceto a fita 0 (recomendado na CLI) ou se é erro de aridade quando $k > 1$.

### 2.2 Operações Primitivas
- **Leitura (`read`)**: retorna o `char` atualmente sob a cabeça (retorna `BLANK` para qualquer célula nunca escrita).
- **Escrita (`write(c)`)**: substitui o `char` sob a cabeça por `c`.
- **Movimento (`move_head(dir)`)**:
  - `Left` (`L`): desloca a cabeça 1 célula para a esquerda (sem limite inferior — posições negativas existem e leem `BLANK` até serem escritas).
  - `Right` (`R`): desloca a cabeça 1 célula para a direita (sem limite superior).
  - `Stay` (`S`): mantém a cabeça na mesma célula.

### 2.3 Extração de Saída (Modo Transdutor)
A saída de uma fita (`output()`) é definida como:
- A sequência de caracteres começando **na posição atual da cabeça** e avançando para a direita até encontrar o primeiro `BLANK` (exclusive).
- Se o símbolo sob a cabeça já for `BLANK`, a saída é a string vazia `""`.

### 2.4 Igualdade Semântica e Normalização
Duas fitas são **semanticamente iguais** se e somente se representam o mesmo conteúdo infinito e a mesma posição relativa da cabeça:
- Remover todos os `BLANK`s à esquerda e à direita do conteúdo não-branco.
- Se ambas as fitas contêm **apenas `BLANK`s**, elas são sempre iguais independentemente do deslocamento absoluto da cabeça.
- Caso contrário, são iguais se a fatia não-branca é idêntica **e** o deslocamento `head - start_of_non_blank` é idêntico.
- O `Hash` de uma fita deve ser consistente com esta igualdade (`a == b => hash(a) == hash(b)`).

---

## 3. Transições e Linguagem de Padrões

Uma transição liga `from: StateId` a `to: StateId` e contém:
- `operations`: vetor de comprimento $k$, onde `operations[i] = (read_i, write_i, direction_i)`.
- `is_block_transition: bool`: indica transição entre blocos (§8).
- `control_point: Option<(f64, f64)>`: metadado visual opcional.

### 3.1 Direções (`direction`)
Valores válidos:
- `L` (Left / Esquerda)
- `R` (Right / Direita)
- `S` (Stay / Parado)

Qualquer outra string é erro de validação.

### 3.2 Padrões de Leitura (`read`)
Ao interpretar uma especificação textual de leitura:
- `""` (string vazia) normaliza para `BLANK` (`□`).
- `"!"` normaliza para `"!□"` (negação do branco).
- Misturar negação (`!`) e atribuição de variável (`}`) na mesma regra (ex.: `!a}x`) é **erro de validação**.

Formas suportadas:

| Padrão | Sintaxe textual | Condição de casamento com `c = tape.read()` | Efeito colateral |
|---|---|---|---|
| **Exato** | 1 char (`a`, `0`, `□`) | `c == s` | Nenhum |
| **Wildcard** | `~` | Sempre casa (inclusive `□`) | Nenhum |
| **Negação** | `!x` (exatamente 1 char após `!`) | `c != x` | Nenhum |
| **Atribuição de variável** | `s1,s2,...}v` (cada `s_j` tem 1 char; `v` tem 1 char após `}`) | `c ∈ {s1, s2, ...}` | Vincula `vars[v] = c` nesta transição |

**Regras adicionais para atribuição de variável:**
- Um nome de variável já vinculado em `vars` não pode ser usado como literal à esquerda de `}` (deve retornar erro de validação/execução).
- O escopo de `vars` é **por ramo de computação** (armazenado dentro da configuração), de modo que ramos não-determinísticos e reinicializações nunca compartilhem variáveis mutáveis entre si.
- O motor deve suportar `~` tanto em 1 fita quanto em multi-fita. `!` e `}` são obrigatórios em 1 fita e podem ser suportados uniformemente também em multi-fita (com opção de validação estrita caso se deseje restringi-los a 1 fita).

### 3.3 Ações de Escrita (`write`)
Ao interpretar uma especificação textual de escrita:
- `""` (string vazia) normaliza para `BLANK` (`□`).
- Deve ter exatamente 1 caractere (qualquer comprimento diferente de 1 é erro).

Semântica ao aplicar escrita na fita $i$ (onde `c_old` foi o símbolo lido na fita $i$ neste passo):
1. Se `write == '~'` (*Keep*): mantém `c_old` intacto na célula.
2. Senão, se `write` é uma chave presente em `vars` (incluindo eventual variável vinculada no `read` deste mesmo passo): escreve `vars[write]`.
3. Senão: escreve o caractere literal `write`.

### 3.4 Formatação Canônica de Transição
- Transição normal de 1 fita: `{read} ; {write} , {dir}` (ex.: `a ; b , R`, `□ ; □ , S`).
- Transição normal de $k$ fitas: operações separadas por `" | "` (ex.: `a ; a , R | □ ; a , R | ~ ; ~ , S`).
- Transição de bloco: apenas os padrões de leitura (ex.: `a`, ou separados por `" | "`).

---

## 4. Semântica de Simulação

### 4.1 Configuração Instantânea
Uma configuração representa um nó na árvore de computação:
- `state: StateId`: estado atual.
- `tapes: Vec<Tape>`: snapshot independente das $k$ fitas (comprimento $k$).
- `vars: BTreeMap<char, char>`: variáveis vinculadas ao longo deste caminho.
- `parent: Option<ConfigId>`: referência à configuração predecessora (para reconstrução completa do trace até a raiz).
- `step_index: usize`: profundidade (número de transições executadas desde a configuração inicial).

### 4.2 Validação Pré-Simulação
Antes de iniciar qualquer simulação, validar:
1. A máquina possui `initial_state` definido; caso contrário, retornar erro `MissingInitialState`.
2. Todas as transições possuem aridade igual a `tape_count`.
3. Se `config.allow_transitions_from_final_state == false` (padrão), nenhum estado em `final_states` pode ter transições saindo dele; caso contrário, retornar erro `TransitionsFromFinalState`.
4. Se `config.allow_stay == false`, nenhuma transição pode usar direção `S` (ou avisar/rejeitar conforme o modo).
5. `inputs.len() == machine.tape_count`.

### 4.3 Casamento e Disparo de Transições (1 Passo)
Dada uma configuração `C` no estado `q`:
1. Coletar todas as transições `t` saindo de `q` que casam **simultaneamente em todas as $k$ fitas**:
   $$\forall i \in \{0, \dots, k-1\}:\; \text{matches}(C.\text{tapes}[i],\; t.\text{operations}[i].\text{read})$$
2. **Prioridade de negação (`!`):**
   - Se a máquina for tratada com prioridade de `else` para `!` (padrão para compatibilidade com transições determinísticas usando `!`):
     - Separar transições candidatas que casaram em dois grupos: **específicas** (nenhuma fita usa `!`) e **negadas** (alguma fita usa `!`).
     - Se houver pelo menos uma transição específica que casou, disparar apenas as específicas (as com `!` funcionam como *fallback/else*).
     - Se nenhuma específica casou, disparar as negadas que casaram.
3. Para cada transição `t` selecionada:
   - **Clonar** `C.tapes` e `C.vars` (nunca mutar as fitas da configuração pai nem compartilhar o mesmo buffer entre sucessores!).
   - Aplicar eventuais atribuições `}` nas cópias de `vars`.
   - Para cada fita $i \in \{0, \dots, k-1\}$: aplicar `write` e depois `move_head(direction)`.
   - Produzir **exatamente 1** nova configuração `C'` com `state = t.to`, `parent = Some(C)`, `step_index = C.step_index + 1`.
4. Se **nenhuma** transição casou, a configuração `C` **parou (halted)**.

### 4.4 Critérios de Aceitação (`SimulationConfig`)
As duas condições de aceitação são flags booleanas independentes, avaliadas por **OR lógico**:
- `accept_by_final_state: bool` (padrão: `true`):
  - A configuração é aceita se `C.state ∈ machine.final_states` (no nível raiz, se houver building blocks).
  - **Importante:** verificar já na configuração inicial (passo 0) — se $q_0 \in F$, a máquina aceita em 0 passos!
- `accept_by_halting: bool` (padrão: `false`):
  - A configuração é aceita quando entra em estado de parada (0 transições aplicáveis).
  - Se uma configuração pára e `accept_by_halting == false` (e não está em estado final aceito), ela é **rejeitada**.
- Se ambas as flags forem `false`, nenhuma configuração é aceita (toda computação que termina é rejeitada).

### 4.5 Invariante Fundamental de Consistência entre Modos
> **Regra obrigatória:** Para qualquer máquina (1-fita ou multi-fita, determinística ou não-determinística, com 1 ou milhares de estados/passos) que termine dentro dos limites de recursos:
> - **Step**, **Fast Run** e **Multiple Run** DEVEM produzir **exatamente o mesmo veredito** (`Accepted` / `Rejected`) e **as mesmas saídas de fita** (`outputs`).
> - Em uma máquina determinística de $k$ fitas, cada passo produz **no máximo 1** configuração sucessora (jamais $k$ cópias compartilhando memória).

---

## 5. Modos de Execução

### 5.1 Step-by-Step (Interativo)
- Mantém uma fronteira de configurações ativas (inicialmente `[C_0]`), cada uma com status: `Active`, `Accepted`, `Rejected`, `Frozen`.
- `step()`: avança 1 passo em todas as configurações `Active` (ignorando `Frozen`, `Accepted` e `Rejected`).
- Suporta `freeze(id)`, `thaw(id)`, `remove(id)`, `reset()` e `trace(id)` (sequência completa `[C_0, C_1, ..., C_n]`).

### 5.2 Fast Run (Busca Completa em Largura — BFS)
- Explora a árvore de configurações em **BFS** (nível por nível) a partir de `C_0`.
- Por que BFS (e não DFS): em uma NDTM, um ramo pode entrar em loop infinito enquanto outro ramo aceita em número finito de passos; BFS garante encontrar qualquer caminho de aceitação finito!
- Ao inspecionar uma configuração:
  - Se aceita por estado final $\rightarrow$ retorna `Accepted` com a configuração final, `outputs` (vetor de `tape.output()` para cada fita), contagem de passos e configurações geradas.
  - Senão, calcula sucessores com `step`:
    - Se parou (`Halted`): se `accept_by_halting == true`, retorna `Accepted`; senão descarta o ramo.
    - Caso contrário, enfileira sucessores.
- Se a fila esvaziar sem nenhuma aceitação $\rightarrow$ retorna `Rejected`.
- **Proteção contra loop infinito:** limites configuráveis `max_steps` e `max_configurations`. Ao atingir qualquer limite sem decidir, retorna `LimitExceeded { steps, configurations_generated }` (nunca trava nem consome memória infinita).
- *(Opcional: deduplicação de configurações já visitadas no BFS por `(state, tapes, vars)` pode ser oferecida via flag `deduplicate_visited: bool` para detectar ciclos triviais sem alterar a linguagem aceita.)*

### 5.3 Multiple Run & Transdutor (Batch)
- Recebe uma lista de casos de entrada (cada caso é um `Vec<String>` de tamanho $k$).
- Executa cada caso isoladamente via Fast Run (sem vazar estado ou variáveis de uma entrada para a próxima).
- Para cada caso retorna:
  - Resultado: `Accepted` | `Rejected` | `LimitExceeded`.
  - Se `Accepted`: saídas das $k$ fitas (`outputs: Vec<String>`, usando `tape.output()`).
  - Trace opcional (configuração final e cadeia de ancestrais).

---

## 6. Análise Estática

O core deve fornecer analisadores puros sobre `TuringMachine`:

1. **Detector de Não-Determinismo (`find_nondeterministic_states`)**:
   - Retorna todos os `StateId` que possuem pelo menos um par de transições distintas `(t1, t2)` saindo dele que podem casar com a **mesma tupla de $k$ símbolos**.
   - Duas regras de leitura `(r1, r2)` sobre uma mesma fita $i$ têm interseção não-vazia se:
     - `r1` ou `r2` é `Wildcard` (`~`); ou
     - ambas são `Not(_)` (há infinitos outros caracteres que satisfazem ambas); ou
     - uma é `Not(x)` e a outra aceita algum caractere diferente de `x`; ou
     - os conjuntos finitos aceitos por `r1` e `r2` (`Exact` / `Assign`) têm interseção não-vazia.
   - `(t1, t2)` são não-determinísticas se e somente se têm interseção não-vazia em **todas** as $k$ fitas simultaneamente.
   - *(Opcional: flag para ignorar sobreposições onde uma das transições usa `!` e a outra é específica, quando a semântica de prioridade `else` estiver ativa.)*
2. **Estados Inalcançáveis (`find_unreachable_states`)**:
   - Todos os estados sem caminho direcionado a partir de `initial_state` (DFS/BFS no grafo de transições).
3. **Estados Inúteis (`find_useless_states`)**:
   - Estados que não são alcançáveis a partir de `initial_state` **ou** não possuem caminho direcionado até nenhum estado em `final_states` (análise puramente estrutural do grafo).

---

## 7. Building Blocks (Máquinas Hierárquicas — P2)

Recurso opcional para composição modular de máquinas de 1 fita:

- Um estado pode embutir uma sub-máquina (`inner_machine: Some(TuringMachine)`). Se `inner_machine` for `None` ou não tiver estados, o estado comporta-se como estado comum.
- **Descida automática:** ao tentar dar um passo a partir de um estado que possui `inner_machine` com estados, a execução desce recursivamente para `inner_machine.initial_state` (erro se a sub-máquina não tiver estado inicial).
- **Subida automática (saída do bloco):** se nenhuma transição casar no estado atual dentro de uma sub-máquina, a execução sobe para o estado-bloco pai e tenta casar uma transição saindo dele (repetindo até o nível raiz). Só ocorre **Halt** se nenhuma transição casar em nenhum nível até a raiz.
- **Transição de bloco (`is_block_transition == true`):** ao disparar, lê o padrão especificado sem modificar a fita (`write = Keep`) e sem mover a cabeça (`direction = Stay`).
- **Aceitação:** estados finais internos de uma sub-máquina **não** aceitam a máquina global; apenas estados finais no nível raiz contam para `accept_by_final_state`.
- **Step by Block:** executa passos internos continuamente até retornar ao nível raiz (respeitando `max_steps`).
