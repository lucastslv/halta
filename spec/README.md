# Halta — Especificação Funcional (Clean-Room)

Este diretório contém a **especificação comportamental completa** do `halta`, um simulador e ferramental de Máquinas de Turing (1 fita e multi-fita) em **Rust** compatível com o formato de arquivo `.jff`.

> **Protocolo Clean-Room:** Esta especificação descreve exclusivamente requisitos funcionais, semântica matemática, formato de dados `.jff`, invariantes e casos de teste *black-box*. A implementação em Rust deve ser projetada e escrita de forma independente a partir destes documentos.

---

## Documentos da Especificação

1. **[turing-machine.md](turing-machine.md)** — Semântica formal e comportamental de Máquinas de Turing (1 fita e multi-fita), fitas bidirecionais infinitas, linguagem de padrões de transição, execução determinística e não-determinística, critérios de aceitação, modo transdutor, building blocks e análise estática.
2. **[jff-format.md](jff-format.md)** — Especificação completa de leitura e escrita do formato XML `.jff` (1 fita, multi-fita, building blocks, metadados de layout e compatibilidade com formato plano legado).
3. **[halta-format.md](halta-format.md)** e **[halta.schema.json](halta.schema.json)** — Especificação e JSON Schema do formato nativo `.halta` (JSON v1), incluindo configurações de simulação, suíte de testes embutidos, metadados do projeto e enquadramento do canvas.
4. **[test-suite.md](test-suite.md)** — Matriz de testes *black-box*, invariantes obrigatórios e referência às fixtures em [tests/fixtures/](../tests/fixtures/).

---

## Escopo e Prioridades

| Módulo / Funcionalidade | Prioridade | Descrição |
|---|---|---|
| Modelo de TM 1-fita e Multi-fita ($k \ge 1$) | **P0** | Estados, estado inicial, estados finais, transições de $k$ fitas, metadados opcionais de layout |
| Fita bidirecional infinita + saída de transdutor | **P0** | Símbolo branco `\u{25A1}` (`□`), expansão ilimitada esquerda/direita, extração de saída da cabeça até próximo branco |
| Motor de simulação unificado (DTM + NDTM) | **P0** | Passo único (`step`), execução completa (`run`), execução em lote (`run_batch`), histórico/trace completo |
| Critérios de aceitação configuráveis | **P0** | *Accept by Final State* e *Accept by Halting* (combináveis via OR), validação de saída de estados finais |
| Parser e serializer `.jff` (XML) | **P0** | Round-trip completo para 1-fita e multi-fita, defaults, formato plano legado |
| Padrões avançados de transição (`~`, `!c`, `a,b}x`) | **P1** | Wildcard em leitura/escrita, negação com prioridade, atribuição/escrita de variável por ramo |
| Análise estática | **P1** | Detecção de estados não-determinísticos, estados inalcançáveis, estados inúteis e validação pré-simulação |
| Building Blocks (máquinas hierárquicas) | **P2** | Sub-máquinas embutidas em estados, transições de bloco e execução passo-a-bloco |
| CLI de execução e lote | **P1** | Carregar `.jff`, executar 1 entrada ou tabela de entradas, imprimir resultado + saídas de fita + trace |

---

## Organização Sugerida do Projeto Rust

A implementação pode começar como um único crate (`src/`) ou Cargo workspace com separação limpa entre domínio, persistência e interface:

- **Domínio (`core` / `turing`)**: zero dependências de UI ou I/O. Tipos puros, simulador determinístico/não-determinístico, analisadores estáticos e `SimulationConfig` explícito (sem estado global).
- **Persistência (`jff` e `project`)**: leitura/escrita XML `.jff` (compatível com JFLAP) e formato nativo JSON `.halta` com preservação de metadados visuais, configuração de simulação, testes embutidos e câmera do canvas.
- **CLI (`bin`)**: interface de linha de comando para validar, rodar entradas únicas ou em lote e inspecionar traces.
