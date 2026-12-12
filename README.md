# Homecare

Base local do MVP de escala, ponto e pré-folha. Hoje o sistema cobre cadastros, escala e confirmação de plantão pelo WhatsApp. Ponto e pré-folha ainda não existem. O estado completo do projeto está em [CONTINUIDADE.md](CONTINUIDADE.md).

## Confirmação de plantão pelo WhatsApp

Na **Escala semanal**, abra um plantão futuro já salvo e escolha **Solicitar confirmação pelo WhatsApp**. Confira o destinatário, o horário e a autorização de contato. O envio é manual por ocorrência. A escala recebe as respostas dos botões **Confirmar** e **Recusar** e atualiza a situação a cada 20 segundos enquanto houver solicitações em aberto na semana exibida. O aceite registra o compromisso com a escala.

### Ativar a conta da empresa

1. No WhatsApp Manager, submeta um modelo em português do Brasil com o nome configurado em `WHATSAPP_TEMPLATE`. Use duas variáveis posicionais no corpo, início e término, e dois botões de resposta rápida nesta ordem: **Confirmar**, **Recusar**. Sugestão de texto: “Seu plantão está previsto de {{1}} até {{2}} (horário de São Paulo). Você pode assumir esse plantão?” Use valores de exemplo como “14/12/2026 19:00” e “15/12/2026 07:00”.
2. No ambiente privado da API, configure os campos de WhatsApp de `.env.example`: versão da Graph API, ID do número remetente, token com permissão `whatsapp_business_messaging`, segredo do aplicativo, token de verificação escolhido pela empresa e nome do modelo aprovado. Reinicie a API. Use números com DDD para o Brasil e prefixo internacional explícito para outros países.
3. Disponibilize por HTTPS público somente a rota `/webhooks/whatsapp` (GET e POST). A API administrativa e o Vite deste MVP são locais. No aplicativo Meta, cadastre a URL como callback com o mesmo token de verificação, assine o campo `messages` e vincule a assinatura do aplicativo à conta WhatsApp Business remetente. O backend verifica a assinatura das notificações com o segredo do aplicativo.
4. Faça o piloto com um destinatário autorizado. Acompanhe a entrega e a resposta na escala. Uma alteração no plantão inicia uma nova versão que pode receber outra solicitação. Após uma recusa de envio confirmada pela Meta, a coordenação pode tentar de novo. Se a resposta da rede for inconclusiva, confira o resultado na conta antes de qualquer intervenção manual.

Referências da Meta: [modelos com botões](https://developers.facebook.com/docs/whatsapp/api/messages/message-templates/interactive-message-templates/), [webhook de mensagens](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/reference/messages) e [permissão de contato](https://business.whatsapp.com/policy).

## Estrutura

A tela **Plantões de hoje** consulta a API Rust e lista os plantões previstos que passam pelo dia atual, incluindo os que começaram na véspera. As migrações criam o banco de trabalho da escala sem inserir dados de exemplo.

| Caminho | Conteúdo |
| --- | --- |
| `apps/api` | API HTTP em Rust com Axum, Tokio e SQLx |
| `apps/api/migrations` | Migrações PostgreSQL aplicadas na inicialização da API |
| `apps/web` | Painel em React, TypeScript e Vite |
| `compose.yaml` | PostgreSQL 17 com volume persistente e porta local 15433 |

## Executar no Windows

Use Rust estável com Cargo, Node.js 24 com npm e Docker Desktop com o mecanismo Linux ativo. Execute os comandos na raiz do projeto. As credenciais de exemplo são para desenvolvimento local.

No primeiro terminal, prepare a configuração, inicie o banco e a API.

```powershell
if (!(Test-Path .env)) { Copy-Item .env.example .env }
docker compose up -d --wait db
cargo run --locked -p homecare-api
```

Para usar um PostgreSQL próprio, crie um banco de desenvolvimento e ajuste `DATABASE_URL` no arquivo `.env` antes de iniciar a API. O usuário da conexão precisa poder aplicar migrações. Nesse caso, pode pular o comando do Compose.

No segundo terminal, instale as dependências e inicie o painel.

```powershell
npm.cmd ci --prefix apps/web
npm.cmd run dev --prefix apps/web
```

### Criar usuários

O painel exige login. Crie o primeiro usuário de coordenação pela linha de comando, com a API parada ou em execução. Os demais podem ser criados, editados e desativados na tela **Usuários**, visível só para a coordenação. Cada pessoa troca a própria senha em **Alterar senha**, no topo do painel. A senha é lida da entrada padrão e precisa ter pelo menos 10 caracteres.

```powershell
Read-Host "Senha" | cargo run --locked -p homecare-api -- set-user maria.silva coordenacao Maria Silva
Read-Host "Senha" | cargo run --locked -p homecare-api -- set-user joao.souza dp João Souza
cargo run --locked -p homecare-api -- disable-user joao.souza
```

| Perfil | Permissão |
| --- | --- |
| `coordenacao` | Consulta e altera cadastros, escala e solicitações de WhatsApp. |
| `dp` | Somente consulta. As rotas de alteração respondem 403. |

Repetir `set-user` com um login existente troca a senha e o perfil, desbloqueia o usuário e encerra as sessões dele. Cinco senhas erradas seguidas bloqueiam o login por 15 minutos. A sessão dura 12 horas.

Abra [Plantões de hoje](http://127.0.0.1:5173). O Vite encaminha as chamadas em `/api` para a porta 3001. Se alterar `API_ADDR`, ajuste também o destino em `apps/web/vite.config.ts`.

## Verificar a integração

Com a API em execução, `GET /api/shifts/today` devolve uma lista JSON. Um banco recém-criado retorna `[]`. O painel distingue uma escala vazia de uma consulta com falha. A data operacional usa o fuso `America/Sao_Paulo`.

Cadastre os nomes em **Profissionais** e **Locais de atendimento**. Em **Plantões de hoje → Novo plantão**, selecione os cadastros, informe início e término e clique em **Salvar plantão**. Para um turno que atravessa a meia-noite, use a data do dia seguinte no término. O painel confirma o cadastro e atualiza a escala de hoje. Plantões futuros aparecem na lista quando o dia correspondente chegar.

Na tela **Hoje**, selecione um dos totais para filtrar os plantões por situação. A busca combina profissional e local. Alterne entre a lista e a linha do tempo para comparar os períodos previstos. O traço vertical indica a hora de São Paulo. As situações são calculadas pelos horários da escala e não comprovam presença.

Na **Escala semanal**, a coordenação pode usar o **+** de uma célula vazia para preencher o profissional e o dia. Depois de informar o início, os atalhos de **6h**, **12h** ou **24h** calculam o término, inclusive no dia seguinte. Confira os horários antes de salvar.

A migração reaproveita cada nome distinto encontrado nos plantões anteriores. Os plantões usam os identificadores dos cadastros, e as telas mostram sempre o nome atual do profissional e do local.

Para conferir as compilações e os testes:

```powershell
cargo build --locked
cargo test --locked -p homecare-api
npm.cmd run build --prefix apps/web
```

Os testes criam bancos temporários no PostgreSQL de `DATABASE_URL`, então o usuário da conexão precisa poder criar bancos. No Windows, `cargo build` falha ao gravar o executável se a API estiver em execução. Encerre a API antes.

Encerre a API e o Vite com Ctrl+C nos respectivos terminais. Use `docker compose stop db` para parar o banco e manter seus dados.

## Implantação (Dokploy)

Produção em `https://hcare.llypedev.com.br`, no projeto **Homecare** do Dokploy, com dois serviços:

| Serviço | O que é |
| --- | --- |
| `homecare-db` | PostgreSQL 17 gerenciado pelo Dokploy, acessível só pela rede interna. |
| `homecare-app` | Imagem única construída pelo `Dockerfile` da raiz. A API escuta na porta 3001 e também serve o painel compilado (`STATIC_DIR`). |

O `Dockerfile` já define `API_ADDR=0.0.0.0:3001`, `STATIC_DIR=/srv/web` e `COOKIE_SECURE=true`. A única variável obrigatória no Dokploy é `DATABASE_URL`, com o valor de **Internal Connection URL** do serviço `homecare-db`. As variáveis `WHATSAPP_*` são opcionais. As migrações rodam na inicialização.

O código é enviado pela aba **Drop** do serviço, em um zip com `Dockerfile`, `.dockerignore`, `Cargo.toml`, `Cargo.lock`, `apps/api` e `apps/web`, sem `node_modules`, `dist`, `target` nem `.env`. O zip precisa usar `/` nos caminhos: gere com `tar.exe -a -c -f homecare.zip *` dentro da pasta, e não com `Compress-Archive`.

Para criar o primeiro usuário em produção, abra **Open Terminal** no serviço `homecare-app` e rode:

```sh
printf '%s\n' 'SUA-SENHA' | homecare-api set-user seu.login coordenacao Seu Nome
```
