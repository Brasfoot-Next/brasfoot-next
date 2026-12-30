# Avisos (toasts)

O app mostra avisos no canto inferior direito, por cima de qualquer tela (`crates/app/src/notices.rs`). Não existe no jogo original.

## De onde vêm

- **Do próprio app**: qualquer parte do código chama `notices::push(Notice::new(...))`, de qualquer thread. Exemplos: o convite do Discord (embutido na versão, aparece uma vez), os contratos terminando (`eg.qr()`), "Copiado" na tela de Suporte.
- **Do banco oficial**: ao abrir e depois a cada hora, enquanto o jogo está aberto, o app pergunta ao GitHub se há versão nova do banco baixado (`crates/app/src/patches/watch.rs`). O aviso traz o botão Atualizar e mostra o andamento; fechado no X, não volta para a mesma versão.
- **Do feed**: ao abrir, o app lê `notices.json` na branch `main` do repositório (`https://raw.githubusercontent.com/Brasfoot-Next/brasfoot-next/main/notices.json`). Serve para anunciar algo sem lançar versão nova: basta editar o arquivo e dar push na `main`. Sem internet, ou com o arquivo quebrado, nada aparece e nada quebra.

Um aviso com `id` aparece **uma vez por instalação**: ao fechar ou clicar no botão, o id fica guardado (`<pasta de dados>/notices.json` no desktop, `localStorage` no navegador). Para mostrar de novo, use outro `id`.

## Formato do feed

```json
{
  "notices": [
    {
      "id": "manutencao-2027-01",
      "kind": "warning",
      "title": { "pt-BR": "Manutenção no banco de dados" },
      "body": { "pt-BR": "Os patches podem demorar a baixar hoje à noite." },
      "action": { "label": { "pt-BR": "Saiba mais" }, "url": "https://discord.gg/Hf6BXCdGzK" },
      "seconds": 10,
      "delay": 2,
      "from": "2027-01-10",
      "until": "2027-01-12",
      "min_version": "0.2.35",
      "max_version": "0.9.0",
      "platform": "web"
    }
  ]
}
```

| Campo | Obrigatório | O que faz |
|---|---|---|
| `id` | sim | Identifica o aviso; cada id aparece uma vez. |
| `kind` | não | `info` (padrão), `success`, `warning`, `error` ou `community` (cor do Discord). |
| `title` | sim | Texto por idioma (`{"pt-BR": "..."}`) ou um texto só (`"..."`). |
| `body` | não | Idem. |
| `action` | não | Botão que abre `url` no navegador, com o texto `label`. |
| `seconds` | não | Some sozinho depois desse tempo; sem ele, fica até ser fechado. |
| `delay` | não | Segundos depois de abrir o app (padrão 1). |
| `from`, `until` | não | Datas `AAAA-MM-DD`, inclusivas. |
| `min_version`, `max_version` | não | Versões do app, inclusivas (ex.: avisar só quem está numa versão velha). |
| `platform` | não | `desktop` ou `web`; sem ele, os dois. |

Durante o desenvolvimento, `BF_NO_FEED=1` desliga a leitura do feed.
