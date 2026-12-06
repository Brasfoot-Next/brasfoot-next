# Modo online

Carreira com vários técnicos humanos, cada um no seu computador ou navegador, jogando ao mesmo tempo. Inspiração: o Haxball, em que a sala mora no jogo de quem a criou e o servidor só junta as pessoas.

Estado: desenho fechado, implementação na branch `feat/online`.

## Decisões

| Tema | Decisão |
|---|---|
| Ritmo | Sessão ao vivo: todos conectados ao mesmo tempo. |
| Infra | Um relay na Cloudflare (Worker + Durable Objects, plano grátis), que só repassa mensagens e mantém a lista de salas. Nada do jogo roda no servidor. |
| Save | O `.bfn` é do anfitrião, que salva. Cada participante guarda uma cópia que se atualiza sozinha. |
| Cópias | A cópia aparece em "Jogo salvo" marcada como online e só abre a sala. Para jogar sozinho, "Duplicar como carreira solo" cria um save separado. |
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
| Entrega | Por etapas. No online, as telas que ainda não usam comandos abrem só para consulta, com aviso. O solo passa a usar os mesmos comandos. |

## Arquitetura: lockstep com o anfitrião ordenando

A simulação é determinística (o `JavaRandom` replicado). Então todos rodam o mesmo mundo e só trafegam **decisões**, nunca o estado:

1. Cada ação de jogador vira um `Command` (escalação, substituição, proposta, renovação, Pronto, ...).
2. O participante manda o comando ao anfitrião. O anfitrião valida (o comando é do clube de quem mandou? a tela permite?), dá um número de sequência e transmite a todos, inclusive a si mesmo.
3. Todos aplicam os comandos na ordem do anfitrião, com a mesma função `apply(world, command)`. O avanço do dia e os minutos do jogo ao vivo também são comandos do anfitrião (`AdvanceDay`, `Tick(n)`).
4. Ninguém mexe no `World` fora do `apply`. No solo, o comando é aplicado na hora, sem rede: é o mesmo código.

O tráfego é minúsculo (dezenas de bytes por ação). O estado inteiro só passa pela rede na entrada de alguém ou numa ressincronização.

### Época: o ponto em que todos têm o mesmo estado

O `World` salvo não é tudo: o `Runtime` (RNG, relógio, estatísticas da partida, caches) e o estado em memória do `ModSystems` não vão no save, e no app o `RandomSource` hoje se semeia pelo relógio. Para todos terem o mesmo estado, a sala trabalha em **épocas**:

- Uma época começa num fim de dia, com um **instantâneo** do anfitrião: o `.bfn` em bytes, uma semente (`RandomSource::deterministic(seed)`) e o "agora" do relógio do jogo (`Clock` fixo).
- Todos, **inclusive o anfitrião**, reabrem a carreira a partir desses bytes, com essa semente e esse relógio. Daí em diante só comandos.
- Abre época nova: quando alguém entra, quando uma verificação falha, quando outro assume a sala, e ao salvar (o save é o instantâneo).

Não há necessidade de serializar o `Runtime`: reabrir do save é exatamente o que acontece no solo ao carregar uma carreira.

### Verificação

No fim de cada dia, cada participante manda ao anfitrião um hash do mundo (o CBOR do `World`). Se algum divergir, o anfitrião abre uma época nova e registra o comando e o dia, para achar a causa. A ressincronização é automática e o jogador só vê um aviso rápido.

### Decisões no meio da simulação

O `HumanDecisions` pergunta ao humano no meio do dia (cobrador de pênalti, ordem da disputa, oferta de emprego, seleção). No online a simulação para nesse ponto em todos, o anfitrião pede a decisão ao dono e transmite a resposta como comando. Ausente ou sem resposta no tempo limite, vale o padrão da IA (o mesmo do `NoDecisions`).

### Jogo ao vivo

O anfitrião manda `Tick(n)` no ritmo da velocidade escolhida. Os participantes rodam o `round_tick_step` ao receber, nunca pelo próprio relógio. Pausa, intervalo e substituições são comandos carimbados com o tick em que valem.

## Rede

### Relay (`server/relay`)

TypeScript, Worker com dois Durable Objects. Não entende o jogo: lê só o envelope das mensagens.

- `Lobby` (um só): a lista pública de salas (nome, clube e técnico do anfitrião, vagas, se tem senha, versão do app). Cada sala pública se anuncia e some quando a sala fecha.
- `Room` (um por sala): WebSocket de cada participante, quem é o anfitrião, repasse das mensagens, senha (hash), banidos. Guarda só o que vive enquanto a sala está aberta; o save nunca fica no servidor.
- Código da sala: 6 letras sem ambiguidade (sem `0/O`, `1/I/L`). Link de convite: `https://brasfoot-next.github.io/brasfoot-next/?sala=CODIGO`; no desktop, o mesmo código digitado.
- Limites contra abuso: tamanho de mensagem (o instantâneo vai em pedaços), mensagens por segundo, 8 técnicos e alguns espectadores por sala.

Vai para o ar no workflow de release, com um token da Cloudflare nos segredos do GitHub. Na fase de testes, `wrangler deploy` à mão.

### Cliente (`crates/net` + `app`)

- `crates/net`: o protocolo (mensagens com serde, CBOR), a sessão (fila de comandos, épocas, hashes, quem está pronto) sem egui e sem rede, testável com uma rede de mentira.
- Transporte: `ewebsock` (desktop e wasm).
- Versão: a sala só aceita a mesma versão do app que o anfitrião. O site está sempre na última; o desktop se atualiza pelo atualizador.

## Save

- O `.bfn` ganha um bloco `online` (com `#[serde(default)]`): id da carreira (UUID), código da sala, chave do anfitrião, co-anfitriões, e o mapa chave do jogador para técnico (com o apelido).
- O anfitrião salva a cada dia (autosave) e ao encerrar. Cada participante grava o instantâneo de cada época como sua cópia, marcada como online.
- "Duplicar como carreira solo" copia o save sem o bloco `online` e com um id novo.

## Riscos conhecidos

- **Matemática entre plataformas.** `f64::exp`, `ln` e `powf` vêm da libm do sistema no desktop e da libm do Rust no wasm, e podem diferir no último bit. Hoje aparecem em `engine/src/tactics.rs`, `systems/src/performance.rs`, `systems/src/credit.rs` e `systems/src/market.rs`. Todos passam a usar uma implementação só (fdlibm ou o crate `libm` nas duas plataformas), conferindo que os testes diferenciais continuam verdes.
- **Ordem de `HashMap`.** A regra do projeto já proíbe que decida resultado; a verificação por hash pega o que tiver escapado.
- **Telas que mexem no mundo.** Cerca de 360 mutações diretas em 43 telas. Uma tela só fica liberada no online depois de passar a usar comandos.
- **O app supõe um humano só** (`human_coaches.first()` em várias telas). Cada participante passa a ter "o meu técnico" vindo da sessão.

## Etapas

1. **Base determinística**: semente e relógio vindos de fora no `Career`, matemática igual nas duas plataformas, hash do mundo, teste que roda o mesmo dia no desktop e no wasm e compara.
2. **Comandos**: `Command` e `apply` no `simulation`, avanço do dia, escalação, jogo ao vivo e substituições, mensagens, decisões do `HumanDecisions`. O solo passa a usar.
3. **Sessão** (`crates/net`): épocas, ordenação, Pronto até o próximo jogo, ausentes, hashes, com testes de vários participantes numa rede de mentira.
4. **Relay** (`server/relay`) e transporte no app.
5. **Telas**: Multijogador na tela inicial, criar sala a partir de uma carreira, entrar por código, link ou lista pública, sala (participantes, chat, Pronto, papéis), pausa e chat no jogo ao vivo, "Duplicar como carreira solo".
6. **Mercado entre humanos** e o resto das telas, uma por vez.
