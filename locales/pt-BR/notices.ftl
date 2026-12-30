# Not in the game: the toasts (crates/app/src/notices.rs) and the support and community screen

## The app's announcements
notice-discord-title = Chegou o Discord do Brasfoot Next!
notice-discord-body = Converse com outros jogadores, tire dúvidas, relate bugs e acompanhe as novidades em primeira mão.
notice-discord-action = Entrar no servidor

## The official database (crates/app/src/patches/watch.rs)
notice-database-title = Banco de times novo
notice-database-body = Times, elencos, escudos e estádios atualizados. Os elencos da sua carreira não mudam.
notice-database-updating = Atualizando o banco de times
notice-database-updated = Banco de times atualizado
notice-database-updated-body = Escudos e estádios novos já aparecem no jogo.
notice-database-failed = Não deu para atualizar o banco de times
notice-database-failed-body = Confira a internet e tente de novo.

## Contracts of the human club (eg.qr, also as a toast)
notice-contracts-ending-title = { $count ->
    [one] Contrato terminando
   *[other] Contratos terminando
}
notice-contracts-ending-body = { $count ->
    [one] { $names } termina o contrato em menos de 1 mês.
   *[other] { $count } jogadores terminam o contrato em menos de 1 mês: { $names }.
}
notice-contracts-ended-title = { $count ->
    [one] Contrato encerrado
   *[other] Contratos encerrados
}
notice-contracts-ended-body = { $count ->
    [one] { $names } teve o contrato encerrado.
   *[other] { $count } jogadores tiveram o contrato encerrado: { $names }.
}
notice-contracts-action = Ver mensagens

## Support and community
support-title = Suporte e comunidade
support-subtitle = Converse com outros jogadores, relate bugs e sugira ideias
support-discord-kicker = Comunidade oficial
support-discord-title = Entre no nosso Discord
support-discord-desc = O ponto de encontro de quem joga o Brasfoot Next. É o jeito mais rápido de tirar dúvidas, mostrar sua carreira, avisar de um bug e saber das novidades antes de todo mundo.
support-discord-chip-chat = Bate-papo
support-discord-chip-bugs = Relatos de bugs
support-discord-chip-ideas = Sugestões
support-discord-chip-news = Novidades e atualizações
support-discord-join = Entrar no servidor
support-discord-copy = Copiar convite
support-copied = Copiado para a área de transferência

support-section-channels = Também no GitHub
support-github-title = Issues do jogo
support-github-desc = Para bugs e sugestões que precisam de acompanhamento. Cada issue fica registrada até ser resolvida.
support-open-issues = Abrir issues do jogo
support-database-title = Banco de dados
support-database-desc = Times, elencos, ligas e escudos ficam em um repositório próprio. Dados errados podem ser corrigidos por lá.
support-open-database-issues = Abrir issues do banco

support-section-types = O que você pode relatar
support-type-bug-title = Erros e travamentos
support-type-bug-desc = O que aconteceu, em qual tela ou rodada e o que você esperava. Se apareceu uma mensagem de erro, copie o texto.
support-type-feature-title = Sugestões e ideias
support-type-feature-desc = Melhorias na interface, opções táticas, base, staff, finanças ou formatos de torneio para as próximas versões.
support-type-data-title = Dados de clubes e jogadores
support-type-data-desc = Escalações, idades, posições, escudos ou ligas com informação errada ou desatualizada.

support-section-guidelines = Como fazer um bom relato
support-guide-1 = Dê um título direto, que diga o assunto. Ex.: "[Bug] Erro ao vender jogador no mercado" ou "[Sugestão] Ordenar artilheiros por time".
support-guide-2 = Explique o passo a passo para chegar no problema, a partir do menu principal ou do jogo em andamento.
support-guide-3 = Diga onde você joga: no navegador ou no executável (Linux, Windows ou macOS), e a versão do jogo (logo abaixo).
support-guide-4 = Se puder, mande um print ou grave a tela. Imagens ajudam muito a achar problemas de interface.

support-section-build = Seu jogo
support-build-details = Brasfoot Next { $version } ({ $platform })
support-build-hint = Copie e cole estas informações quando for relatar um problema.
support-build-copy = Copiar
support-platform-web = navegador
support-thanks = O Brasfoot Next é feito com a comunidade. Obrigado por jogar!
