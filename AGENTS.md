# AGENTS.md

Guia para quem mexe no código do NeoFoot, gente ou agente de IA. Leia inteiro antes da primeira mudança.

## O projeto

O NeoFoot é a evolução em Rust do clássico Brasfoot 22-23 com os mods da comunidade, com visual moderno, rodando no desktop (Linux, Windows, macOS) e no navegador (WebAssembly). É jogado por gente de verdade, que baixa as releases e joga no site: um bug que corrompe um save ou trava o jogo é o pior tipo de bug que existe aqui.

### O original é a base, não uma jaula

- **Sistemas que existem no original são portados com fidelidade**: motor de partida, calendário, competições, mercado, evolução dos jogadores, as regras e as constantes. A referência é o código decompilado do jogo e dos mods (fora deste repositório). Na dúvida sobre como algo funciona, o original manda.
- **Features novas são bem-vindas.** O jogo não precisa se limitar ao que o Brasfoot fazia: telas novas, sistemas novos, avisos, atalhos, qualidade de vida, tudo pode.
- **Corrigir ou mudar uma regra do original é permitido** quando o comportamento original é ruim para o jogador (um beco sem saída, um bug que estraga a carreira). Faça de propósito, nunca por acidente:
  - comente no código com `Not in the original:` (ou `Not the original's ...`) dizendo o que o original fazia e por quê mudou;
  - prefira mudanças que não alterem a sequência de números aleatórios da simulação, para os testes diferenciais continuarem válidos;
  - se a mudança precisa mudar um teste diferencial, ajuste o teste explicitamente (por exemplo, configurando a opção antiga nele) e explique no commit.
- Todo port cita a origem num comentário curto no topo do módulo ou da função: `// Port of best/ag.a(ah, int)`.

## Estrutura

| Crate | O que tem | Depende de |
|---|---|---|
| `crates/model` | Tipos de dados do jogo (jogador, clube, técnico, competição, calendário, partida) e a réplica do RNG do Java. Dados puros com helpers pequenos, serializáveis com serde. | nada |
| `crates/persistence` | Save nativo `.bfn` (JSON compactado com zstd, versionado, com migrações) e o importador dos saves originais `.s22` (port do Kryo). | model |
| `crates/engine` | Motor de partida (port de `c/b` com o mod de táticas), mensagens. | model, persistence |
| `crates/simulation` | O jogo sem interface: dias, rodadas, competições, IA, mercado, evolução, decisões do humano (`human/`). | model, engine, persistence |
| `crates/systems` | Sistemas dos mods: premiações, economia, janelas, empréstimos, base, staff, torcida, estádios, Super Mundial, etc. | model, engine, simulation, persistence, i18n |
| `crates/datapack` | Pacotes de dados (times, ligas, imagens), patches e a ferramenta `neofoot-data`. | model, persistence, simulation |
| `crates/i18n` | Tradutor (Fluent) e rótulos. | model |
| `crates/app` | O app eframe/egui 0.37, binário `neofoot`, desktop e web. | todos |
| `tools/` | Ferramentas de apoio (exportador Java, geradores de código, inventário). | |
| `locales/pt-BR/*.ftl` | Todo o texto que o jogador vê. | |
| `docs/` | `save.md`, `patches.md`, `motor.md`, `avisos.md`. | |

A direção das dependências é fixa: nada abaixo do `app` conhece egui, e `model` não conhece ninguém.

## Comandos

```sh
cargo run -p neofoot                             # o jogo
cargo build --workspace                          # tem que ficar verde
cargo test -p <crate> --lib <filtro>             # testes de um módulo
cargo test -p <crate> --test <arquivo>           # um arquivo de crates/<crate>/tests
cargo check -p neofoot --target wasm32-unknown-unknown        # o build web compila?
trunk serve                                      # versão web em http://localhost:8080
```

**Rode só os testes do que você mexeu.** A suíte inteira (`cargo test --workspace`) é lenta: deixe para mudanças grandes ou para antes de um release. Os nomes dos pacotes estão nos `Cargo.toml` (`neofoot`, `neofoot-simulation`, `neofoot-systems`, ...).

Os testes diferenciais (`crates/*/tests/differential.rs`, `new_game.rs`, `kryo_differential.rs`) comparam com saídas do jogo original geradas pelas ferramentas Java em `crates/*/tests/fixtures/`, que não ficam no git. Sem as fixtures, esses testes não rodam na sua máquina; os demais rodam.

### Variáveis de desenvolvimento do app

| Variável | Efeito |
|---|---|
| `BF_SCREEN=saved\|new\|patches\|editor\|support\|updates` | Abre direto numa tela. |
| `BF_OPEN=<arquivo .bfn ou .s22>` | Abre uma carreira. Use uma **cópia** do save: o jogo pode salvar por cima. |
| `BF_TAB=<nome>` | Com `BF_OPEN`, abre uma janela (`newspaper`, `contract`, `market-0`, `finances-0`, ... ver `crates/app/src/lib.rs`). |
| `BF_SCREENSHOT=<png>` + `BF_SCREENSHOT_FRAME=<n>` | Salva um print no quadro `n` e fecha. Junto com `BF_FPS=1`, que força redesenhar todo quadro. |
| `BF_ZOOM=<fator>` | Zoom fixo. |
| `BF_WINDOW=<largura>x<altura>` | Tamanho da janela ao abrir. |
| `BF_LAYOUT=classic\|modern` | Começa nesse layout, sem ler a escolha do jogador. |
| `BF_NO_FEED=1` | Não lê o feed de avisos nem procura versão nova do banco oficial. |
| `BF_VERSION=<x.y.z>` | Finge outra versão (para testar o atualizador). |
| `BF_RELAY=<url>` | Servidor das salas online (no build, `BF_RELAY_URL`). |
| `BF_HOST_ROOM=<nome>` | Com `BF_OPEN`, abre a carreira como sala sem cliques e escreve `BF_ROOM=<código>` na saída. |
| `BF_ROOM=<código>` + `BF_NAME=<nome>` | Entra na sala sem cliques. Use outro `XDG_DATA_HOME` por jogo (é ele que guarda a identidade). |
| `BF_ONLINE_TAKE=1`, `BF_ONLINE_LINEUP=1`, `BF_ONLINE_CHAT=<texto>`, `BF_ONLINE_OFFER=<valor>` | Na sala: assume um clube livre, escala o time e entra na fila, manda uma mensagem, faz uma proposta pelo melhor jogador do anfitrião. |

## Regras do código

### Idioma

- **Código em inglês**: identificadores, módulos, arquivos, comentários, mensagens de log, nomes de teste.
- **Texto do jogador em português, sempre no catálogo.** Toda string que aparece na tela (rótulo, botão, coluna, mensagem, notícia, narração, aviso) é uma chave em `locales/pt-BR/*.ftl`, buscada com `brasfoot_i18n::Translator`. Nunca um literal em português no código.
  - Chaves em inglês kebab-case com prefixo da área: `squad-column-strength`, `news-transfer-signed`, `notice-discord-title`.
  - Para texto vindo do original, o valor é o texto exato do jogo ou do mod.
  - Use argumentos e plurais do Fluent em vez de concatenar strings.
  - Um arquivo `.ftl` novo precisa entrar na lista `CATALOGS` em `crates/i18n/src/lib.rs`.
- **Só o `app` formata texto.** `model`, `engine`, `simulation` e `systems` devolvem dados estruturados (enums de eventos com ids e números), e o app transforma em texto. Números, dinheiro e datas são formatados num lugar só (`crates/app/src/format.rs`).
- Nomes de jogadores, clubes, estádios e países vindos dos dados do jogo são dados, não texto de catálogo.

### Rust

- **Edição 2024, Rust estável.** Sem `nightly`, sem `unsafe`.
- **Erros:** funções que podem falhar por causa de dados de fora (save, patch, rede, arquivo) devolvem `Result` e usam `?`. Nada de `unwrap()` nesses caminhos. `expect("motivo")` só para invariantes que, se quebrarem, são bug do próprio código.
- **Nunca falhar em silêncio com save.** Erro ao salvar ou carregar aparece para o jogador (toast, mensagem), nunca só no log.
- **Saves antigos continuam abrindo.** Campo novo em tipo salvo leva `#[serde(default)]`. Mudança de formato que não se resolve com default ganha uma migração em `crates/persistence/src/migrations.rs` (subindo `FORMAT_VERSION`) e um teste em `crates/persistence/tests/migrations.rs`.
- **Determinismo:** toda aleatoriedade da simulação passa pelo `RandomSource` / `JavaRandom` do `model`, na mesma ordem do original. Nunca `rand`, nunca hora do sistema na lógica do jogo, nunca a ordem de iteração de `HashMap`/`HashSet` decidindo resultado (use `Vec` ou `BTreeMap`).
- **Ids, não referências.** O mundo é um conjunto de arenas (`World::players`, `clubs`, ...) indexadas por ids newtype (`PlayerId`, `ClubId`). Guarde ids, não ponteiros; para iterar enquanto muda o mundo, clone a lista de ids, não as estruturas.
- **Tipos que dizem o que são:** em código novo, prefira enums e newtypes a inteiros mágicos e `bool` soltos. Em port, manter os números do original é ok, com comentário dizendo o que significam.
- **Estado transitório** (o que o original não salva) fica em `brasfoot_model::runtime::Runtime`, não no `World`.
- **Funções pequenas e com nome claro**; sem nomes ofuscados do Java no código Rust. O nome legível de cada símbolo do original fica no comentário de origem.
- **Comentários explicam o porquê** e as regras estranhas do original, não repetem o que o código diz.
- **Clippy:** não introduza warnings novos (`cargo clippy -p <crate>`). Um `#[allow(...)]` precisa de um motivo ao lado.
- **Formatação:** o projeto **não** usa `rustfmt` no workspace (linhas longas são o estilo da casa). Siga o estilo do arquivo e **não rode `cargo fmt`** no repositório: geraria milhares de linhas de diff.
- **Dependências novas:** só com motivo, e precisam compilar para `wasm32-unknown-unknown` se o `app` usar.

### Desktop e web

- Tudo no `app` tem que funcionar nas duas plataformas. Código só de uma fica atrás de `#[cfg(target_arch = "wasm32")]` / `#[cfg(not(target_arch = "wasm32"))]`.
- No web não há threads nem sistema de arquivos: saves ficam no IndexedDB (`web_saves.rs`), rede vai por `ehttp`, tempo por `web_time` (não `std::time::Instant`).
- Depois de mexer no `app`, rode o `cargo check` para wasm acima.

### egui

- O app só redesenha quando precisa: animação pede `request_repaint()`, espera pede `request_repaint_after(...)`. Nada de trabalho pesado por quadro: calcule uma vez e guarde no estado da tela.
- Cuidado com tamanho que se realimenta: um conteúdo cuja largura vem de `available_width()` dentro de algo que cresce com o conteúdo faz a janela crescer sem parar. Em diálogos, derive as larguras do tamanho fixo do diálogo.
- Use os componentes que já existem (`screens/controls.rs`, `screens/widgets.rs`, `screens/menu.rs`, `theme.rs`, `motion.rs`) para o visual ficar igual no app todo. Ícones são da fonte Phosphor (`glyphs.rs`).
- Avisos para o jogador: `notices::push(...)` (toasts, de qualquer thread). Para anunciar sem release, edite o `notices.json` da `main` (formato em `docs/avisos.md`).

### Testes

- **Dados fictícios.** Testes, fixtures e exemplos usam clubes, jogadores e técnicos inventados, nunca carreiras de jogadores reais.
- Teste unitário no próprio módulo (`#[cfg(test)] mod tests`), com nome em inglês que diga o comportamento: `an_overpaid_player_signs_for_the_limit_he_asks`.
- Bug corrigido ganha teste que falharia sem a correção.
- Mudança de tela: confira com um print (`BF_SCREENSHOT`) antes de dar por pronto.

## Git e releases

- `main` é a branch de desenvolvimento. O site (GitHub Pages) só muda num release: o workflow `pages.yml` roda depois que o `release.yml` de uma tag termina com sucesso e publica o commit da tag. Push na `main` não muda o que o jogador vê, a não ser o `notices.json` (o feed de avisos é lido direto da `main`).
- Mensagens de commit curtas e diretas. Não adicione linhas `Co-Authored-By` nem "Generated with" de ferramentas de IA.
- Nunca commite saves de jogadores, segredos ou arquivos de `dados/`.

### Como lançar uma versão

1. Suba `version` em `crates/app/Cargo.toml` e rode `cargo build -p neofoot` (atualiza o `Cargo.lock`).
2. Faça o commit do release. **A mensagem desse commit vira a nota da versão**: aparece no GitHub, na janela "Atualizações e versões" do jogo e no anúncio do Discord. Por isso ela é **em português**, escrita para o jogador:
   - título: `vX.Y.Z: resumo do que mudou`;
   - itens curtos dizendo o que o jogador vai notar (o que mudou, onde fica, o que foi corrigido), sem jargão de código e sem nomes de classes do Java.
3. `git push origin main`.
4. `git tag vX.Y.Z && git push origin vX.Y.Z`. O `release.yml` compila tudo e publica a Release (a tag tem que bater com a versão do `Cargo.toml`); quando ele termina, o `pages.yml` publica a mesma versão no site.
5. Acompanhe com `gh run list` até os dois workflows terminarem (o do site começa só depois do release).

Exemplo de nota:

```
v0.2.36: aviso de contrato e jornal novo

- Contratos: o jogo avisa quando um contrato está a menos de 1 mês do fim, com mensagem e aviso na tela.
- Renovação: oferecer o salário que o jogador pediu agora fecha o contrato, mesmo no teto salarial.
- Jornal: visual novo, contador de notícias não lidas por seção e botão "Marcar tudo como lido".
```
