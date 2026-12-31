# Modo online

Carreira com vários técnicos humanos, cada um no seu computador ou navegador, jogando ao mesmo tempo. Inspiração: o Haxball, em que a sala mora no jogo de quem a criou e o servidor só junta as pessoas.

Estado: implementado na branch `feat/online`, testado de ponta a ponta com dois jogos pelo relay.

## Decisões

| Tema | Decisão |
|---|---|
| Ritmo | Sessão ao vivo: todos conectados ao mesmo tempo. |
| Infra | Um relay na Cloudflare (Worker + Durable Objects, plano grátis), que só repassa mensagens e mantém a lista de salas. Nada do jogo roda no servidor. |
| Save | O `.bfn` é do anfitrião, que salva. Cada participante guarda uma cópia que se atualiza sozinha. |
| Cópias | A cópia aparece só em Multijogador, em "Suas salas", e só abre a sala; "Continuar" e "Jogo salvo" não a mostram. Para jogar sozinho, "Duplicar como carreira solo" cria um save separado. |
| Entrada | Qualquer carreira vira sala; na tela inicial há um botão Multijogador para criar uma carreira nova já online. Quem entra escolhe um clube sem técnico humano e vira técnico dele. |
| Identidade | Sem conta: cada jogador tem uma chave aleatória guardada no PC ou no navegador, e um apelido. É a chave que devolve o clube a quem voltar. |
| Vagas | No máximo 8 técnicos humanos por sala. |
| Pronto | Cada um clica Pronto quando termina. Com todos prontos, os dias passam sozinhos até o próximo dia em que um humano joga ou tem uma decisão; aí todos precisam dar Pronto de novo. |
| Jogo ao vivo | O anfitrião dita o relógio. Substituição, cartão vermelho ou lesão de um humano pausa a rodada para todos, com limite (30 s por pausa, 3 pausas por time por jogo). No intervalo todos mexem e o jogo volta com todos prontos. |
| Queda de participante | A IA assume o clube (escalação automática, não bloqueia o Pronto, recusa propostas) até ele voltar. |
| Queda do anfitrião | A sala pausa. Um co-anfitrião (promovido pelo anfitrião) pode clicar "Assumir a sala" e a sessão segue. Quando o dono volta, recebe o estado mais novo. A sala é identificada pela carreira, não pelo computador. |
| Anfitrião | Só ele: opções do jogo e velocidade, salvar e encerrar a sala, forçar o avanço do dia (quem não deu Pronto fica com a IA no dia), expulsar e banir (pela chave, até a sala fechar), promover co-anfitriões. |
| Mercado entre humanos | O A pode fazer proposta por um jogador do B; o B aceita, recusa ou contrapõe. Com o B ausente, a proposta espera até o fim do dia e então é recusada. Trocas e empréstimos entre humanos ficam para depois. |
| Plataformas | Desktop e navegador na mesma sala. |
| Extras da primeira versão | Chat de texto (também durante o jogo ao vivo), código da sala e link de convite, lista pública de salas, senha opcional. |
| Entrega | Por etapas. Todas as telas funcionam no online: o que o participante muda é detectado e enviado. |

## Arquitetura: o anfitrião simula, os outros acompanham

Só o jogo do anfitrião simula. Os participantes recebem o mundo dele e, depois, só **o que mudou** (`crates/online/src/sync.rs`):

- O `World` é visto como arenas (jogadores, clubes, técnicos, estádios, partidas, competições, fases, países, ligas estaduais) e partes (`game`, `job_market`, `mods`). Cada entidade tem um hash (FNV-1a do seu CBOR); a mudança de uma entidade vai inteira. Nas partes, a mudança vai por valor (`Set`, `Extend`, `Insert`, `Remove` num caminho dentro do valor), para um dia não reenviar o mercado todo.
- O anfitrião guarda um `Snapshot` (hashes e valores do que todos já têm). `flush` compara o mundo com ele, manda a diferença numerada (`version`) e atualiza o snapshot.
- O participante mexe no próprio mundo pelas telas de sempre: nenhuma tela precisou virar "comando". Um instante depois do último clique (`SETTLE`, 0,4 s), o app compara o mundo com o snapshot e manda a diferença ao anfitrião, com a base (hash ou valor antigo) de cada coisa.
- **Concorrência otimista:** o anfitrião aplica a mudança só se a base ainda for a dele. Se alguém mexeu antes, recusa o conjunto inteiro e devolve os valores atuais (`Conflict { restore }`); o participante vê "Ação desfeita".
- Mudanças do anfitrião que chegam enquanto o participante tem edições pendentes são aplicadas por baixo delas (`rebase`), sem perder o que ele fez.
- Um participante fora de passo (versão pulada, aplicação que falha) diz olá de novo e recebe o mundo inteiro, ou só "está igual" se o hash da cópia dele bate.

Por isso não importa se a matemática do wasm difere da do desktop no último bit, nem o `Runtime`: quem não simula não precisa chegar ao mesmo resultado, só recebe o resultado.

### Pronto e os dias

No Planejamento cada um escala, negocia e clica Pronto (`Ready` só vai depois que as últimas mudanças dele foram aceitas). Com todos prontos, ou com o "Avançar sem esperar" do anfitrião, o anfitrião passa os dias (`Simulating`) até algo pedir um humano: jogo de clube humano, fim de temporada, pré-temporada, proposta, janela do jogo. Clubes de quem não escalou jogam com a escalação deixada ou a da IA. A cada dia o anfitrião faz pelos clubes dos participantes o que a tela faria (checagem de contratos) e recusa as propostas dos mods pelos elencos deles (essas só o jogo do anfitrião guarda).

### Jogo ao vivo

O anfitrião roda a rodada na tela dele e manda um `RoundFrame` por minuto: a `LiveRound` (CBOR) e a diferença das partidas, clubes e jogadores do dia. O participante mostra a rodada a partir disso, sem simular. Uma substituição de um participante pausa a rodada para todos (`RoundMove::Pause`), por até 30 s e 3 vezes por time por jogo; as trocas vão como `RoundMove::Swap` e o fim como `Done`. No intervalo todos mexem.

### Liga Semanal (horários fixos)

Nas salas com horários fixos (`RoomRules::is_scheduled_daily`), Pronto quer dizer "time escalado, na fila":

- A rodada só roda no horário (`RoundAlarm` do servidor), nunca antes, mesmo com todos prontos (`RoomState::advances_when_ready`).
- Se ninguém escalou, o horário passa sem rodada e sem contar AFK (`RoomState::plays_on_time`). Se alguém escalou, a rodada roda para todos, e quem não escalou joga com o assistente.
- A agenda (`crates/online/src/schedule.rs`) é refeita a cada horário: conta as rodadas que faltam, com as fases da copa ainda não sorteadas, e escolhe o maior intervalo entre 10h e 23h que termina a temporada até domingo. Horário pulado só aproxima os próximos. Se a semana acabar com rodadas faltando, o servidor joga o resto em seguida e fecha o pódio; liga que ninguém jogou fecha sem pódio.
- Quem escala e fecha o jogo continua na fila (`Host::left` mantém o `ready`).

O save dessas salas mora no servidor (SQLite do Durable Object). Quem entra de outro aparelho com a mesma conta recebe a carreira inteira e o clube de volta.

## Rede

### Relay (`server/relay`)

TypeScript, Worker com dois Durable Objects. Não entende o jogo: lê só o envelope das mensagens.

- `Lobby` (um só): a lista pública de salas (nome, clube e técnico do anfitrião, vagas, se tem senha, versão do app). Cada sala pública se anuncia e some quando a sala fecha.
- `Room` (um por sala): WebSocket de cada participante, quem é o anfitrião, repasse das mensagens, senha (hash), banidos. Guarda só o que vive enquanto a sala está aberta; o save nunca fica no servidor.
- Código da sala: 6 letras sem ambiguidade (sem `0/O`, `1/I/L`). Link de convite: `https://play.neofoot.app/?sala=CODIGO`; no desktop, o mesmo código digitado.
- Limites contra abuso: tamanho de mensagem (o instantâneo vai em pedaços), mensagens por segundo, 8 técnicos e alguns espectadores por sala.

Vai para o ar no workflow de release, com um token da Cloudflare nos segredos do GitHub. Na fase de testes, `wrangler deploy` à mão.

### Mensagens

Binárias, CBOR comprimido com zstd, em pedaços de 512 KB (`wire.rs`). O relay prefixa o número de quem mandou nas mensagens que vão ao anfitrião, e o anfitrião prefixa o destino (0 é todos). Mensagens de controle do relay (`welcome`, `host`, `join`, `leave`, `kicked`) são JSON.

### Cliente (`crates/online` + `app`)

- `crates/online`: sincronização, protocolo e sessões (`Host`, `Player`), sem egui e sem rede, com testes de anfitrião e participantes convergindo.
- `app/src/online`: conexão (`ewebsock`, com TLS no desktop), identidade, e a cola com a tela da carreira (`frame`, chamado todo quadro).
- Endereço do relay: `BF_RELAY` ao rodar (desktop) ou `BF_RELAY_URL` na compilação.
- Teste de ponta a ponta sem telas: `BF_RELAY=<url> cargo run --release -p neofoot --example online_smoke <cópia de um .bfn> [paradas]`.
- Versão: a sala só aceita a mesma versão do app que o anfitrião. O site está sempre na última; o desktop se atualiza pelo atualizador.

## Save

- O `.bfn` ganha um bloco `online` (com `#[serde(default)]`): id da carreira (UUID), código da sala, chave do anfitrião, co-anfitriões, e o mapa chave do jogador para técnico (com o apelido).
- O anfitrião salva quando os dias param. Cada participante salva a cópia dele no mesmo momento, marcada como online. Ao salvar uma carreira online, a numeração do save é feita numa cópia do mundo, para não virar mudança a sincronizar.
- "Duplicar como carreira solo" copia o save sem o bloco `online` e com um id novo.

## Riscos conhecidos

- **Tamanho das mudanças.** Uma semana de simulação muda milhares de jogadores; a diferença vai comprimida e em pedaços, mas uma conexão lenta sente.
- **O app supõe um humano só** em alguns lugares (`human_coaches.first()`): premiações e resumo da temporada ainda usam o primeiro técnico humano.
- **Coisas que só o jogo do anfitrião guarda** (estado em memória dos mods): por isso as propostas dos mods pelos elencos dos participantes são recusadas.

## Etapas

1. Sincronização por diferença, protocolo e sessões (`crates/online`). Feito.
2. Relay (`server/relay`) no ar. Feito; falta o deploy pelo workflow de release.
3. Telas: Multijogador, sala, Pronto, chat, jogo ao vivo, "Jogar sozinho". Feito.
4. Mercado entre humanos (proposta por jogador de outro participante, que o dono responde).
