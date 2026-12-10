# Especificação da Suíte de Testes (Black-Box)

Este documento define os casos de teste obrigatórios para validar a implementação do `reflap` contra a especificação em [turing-machine.md](turing-machine.md) e [jff-format.md](jff-format.md).

As fixtures `.jff` referenciadas abaixo estão em [tests/fixtures/](../tests/fixtures/).

---

## 1. Testes Unitários de Fita (`Tape`)

1. **Inicialização vazia:** `Tape::new("")` lê `BLANK` (`□`), `output()` retorna `""`.
2. **Inicialização com texto:** `Tape::new("abc")` lê `'a'`, `output()` retorna `"abc"`.
3. **Expansão à esquerda (posições negativas):** iniciar em `"a"`, mover `L` 3 vezes, escrever `'z'`, mover `R` 3 vezes $\rightarrow$ lê `'a'`; mover `L` 3 vezes $\rightarrow$ lê `'z'`; `output()` retorna `"z"` (pois há `BLANK` entre `'z'` e `'a'`).
4. **Expansão à direita:** mover `R` além do fim escreve/lê `BLANK` corretamente.
5. **Stay (`S`):** mantém posição da cabeça inalterada.
6. **`output()` com branco no meio:** fita `"ab□cd"` com cabeça em `'a'` $\rightarrow$ `output() == "ab"`; cabeça em `□` $\rightarrow$ `output() == ""`; cabeça em `'c'` $\rightarrow$ `output() == "cd"`.
7. **Igualdade e Hash normalizados:**
   - Fita `"□□a□"` com cabeça em `'a'` == fita `"a"` com cabeça em `'a'`.
   - Fita `"□□□"` com cabeça em `2` == fita `"□"` com cabeça em `0` (ambas totalmente brancas).
   - Fita `"ab"` com cabeça em `'a'` != fita `"ab"` com cabeça em `'b'`.

---

## 2. Testes com Fixtures `.jff` (Simulação + Parser)

### 2.1 `tm_1tape_anbn.jff` — 1 Fita Determinística ($L = \{a^n b^n \mid n \ge 1\}$)
- `["ab"]` $\rightarrow$ `Accepted`
- `["aabb"]` $\rightarrow$ `Accepted`
- `["aaabbb"]` $\rightarrow$ `Accepted`
- `[""]` $\rightarrow$ `Rejected`
- `["a"]` $\rightarrow$ `Rejected`
- `["b"]` $\rightarrow$ `Rejected`
- `["aab"]` $\rightarrow$ `Rejected`
- `["abb"]` $\rightarrow$ `Rejected`
- `["abab"]` $\rightarrow$ `Rejected`
- Verificar que `Step` e `Fast Run` concordam em 100% dos casos e que o `trace` tem todos os passos desde `q0` até `q4`.

### 2.2 `tm_2tape_copy.jff` — 2 Fitas Determinística (Cópia + Transdutor, múltiplos estados/passos)
Copia uma string binária `{0, 1}*` da fita 1 para a fita 2 e rebobina a cabeça da fita 2 para o início antes de aceitar (executa $2|w| + 3$ passos, atravessando múltiplos estados).
- `["", ""]` $\rightarrow$ `Accepted`, `outputs == ["", ""]`
- `["1", ""]` $\rightarrow$ `Accepted`, `outputs == ["", "1"]`
- `["10110", ""]` $\rightarrow$ `Accepted`, `outputs == ["", "10110"]`
- `["01010101", ""]` $\rightarrow$ `Accepted`, `outputs == ["", "01010101"]`
- `["10a", ""]` $\rightarrow$ `Rejected` (símbolo `'a'` sem transição)
- **Invariante crítico de regressão multi-fita:**
  - `Step`, `Fast Run` e `Multiple Run` DEVEM produzir exatamente o mesmo resultado e exatamente as mesmas saídas `outputs`!
  - A cada passo no modo `Step`, a fronteira de configurações ativas DEVE ter tamanho **1** (nunca `2` nem crescimento exponencial $2^n$).
  - O total de configurações geradas no `Fast Run` para `"10110"` (tamanho 5) deve ser linear no número de passos ($\le 20$), jamais exponencial.

### 2.3 `tm_3tape_add.jff` — 3 Fitas Determinística (Soma unária com `~` e `S`)
Soma dois números unários (`1^m` na fita 1, `1^n` na fita 2) escrevendo `1^(m+n)` na fita 3, rebobinando a fita 3 para o início (usa wildcard `~` e direção `S`).
- `["11", "111", ""]` $\rightarrow$ `Accepted`, `outputs[2] == "11111"`
- `["", "11", ""]` $\rightarrow$ `Accepted`, `outputs[2] == "11"`
- `["111", "", ""]` $\rightarrow$ `Accepted`, `outputs[2] == "111"`
- `["", "", ""]` $\rightarrow$ `Accepted`, `outputs[2] == ""`
- Verificar igualdade entre `Step`, `Fast Run` e `Multiple Run`, e crescimento linear de configurações.

### 2.4 `tm_1tape_ndtm.jff` — 1 Fita Não-Determinística
Aceita strings sobre `{a, b}*` que contenham `"bb"` usando escolha não-determinística (além de um ramo que entra em ciclo no início para validar que o BFS encontra a aceitação mesmo havendo ramo divergente!).
- `["bb"]` $\rightarrow$ `Accepted`
- `["abba"]` $\rightarrow$ `Accepted`
- `["aaabb"]` $\rightarrow$ `Accepted`
- `["aba"]` $\rightarrow$ `Rejected` (ou `LimitExceeded` se houver loop infinito no ramo não-aceitante — sem ciclo infinito, `Rejected`)
- Verificar que `find_nondeterministic_states` identifica o estado de ramificação.
- Verificar que `trace` do caminho aceito reconstrói uma sequência válida de transições desde `q0` até o estado final.

### 2.5 `tm_1tape_patterns.jff` — Padrões Avançados (`~`, `!`, `a,b}x`)
Duas fases na máquina:
- Lê o primeiro caractere `{a, b}` capturando-o em variável `a,b}x`, avança ignorando símbolos via `!□` (com prioridade menor que o caso específico `□`), e ao final escreve o caractere salvo `x` na célula branca final e aceita.
- `["a12"]` $\rightarrow$ `Accepted`, fita contém `"a12a"` (se rebobinar até o início, `output == "a12a"`).
- `["b9"]` $\rightarrow$ `Accepted`, `output == "b9b"`.
- `["c1"]` $\rightarrow$ `Rejected` (não casa com `a,b}x`).
- Testar especificamente prioridade: no estado com transições `□ ; x , L` e `!□ ; ~ , R`, ao ler `□` deve disparar `□ ; x , L` (e **não** `!□`).

### 2.6 `tm_legacy_flat.jff` — Formato `.jff` Legado (sem tag `<automaton>`)
Máquina simples de 1 fita com `<state>` e `<transition>` diretamente sob `<structure>`.
- Deve carregar sem erro.
- `["a"]` $\rightarrow$ `Accepted`; `["b"]` $\rightarrow$ `Rejected`.
- Ao serializar e reler (round-trip), preserva comportamento, estados, transições e metadados.

---

## 3. Testes de Critérios de Aceitação e Limites

1. **Estado inicial já é final ($q_0 \in F$):** aceita em 0 passos com `accept_by_final_state = true`.
2. **Accept by Halting (`accept_by_final_state = false, accept_by_halting = true`):**
   - Máquina sem estados finais que para após 3 passos $\rightarrow$ `Accepted`.
   - Máquina em loop infinito $\rightarrow$ `LimitExceeded`.
3. **Ambos desligados (`false, false`):** máquina que para $\rightarrow$ `Rejected`.
4. **Transição saindo de estado final:**
   - Com `allow_transitions_from_final_state = false` $\rightarrow$ retorna erro de validação antes de simular.
   - Com `allow_transitions_from_final_state = true` $\rightarrow$ permite simular.
5. **Proteção contra loop infinito:**
   - Máquina `q0 --(□ ; □ , R)--> q0` com `max_steps = 100` $\rightarrow$ retorna `LimitExceeded` em tempo imediato ($\le 100$ passos).

---

## 4. Testes de Parser / Serializer `.jff` (Round-Trip e Erros)

1. **Round-trip:** para cada fixture em `tests/fixtures/*.jff`, `parse(serialize(parse(xml)))` deve ser semanticamente equivalente ao primeiro `parse(xml)` (mesmos estados, nomes, posições, labels, notas, control points e transições).
2. **Brancos no XML:** `<read/>` e `<read></read>` leem `BLANK`; serializar `BLANK` emite elemento vazio (não `'□'`).
3. **Defaults:** transição omitindo `<move>` assume `R`; omitindo `<read>` ou `<write>` assume `BLANK`.
4. **Erros esperados:**
   - ID de estado duplicado
   - `<from>` ou `<to>` apontando para estado inexistente
   - Atributo `tape="0"` ou `tape="4"` em máquina de 3 fitas
   - `<move>X</move>` (direção inválida)
   - `<read>!a}x</read>` (mistura de `!` e `}`)
   - `<type>fa</type>` (tipo não-TM retorna `UnsupportedStructureType`)
