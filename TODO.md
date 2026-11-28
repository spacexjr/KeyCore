# KeyCore — TODO

Lista de tarefas pendentes do projeto. Marque `[x]` quando concluído.

## UI

- [ ] **Reformar UI** — revisar e melhorar a interface gráfica (`keycore/src/bin/gui.rs`).
  - [x] Simplificar a aba de iluminação (efeitos, paleta, sliders).
  - [x] Preview do teclado mais legível (labels, estados visuais).
  - [x] Deixar Rapid Trigger e SnapKey (SOCD) intuitivos, sem termos técnicos.
  - [x] Revisar temas, espaçamento e responsividade das janelas (Material You 3).
  - [ ] Validar visualmente no hardware com o usuário.

## Protocolo / verificação

- [ ] Verificar escrita de SnapKey no hardware (sequência vendor já implementada, par de fábrica A↔D preservado).
- [ ] Decodificar entradas empacotadas da matriz do vendor além das comuns (combo, macro, Fn, MT, snap, recoil, MDS).
- [ ] Exercitar no hardware os caminhos de escrita ainda não testados (sempre com backup + `--apply`).
- [ ] Confirmar cores no hardware visualmente (leitura de volta já validada: verde/azul/magenta).

## Documentação

- [ ] Atualizar `keycore/protocol/reverse_engineering.md` com novos achados confirmados.
- [ ] Atualizar `keycore/protocol/packet_examples.md` com capturas reais.
- [ ] Revisar `keycore/README.md` após a reforma da UI.

## Infra

- [ ] Migrar backups antigos de `~/.config/monsgeek-linux-control/` para `~/.config/keycore/`.
- [ ] Garantir `cargo fmt --check`, `cargo check --all-targets`, `cargo test` e `cargo build --release --bins` após cada mudança.
