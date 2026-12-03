# bfmod.CampeonatoBase

# JogoBase.gols: "14' Dardo Salas (Ass: Patricio Marini) [Paris FC]"
youth-league-goal = { $minute }' { $scorer }{ $detail }{ $assist } [{ $club }]
youth-league-goal-own = {" "}(contra)
youth-league-goal-penalty = {" "}(pên.)
youth-league-goal-free-kick = {" "}(falta)
youth-league-goal-assist = {" "}(Ass: { $name })
youth-league-stand-in = Aspirante

# HistoricoCampeao
youth-league-top-scorer = { $name } ({ $club }, { $goals } gols)
youth-league-best-player = { $name } ({ $club }, { $average })
youth-league-nobody = -

# BaseDialog (screens/youth.rs)
youth-academy-count = Jovens no elenco: { $count }/20
youth-league-title = Campeonato Nacional Sub-20
youth-league-round = Rodada: { $round } / { $total }
youth-league-not-started = Campeonato de Base ainda não iniciado nesta temporada.
youth-league-column-club = Clube
youth-league-column-points = P
youth-scouting-title = Joias Reveladas e Histórico
youth-gems-title = Maiores Promessas (Joias)
youth-gems-empty = Nenhuma joia catalogada ainda.
youth-gems-age = ({ $age } anos)
youth-gems-detail = Clube: { $club } | Potencial: { $potential }
youth-history-title = Histórico de Campeões Sub-20
youth-history-empty = Nenhum histórico registrado.
youth-history-year = Ano { $year }
youth-history-winners = Campeão: { $champion } | Vice: { $runner_up }
youth-history-top-scorer-line = Artilheiro: { $name } ({ $club }, { $goals } gols)
youth-history-best-player-line = Craque: { $name } ({ $club }, { $average })

## The juniors tab (BaseDialog.abaAcademia), with several juniors picked at once
youth-column-status = Status
youth-column-on-pitch = Em campo
youth-column-potential = Potencial (olheiro)
youth-column-games = J
youth-column-goals = G
youth-column-assists = A
youth-column-average = Média
youth-status-fixed = ★ Fixo
youth-status-starter = Titular
youth-status-reserve = Reserva
youth-on-pitch = { $value } ({ $slot })
youth-potential = { $low }–{ $high } ({ $label })
youth-report-short-star = Craque
youth-report-short-promise = Promessa
youth-report-short-squad = Elenco
youth-report-short-expendable = Dispensável
youth-tactic-label = Tática Sub-20:
youth-tactic-auto = Automática (técnico da base)
youth-tactic-balanced = Equilibrado
youth-tactic-all-out = Ataque total
youth-tactic-counter = Contra-ataque
youth-tactic-marking = Marcação:
youth-tactic-side = Ataque:
youth-notice = Titulares jogam o Campeonato Sub-20, evoluem mais rápido com boas atuações e têm a faixa do olheiro estreitada a cada jogo.
youth-notice-missing = {"  ·  "}Atenção: elenco com { $count } juniores{ $keeper }; { $filled } em jogo por Aspirantes (força 16). Garimpe reforços na aba Destaques!
youth-notice-no-keeper = {" "}(sem goleiro)
youth-notice-filled-slots = { $count } vaga(s) completada(s)
youth-notice-filled-keeper = goleiro completado
youth-notice-fixed = {"  ·  "}{ $count }/11 marcados como titulares fixos.
youth-selection-none = Nenhum júnior selecionado
youth-selection-count = { $count ->
    [one] 1 júnior selecionado
   *[other] { $count } juniores selecionados
}
youth-select-over-age = Selecionar com 20+ anos ({ $count })
youth-select-clear = Limpar seleção
youth-button-priority = Marcar / Desmarcar Titular Fixo
youth-button-rename = Definir Apelido
youth-priority-full = Você já marcou 11 titulares prioritários.
youth-rename-label = Novo nome ou apelido para { $name }:
youth-rename-save = Salvar
youth-rename-cancel = Cancelar
youth-confirm-release-title = Confirmar dispensa
youth-confirm-release = { $count ->
    [one] Deseja dispensar este júnior da academia?
   *[other] Deseja dispensar estes { $count } juniores da academia?
}

    { $names }
youth-confirm-promote-title = Confirmar promoção
youth-confirm-promote = { $count ->
    [one] Deseja promover este júnior ao elenco profissional?
   *[other] Deseja promover estes { $count } juniores ao elenco profissional?
}

    { $names }
youth-confirm-promote-full = O elenco profissional só tem { $free } vaga(s) (limite de 35 jogadores): só os primeiros da lista serão promovidos.
youth-released-count = { $count ->
    [one] 1 júnior dispensado.
   *[other] { $count } juniores dispensados.
}
youth-promoted-count = { $count ->
    [one] 1 júnior promovido ao profissional.
   *[other] { $count } juniores promovidos ao profissional.
}
youth-squad-full = Não há vagas no elenco profissional (limite de 35 jogadores).

## The other tabs of the youth window
youth-tab-graduates = Crias da base
youth-tab-titles = Títulos e História
youth-league-standings = CLASSIFICAÇÃO DO CAMPEONATO SUB-20
youth-league-own-club = { $name }  (seu clube)
youth-league-leaders = LÍDERES DA TEMPORADA
youth-league-leaders-goals = Artilharia
youth-league-leaders-assists = Assistências
youth-league-leaders-ratings = Melhores médias
youth-league-round-played = Rodada { $round } (encerrada)
youth-league-round-to-play = Rodada { $round } (a jogar)
youth-league-column-home = Mandante
youth-league-column-score = Placar
youth-league-column-away = Visitante
youth-league-column-date = Data
youth-league-report = SÚMULA DA PARTIDA SELECIONADA
youth-league-report-pick = Selecione uma partida da rodada acima para ver os gols e estatísticas.
youth-league-report-not-played = Partida ainda não realizada (acontece junto com a rodada { $round } da liga profissional).
youth-league-report-stats = Posse de bola: { $home }% x { $away }%   |   Finalizações: { $home_shots } x { $away_shots }
youth-league-report-no-goals = Placar em branco (0 x 0).
youth-scout-view = Modo:
youth-scout-view-league = Destaques do Campeonato de Base
youth-scout-view-country = Garimpar todas as bases do país
youth-scout-position = Posição:
youth-scout-position-any = Qualquer
youth-scout-position-goalkeeper = Goleiro
youth-scout-position-fullback = Lateral
youth-scout-position-defender = Zagueiro
youth-scout-position-midfielder = Meia
youth-scout-position-forward = Atacante
youth-scout-order = Ordenar por:
youth-scout-order-goals = Gols marcados
youth-scout-order-rating = Nota média
youth-scout-order-pitch = Força em campo (estimada)
youth-scout-order-age = Menor idade
youth-column-club = Clube
youth-column-on-pitch-estimate = Em campo (est.)
youth-scout-empty = Nenhum júnior encontrado com esses filtros.
youth-scout-buy = Propor Compra para a Base
youth-scout-send = Mandar Olheiro Observar ({ $cost })
youth-scout-own = Esse júnior já pertence à sua academia.
youth-scout-full = Sua academia já atingiu o limite de 20 juniores.
youth-scout-sent = Olheiro enviado para observar { $name }. O relatório completo chega em 14 dias no Jornal.
youth-scout-count = { $count } juniores na lista
youth-titles-titles = Títulos Sub-20
youth-titles-runner-up = Vice-campeonatos
youth-titles-best = Melhor campanha
youth-titles-best-value = { $position }º em { $year }
youth-titles-seasons = Temporadas disputadas
youth-titles-last = Último título
youth-titles-history = HISTÓRICO DE CAMPEÕES DA BASE
youth-titles-column-year = Ano
youth-titles-column-champion = Campeão Sub-20
youth-titles-column-runner-up = Vice-campeão
youth-titles-column-top-scorer = Artilheiro
youth-titles-column-best-player = Craque da Base
youth-titles-column-position = Sua Colocação
youth-titles-place = { $position }º lugar
youth-titles-empty = O primeiro campeão será registrado ao término da 34ª rodada.
youth-titles-ranking = CLUBES POR TÍTULOS SUB-20
youth-titles-column-titles = Títulos
youth-titles-column-runner-ups = Vices
youth-graduates-empty = Nenhuma cria registrada ainda. A partir de agora, todo júnior que sair da sua base (promovido, vendido ou dispensado) aparece aqui.

## Graduates and the juniors' chart (not in the mod)
youth-graduates-total = Crias registradas
youth-graduates-promoted = Promovidos
youth-graduates-sold = Vendidos
youth-graduates-released = Dispensados
youth-graduates-stars = Viraram craques
youth-graduates-column-exit = Saída
youth-graduates-column-year = Ano
youth-graduates-column-exit-strength = Força saída
youth-graduates-exit-promoted = Promovido
youth-graduates-exit-sold = Vendido
youth-graduates-exit-released = Dispensado
youth-graduates-no-club = Sem clube
youth-evolution-now = Força { $strength }  ·  Overall { $rating }
youth-evolution-potential = Potencial: { $low }–{ $high } ({ $label })
youth-evolution-gain = { $gain } de força em { $count } registros
youth-evolution-strength = Força
youth-evolution-rating = Overall
youth-evolution-empty = A evolução é registrada a cada rodada a partir de agora.

## The realistic academy: plan and staff tabs (not in the mod, BASE_REALISTA)
youth-tab-plan = Planejamento
youth-tab-staff = Comissão da base
youth-plan-rules-title = REGRAS DO ASSISTENTE
youth-plan-coordinator = Coordenador de base: { $stars }
youth-plan-coordinator-none = Sem coordenador: nada roda sozinho. As sugestões ao lado continuam disponíveis para você aplicar.
youth-plan-coordinator-suggests = Nível 1 ou 2: o assistente só sugere. Você aplica as sugestões ao lado.
youth-plan-coordinator-promotes = Nível 3: promove e dispensa sozinho toda semana. Empréstimos e captação ficam como sugestão.
youth-plan-coordinator-all = Nível 4 ou 5: promove, dispensa, empresta e capta sozinho (empréstimos e compras só com a janela aberta).
youth-plan-auto = AUTOMÁTICO COM O COORDENADOR ATUAL
youth-plan-manual = PRECISA DE COORDENADOR NÍVEL { $level } OU MAIS PARA RODAR SOZINHO
youth-plan-always = SEMPRE ATIVO
youth-plan-rule-promote = º da posição é o corte para promover: sobe quem já tem esse overall, ou quem tem 19 anos e teto para chegar lá.
youth-plan-rule-release = º da posição é o corte para dispensar: sai quem, a partir dos 17 anos, não tem teto para chegar lá.
youth-plan-rule-recruit = º da posição é o corte para captar: o olheiro-chefe observa garotos de até 17 anos com teto para chegar lá e compra quando o relatório confirma.
youth-plan-budget = % do caixa por temporada para captação e olheiros (orçamento { $total }, restam { $left })
youth-plan-max-per-kid = % do orçamento é o máximo por garoto
youth-plan-rule-loan = é o nível mínimo da liga para emprestar os promovidos sem espaço no time, a um clube onde sejam titulares.
youth-plan-rule-protect = º da posição é o corte para proteger: propostas por garotos com teto para chegar lá são recusadas na hora.
youth-plan-notes = Os cortes comparam o overall do garoto na posição dele com o do Nº melhor da posição no seu elenco. O teto é a leitura do olheiro-chefe, convertida para o overall que o garoto teria treinando no seu clube. No ano em que o júnior faz 20 anos ele sai da base: sobe se passar no corte de promoção, senão é dispensado.
youth-plan-suggestions-title = SUGESTÕES DO ASSISTENTE ({ $count })
youth-plan-suggest-promote = Promover
youth-plan-suggest-release = Dispensar
youth-plan-suggest-loan = Emprestar
youth-plan-column-action = Ação
youth-plan-column-player = Jogador
youth-plan-column-position = Pos
youth-plan-column-age = Idade
youth-plan-column-rating = Overall
youth-plan-column-projected = Teto (overall)
youth-plan-column-buyer = Interessado
youth-plan-column-fee = Oferta
youth-plan-column-date = Data
youth-plan-column-event = O que houve
youth-plan-column-other = Clube
youth-plan-column-value = Valor
youth-plan-apply = Aplicar
youth-plan-apply-all = Aplicar todas
youth-plan-applied = Sugestão aplicada.
youth-plan-not-applied = Não deu para aplicar (elenco cheio ou nenhum clube adequado para o empréstimo).
youth-plan-applied-count = { $count ->
    [one] 1 sugestão aplicada.
   *[other] { $count } sugestões aplicadas.
}
youth-plan-offers-title = PROPOSTAS PELOS SEUS JUNIORES ({ $count })
youth-plan-offer-accept = Vender
youth-plan-offer-decline = Recusar
youth-plan-offer-sold = Júnior vendido.
youth-plan-log-title = HISTÓRICO DO ASSISTENTE
youth-plan-action-promoted = Promovido
youth-plan-action-released = Dispensado
youth-plan-action-loaned = Emprestado
youth-plan-action-scouted = Olheiro enviado
youth-plan-action-bought = Comprado para a base
youth-plan-action-offer-received = Proposta recebida
youth-plan-action-offer-refused = Proposta recusada (protegido)
youth-plan-action-sold = Vendido
youth-plan-action-age-limit-promoted = Fez 20 anos: promovido
youth-plan-action-age-limit-released = Fez 20 anos: dispensado
youth-plan-action-released-for-trials = Dispensado para a peneira
youth-plan-action-trials = Peneira: novos garotos
youth-staff-role-coordinator = Coordenador de base
youth-staff-role-head-scout = Olheiro-chefe
youth-staff-role-youth-coach = Técnico da base
youth-staff-role-loan-manager = Gerente de empréstimos
youth-staff-role-coordinator-level-0 = Sem coordenador, nenhuma regra roda sozinha.
youth-staff-role-coordinator-level-1 = Só sugere.
youth-staff-role-coordinator-level-2 = Só sugere.
youth-staff-role-coordinator-level-3 = Promove e dispensa sozinho.
youth-staff-role-coordinator-level-4 = Promove, dispensa, empresta e capta sozinho.
youth-staff-role-coordinator-level-5 = Promove, dispensa, empresta e capta sozinho.
youth-staff-role-head-scout-level-0 = Sem olheiro-chefe: não capta e lê mal o teto dos garotos.
youth-staff-role-head-scout-level-1 = Busca no seu estado. Erro grande na leitura do teto.
youth-staff-role-head-scout-level-2 = Busca no seu país.
youth-staff-role-head-scout-level-3 = Busca no seu continente.
youth-staff-role-head-scout-level-4 = Busca no continente e nas ligas fortes do mundo.
youth-staff-role-head-scout-level-5 = Busca no mundo todo, com leitura quase exata do teto.
youth-staff-role-youth-coach-level-0 = Sem técnico da base: os juniores evoluem no ritmo normal.
youth-staff-role-youth-coach-level-1 = Juniores evoluem 6% mais rápido.
youth-staff-role-youth-coach-level-2 = Juniores evoluem 12% mais rápido.
youth-staff-role-youth-coach-level-3 = Juniores evoluem 18% mais rápido.
youth-staff-role-youth-coach-level-4 = Juniores evoluem 24% mais rápido.
youth-staff-role-youth-coach-level-5 = Juniores evoluem 30% mais rápido.
youth-staff-role-loan-manager-level-0 = Sem gerente: os empréstimos automáticos não acontecem.
youth-staff-role-loan-manager-level-1 = Avalia poucos clubes e erra bastante onde o garoto vai jogar.
youth-staff-role-loan-manager-level-2 = Avalia mais clubes, ainda com erros.
youth-staff-role-loan-manager-level-3 = Acha bons destinos na maioria das vezes.
youth-staff-role-loan-manager-level-4 = Acha destinos fortes onde o garoto é titular.
youth-staff-role-loan-manager-level-5 = Avalia quase todos os clubes e raramente erra.
youth-staff-since = { $salary }/mês, desde { $year }
youth-staff-vacant = Vago
youth-staff-fire = Demitir
youth-staff-candidates = CANDIDATOS DO MÊS (folha atual da base: { $wages }/mês)
youth-staff-hire = Contratar
youth-staff-hire-confirm = Contratar { $name } por { $salary }/mês?
youth-staff-swap = { $new } substitui { $current }, que sai com multa de { $fine } (3 salários). Confirmar?
youth-staff-fire-confirm = Demitir { $name }? A multa é de { $fine } (3 salários).
youth-staff-hired = Profissional contratado.
youth-staff-fired = Profissional demitido.
youth-staff-unavailable = Candidato indisponível.
