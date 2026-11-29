# The Database & Patch Editor (EditorScreen)

opening-editor-detail = Criar e editar times, jogadores, elencos e ligas

editor-title = Editor Brasfoot Next
editor-subtitle = Crie e edite clubes, elencos e ligas para o Novo jogo
editor-play-new-game = Ir para Novo jogo
editor-default-patch-name = Meu Patch
editor-active-patch-label = Patch ativo:
editor-patch-new = + Novo Patch
editor-patch-settings = Configurar Patch
editor-patch-export-zip = Baixar .zip
editor-patch-import-zip = Importar .zip / Pasta
editor-open-local-database = Abrir dados/database
editor-open-folder-btn = Abrir pasta
editor-valid-badge = ✓ Banco válido
editor-patch-files-count = { $count ->
    [one] 1 arquivo editado
   *[other] { $count } arquivos editados
}
editor-missing-base-hint = O banco oficial ainda não foi baixado. Baixe agora para editar sobre os 1.236 clubes oficiais, ou crie seus próprios clubes do zero.
editor-download-official-base = Baixar banco oficial

editor-tab-clubs = Times e Elencos
editor-tab-leagues = Ligas e Estaduais
editor-tab-search = Busca Global de Jogadores

editor-patch-new-title = Criar Novo Patch Local
editor-patch-settings-title = Configurações do Patch
editor-patch-field-name = Nome do Patch
editor-patch-field-id = Identificador (dono/nome)
editor-patch-field-version = Versão
editor-patch-field-description = Descrição (opcional)
editor-patch-field-is-base = Este pacote é uma Base completa (em vez de um Patch sobre o banco oficial)

editor-club-new = + Novo Time
editor-club-duplicate = Duplicar
editor-club-save = Salvar Time
editor-club-delete = Excluir Time
editor-club-restore = Restaurar Original
editor-club-creating-title = Criando Novo Time
editor-club-search-hint = Buscar clube por nome ou id…
editor-clubs-listed = { $count ->
    [one] 1 clube listado
   *[other] { $count } clubes listados
}
editor-no-club-selected = Nenhum clube selecionado. Crie um novo clube ou baixe o banco oficial.
editor-badge-modified = Editado no patch

editor-filter-all-countries = Todos os países
editor-filter-all-states = Todos (UF)
editor-filter-all = Todos
editor-filter-modified = Editados
editor-filter-no-crest = Sem escudo
editor-filter-no-kit = Sem camisa
editor-filter-small-squad = Elenco < 16

editor-pic-crest = Escudo
editor-pic-kit1 = Camisa 1
editor-pic-kit2 = Camisa 2
editor-pic-kit3 = Camisa 3
editor-pic-click-hint = Clique para enviar um PNG ou arraste uma imagem para a janela
editor-pic-drop-hint = Clique no escudo/camisa ou arraste um .png para a janela
editor-pic-upload-title = Trocar Imagem (PNG)
editor-pic-path-label = Caminho do arquivo .png no computador:
editor-club-generate-art = Gerar Escudo e Camisas
editor-club-preview-placeholder = Nome do Clube

editor-field-club-name = Nome do Clube
editor-field-club-slug = Pasta (slug)
editor-field-country = País
editor-field-state = Estado (UF)
editor-field-state-brazil-only = Somente Brasil
editor-field-level = Nível Inicial (1 a 25)
editor-field-reputation = Reputação (0 a 5)
editor-field-color-text = Cor do Texto / Detalhe
editor-field-color-bg = Cor de Fundo / Principal
editor-field-stadium = Nome do Estádio
editor-field-capacity = Capacidade (lugares)
editor-field-coach = Técnico
editor-field-coach-country = País do Técnico
editor-field-rivals = Clássicos / Rivais
editor-rival-add = + Adicionar clássico rival…
editor-rival-remove = Remover rival
editor-draw-random-name = Sortear nome

editor-new-club-default-name = Novo Clube FC
editor-new-club-default-stadium = Estádio Municipal

editor-squad-tab-main = Elenco Principal ({ $count })
editor-squad-tab-youth = Juniores ({ $count })
editor-squad-starters = Titulares: { $count }/11
editor-squad-empty = Nenhum jogador cadastrado nesta lista. Clique em "+ Adicionar Jogador" ou "Gerar Elenco".
editor-squad-generate = Sortear Elenco
editor-squad-generate-hint = Cria um elenco completo e balanceado com nomes do país e potencial condizente com o nível do clube
editor-squad-auto-starters = Escalar 11

editor-player-add = + Jogador
editor-player-edit = Editar jogador
editor-player-transfer = Transferir jogador para outro clube
editor-player-delete = Excluir jogador
editor-player-add-title = Adicionar Jogador
editor-player-edit-title = Editar Jogador
editor-player-transfer-title = Transferir Jogador
editor-player-transfer-subtitle = Transferir { $player } para:
editor-player-transfer-confirm = Confirmar Transferência
editor-player-drawn-name = (Nome sorteado no jogo)
editor-player-keep-adding = Continuar adicionando jogadores após salvar
editor-field-player-name = Nome do Jogador
editor-field-player-name-hint = Vazio = o jogo sorteia um nome do país
editor-field-trait1 = Característica 1
editor-field-trait2 = Característica 2
editor-trait-none = Nenhuma

editor-col-starter = Tit
editor-col-pos = Pos
editor-col-side = Lado
editor-col-name = Nome
editor-col-country = País
editor-col-age = Idade
editor-col-potential = Potencial
editor-col-star = Craque
editor-col-world-class = Top
editor-col-traits = Características
editor-col-actions = Ações
editor-action-edit-short = Editar
editor-action-edit-club = Ver Clube

editor-pos-gk = GOL
editor-pos-fb = LAT
editor-pos-cb = ZAG
editor-pos-mf = MEI
editor-pos-fw = ATA
editor-side-r = D
editor-side-l = E

editor-trait-positioning = Colocação
editor-trait-penalty-saving = Def. Pênalti
editor-trait-reflexes = Reflexo
editor-trait-rushing-out = Saída do Gol
editor-trait-playmaking = Armação
editor-trait-heading = Cabeceio
editor-trait-crossing = Cruzamento
editor-trait-tackling = Desarme
editor-trait-dribbling = Drible
editor-trait-finishing = Finalização
editor-trait-marking = Marcação
editor-trait-passing = Passe
editor-trait-stamina = Resistência
editor-trait-pace = Velocidade

editor-leagues-subtab-national = Ligas Nacionais (224 países)
editor-leagues-subtab-state = Campeonatos Estaduais (27 estados)
editor-league-search-hint = Buscar país…
editor-league-filter-all = Todos
editor-league-filter-playable = Jogáveis
editor-league-filter-configured = Configuradas
editor-league-filter-needs-teams = Faltam times
editor-league-status-playable = Liga Jogável ({ $clubs } clubes)
editor-league-status-missing-teams = { $clubs }/{ $needed } clubes (faltam { $missing } para virar liga jogável)
editor-league-save = Salvar Liga
editor-league-restore = Restaurar Padrão
editor-league-generate-missing = + Completar Liga (gerar { $count } clubes com elenco)
editor-league-generate-four = + Gerar 4 Clubes
editor-league-new-club-here = + Criar Clube Manualmente
editor-league-divisions-title = Formato e Divisões (1ª a 4ª Divisão)
editor-league-add-division = + Adicionar Divisão
editor-league-remove-division = − Remover Divisão
editor-league-using-default-format = Usando o formato padrão do jogo. Clique em "+ Adicionar Divisão" para personalizar divisões, vagas e turnos.
editor-league-default-prefix = Campeonato
editor-division-default-name = { $division }ª Divisão
editor-division-heading = { $division }ª Divisão
editor-div-championship-name = Nome do Campeonato
editor-div-name = Nome da Divisão
editor-div-teams = Total de Times
editor-div-rounds = Turnos
editor-div-two-rounds = Turno e returno (ida e volta)
editor-div-groups = Grupos
editor-div-groups-none = Pontos corridos (sem grupos)
editor-div-groups-count = { $count } grupos
editor-div-knockout = Mata-mata
editor-div-knockout-none = Sem mata-mata
editor-div-knockout-teams = { $count } classificados
editor-div-relegated = Rebaixados
editor-div-options = Opções de Mata-mata
editor-div-ko-two-legs = Mata-mata em 2 jogos
editor-div-penalties = Desempate por pênaltis
editor-state-final-two-legs = Final em 2 jogos (ida e volta)

editor-state-format = Fórmula de disputa:
editor-state-format-1 = 6 times - padrão
editor-state-format-2 = 8 times - 4 classificados
editor-state-format-3 = 10 times - 4 classificados
editor-state-format-4 = 11 times - 4 classificados
editor-state-format-5 = 12 times - 4 classificados
editor-state-format-6 = 12 times - 8 classificados
editor-state-format-7 = 14 times - 8 classificados
editor-state-format-8 = 16 times - 4 grupos (SP 2021)
editor-state-format-9 = 16 times - 4 classificados
editor-state-format-10 = 16 times - 8 classificados
editor-state-format-11 = 20 times - 4 grupos

editor-league-clubs-by-division-title = Organização dos Clubes por Divisão
editor-league-clubs-by-division-hint = Os clubes entram em cada divisão pela ordem de Nível. Use ▲/▼ ou −/+ para promover/rebaixar clubes entre divisões.
editor-league-no-clubs-in-country = Nenhum clube neste país ainda. Use o botão acima para gerar ou criar clubes.
editor-league-division-group-header = { $division }ª Divisão ({ $count }/{ $capacity } times)
editor-league-outside-divisions-header = Fora das divisões nacionais ({ $count } times)
editor-club-move-up-division = Subir para a divisão acima
editor-club-move-down-division = Descer para a divisão abaixo

editor-search-player-name = Nome do Jogador
editor-search-player-hint = Digite parte do nome…
editor-search-min-potential = Potencial Mínimo
editor-search-stars-only = Apenas Craques (★)
editor-search-wc-only = Apenas Top Mundial (✪)
editor-search-duplicates-only = Apenas Jogadores Duplicados
editor-search-results-count = Mostrando { $shown } de { $total } jogadores encontrados

editor-save = Salvar
editor-cancel = Cancelar

editor-status-duplicating-club = Duplicando clube: escolha o nome/pasta e clique em "Salvar Time"
editor-status-club-saved = Clube salvo no patch e pronto para o Novo jogo!
editor-status-club-deleted = Clube removido!
editor-status-club-restored = Clube restaurado para a versão original do banco!
editor-status-art-generated = Escudo e camisas gerados com as cores do clube!
editor-status-squad-generated = Elenco completo gerado e salvo!
editor-status-starters-picked = 11 titulares escalados automaticamente!
editor-status-player-transferred = Jogador transferido com sucesso!
editor-status-league-saved = Configuração da liga nacional salva!
editor-status-state-league-saved = Configuração do campeonato estadual salva!
editor-status-league-restored = Liga restaurada para o formato original!
editor-status-clubs-generated = { $count } clubes completos gerados com sucesso!
editor-status-image-saved = Imagem PNG salva no clube!
editor-status-zip-imported = Pacote .zip importado no Editor!
editor-status-zip-exported = Pacote exportado com sucesso: { $path }
editor-status-folder-opened = Pasta aberta no Editor!

editor-error-club-name-empty = Informe o nome do clube.
editor-error-bad-color = As cores devem estar no formato hexadecimal #rrggbb.
editor-error-bad-image = Não foi possível ler a imagem enviada (use PNG ou JPG).
editor-error-zip-import = Erro ao importar o .zip: { $reason }
