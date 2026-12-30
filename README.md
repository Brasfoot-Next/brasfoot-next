<p align="center">
  <img src="docs/images/logo.png" width="140" alt="NeoFoot" />
</p>

<h1 align="center">NeoFoot</h1>

<p align="center">
  <strong>A evolução moderna e de código aberto do clássico manager de futebol, no navegador e no PC.</strong>
</p>

<p align="center">
  <a href="https://neofoot.app">Site oficial</a> ·
  <a href="https://play.neofoot.app">Jogar agora no navegador</a> ·
  <a href="https://github.com/neofoot-app/neofoot/releases">Baixar para PC</a> ·
  <a href="https://github.com/neofoot-app/database">Banco de dados</a> ·
  <a href="https://discord.gg/Hf6BXCdGzK">Discord</a>
</p>

<p align="center">
  <img src="docs/images/rodada-ao-vivo.png" width="880" alt="Partida ao vivo no NeoFoot com campo 2D, posse de bola e placares da rodada" />
</p>

**NeoFoot** (anteriormente conhecido como *Brasfoot Next* / *Brasfoot 2027*) é um gerenciador de futebol gratuito e de código aberto escrito em **Rust**, criado como a evolução moderna do clássico Brasfoot 22-23. Ele mantém o ritmo direto e viciante de sempre, com rodadas rápidas, escalação na ponta do dedo e progressão ágil de temporadas, trazendo visual renovado, campo 2D ao vivo, modo multijogador online para até 8 amigos, gestão profunda de clube e patches abertos pelo GitHub.

> Projeto independente feito pela comunidade, sem vínculo com os autores do Brasfoot original.

---

## Por dentro do jogo

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/escalacao.png" alt="Tela de escalação com uniformes no gramado" />
      <br /><sub><strong>Escalação tática:</strong> uniformes no gramado, funções e táticas salvas</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/elenco.png" alt="Tela de elenco do clube" />
      <br /><sub><strong>Elenco completo:</strong> situação clínica, cartões, contratos e overall</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/estadio.png" alt="Tela do estádio e preços de ingressos" />
      <br /><sub><strong>Estádio e bilheteria:</strong> setores, ampliação, naming rights e ingressos</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/financas.png" alt="Painel financeiro e patrocínios" />
      <br /><sub><strong>Finanças e patrocínios:</strong> fluxo de caixa, projeções e investidores</sub>
    </td>
  </tr>
</table>

---

## Destaques

- **1.559 clubes, 44.380+ jogadores e 48 ligas:** todos os 27 campeonatos estaduais do Brasil, Série A até Série D (com 96 clubes), copas nacionais, Libertadores, Champions League no formato atual de 36 clubes, 224 seleções e Super Mundial de Clubes.
- **Partida ao vivo em campo 2D:** acompanhe os lances, notas dos jogadores, placar de ida e volta nos mata-matas, cobranças de pênalti escolhendo o batedor e todos os resultados da rodada ao mesmo tempo.
- **Modo online para até 8 técnicos:** crie salas públicas ou privadas no navegador ou no computador, negocie atletas direto com amigos, converse no chat ao vivo e avance temporadas juntos.
- **Gestão completa dentro e fora de campo:** categorias de base realistas (Sub-20 e peneiras), clubes satélite, comissão técnica, olheiros, janelas de transferências, empréstimos com opção de compra, patrocínios, torcida, estádio, Hall da Fama, Bola de Ouro e Jornal do NeoFoot.
- **Patches abertos pelo GitHub e Editor integrado:** o jogo sincroniza automaticamente o [banco oficial](https://github.com/neofoot-app/database) em TOML, CSV e PNG e empilha qualquer patch comunitário por cima. O **Editor** integrado permite editar times, ligas e elencos direto no desktop ou em [`play.neofoot.app/?editor`](https://play.neofoot.app/?editor).
- **Importa carreiras clássicas:** saves antigos do Brasfoot (`.s22`) são lidos diretamente e convertidos para o formato nativo do NeoFoot (`.bfn`).
- **Roda em qualquer lugar:** grátis no navegador em [play.neofoot.app](https://play.neofoot.app) ou nativo para Linux, Windows e macOS com atualização automática embutida.

---

## Como jogar ou baixar

- **Navegador (sem instalar nada):** abra [play.neofoot.app](https://play.neofoot.app). Suas carreiras ficam salvas em IndexedDB, com exportação e importação de backup `.bfn`.
- **Computador (Linux, Windows e macOS):** baixe o pacote pronto na página de [Releases](https://github.com/neofoot-app/neofoot/releases). O app desktop verifica novas versões automaticamente ao abrir e conta com a janela **Atualizações e versões** para atualizar ou voltar a qualquer versão anterior.

---

## Estrutura do código

| Pasta | Conteúdo |
|---|---|
| `crates/model` | Tipos de dados do jogo: jogador, clube, técnico, competição, calendário, partida |
| `crates/engine` | Motor de partida, táticas e réplica exata do RNG para validação diferencial |
| `crates/simulation` | Loop de simulação sem interface: rodadas, competições, IA, mercado, envelhecimento e evolução |
| `crates/systems` | Sistemas de gestão: premiações, economia, base, staff, torcida, estádios, satélites e jornal |
| `crates/persistence` | Formato de save nativo (`.bfn`) e importador de saves clássicos (`.s22`) |
| `crates/online` | Protocolo e sincronização do modo multijogador online |
| `crates/datapack` | Pacotes de dados (times, elencos, ligas, imagens), camadas de patches e CLI `neofoot-data` |
| `crates/i18n` | Tradução via [Fluent](https://projectfluent.org/) (`locales/pt-BR/`) |
| `crates/app` | Aplicativo desktop e web (`eframe`/`egui`), binário `neofoot` |
| `server/relay` | Relay WebSocket das salas online (Cloudflare Workers) |
| `tools/` | Ferramentas de apoio e geradores |
| `docs/` | Documentação técnica (saves, patches, motor, avisos e modo online) |

---

## Compilando localmente

Requer Rust estável (edição 2024):

```sh
cargo run -p neofoot            # abre o jogo no desktop
cargo test --workspace          # roda a suíte de testes
```

Versão web (WebAssembly) com o [Trunk](https://trunkrs.dev/):

```sh
rustup target add wasm32-unknown-unknown
trunk serve                     # http://localhost:8080
```

Os times, elencos e ligas são sincronizados pela tela **Patches** a partir do [banco oficial](https://github.com/neofoot-app/database).

---

## Lançando uma versão

1. Atualize `version` em `crates/app/Cargo.toml` (por exemplo `0.3.1`), rode `cargo build -p neofoot` e faça o commit. A mensagem do commit vira as notas da versão no GitHub, no jogo e no Discord.
2. Envie a `main` e a tag: `git push origin main && git tag v0.3.1 && git push origin v0.3.1`.

A [esteira de release](.github/workflows/release.yml) gera os binários para Linux, Windows, macOS e web, publica a Release e dispara o deploy web ([pages.yml](.github/workflows/pages.yml)).

---

## Documentação

- [`AGENTS.md`](AGENTS.md): arquitetura, regras de código e guia para contribuidores
- [`docs/patches.md`](docs/patches.md): formato dos pacotes de dados e como criar seu patch
- [`docs/online.md`](docs/online.md): funcionamento do modo multijogador e relay
- [`docs/save.md`](docs/save.md): formato `.bfn` e compatibilidade com `.s22`
- [`docs/avisos.md`](docs/avisos.md): avisos no jogo e feed `notices.json`
- [`docs/motor.md`](docs/motor.md): motor de partida e validação diferencial

---

## Licença

O código-fonte está sob a licença [GPL-3.0](LICENSE). Os dados do banco oficial têm licença própria em [neofoot-app/database](https://github.com/neofoot-app/database).

<sub>Palavras-chave: NeoFoot, Brasfoot 2027, Brasfoot Next, Brasfoot online, Brasfoot open source, manager de futebol grátis, jogo de técnico de futebol em Rust.</sub>
