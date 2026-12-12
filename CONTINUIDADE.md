# Homecare — guia de continuidade para a próxima IA

**Retrato do projeto em 11/12/2026.** Este documento descreve o código existente, a validação realizada e os trabalhos em aberto. O pedido que motivou esta entrega foi documentar o projeto. O roteiro ao final orienta uma próxima tarefa, cuja prioridade deve ser confirmada pela solicitação mais recente do usuário.

## Comece aqui

O objetivo da empresa é ligar **escala prevista → jornada realizada → pré-folha → folha da contabilidade**. Hoje o sistema chega até a escala e o aceite antecipado do profissional. Há um painel funcional, persistência em PostgreSQL e uma integração de WhatsApp testada com simulador. **Ainda não existe registro de ponto nem cálculo de pré-folha.** Um plantão confirmado significa que o profissional aceitou assumi-lo. A confirmação não comprova chegada, horas trabalhadas ou valor a pagar.

1. Para retomar o **WhatsApp**, leia a seção de integração abaixo e o [guia de ativação](README.md#confirmação-de-plantão-pelo-whatsapp). A primeira entrega pendente é realizar um envio e receber uma resposta reais com a conta da empresa e um destinatário autorizado. O envio individual e o webhook já têm implementação.
2. Para retomar a **escala**, comece por [WeeklySchedule.tsx](apps/web/src/WeeklySchedule.tsx), [ShiftForm.tsx](apps/web/src/ShiftForm.tsx) e pelas rotas de [main.rs](apps/api/src/main.rs). Para entender séries, leia também [series.rs](apps/api/src/series.rs).
3. Para começar **ponto e pré-folha**, leia as regras de domínio e o roteiro ao final. Antes de modelar a jornada, obtenha um caso real anonimizado de troca de profissional, o sistema de ponto usado pela empresa e um arquivo aceito pelo DP.

## Como executar e saber qual ambiente está usando

### Decisões anteriores ao código

A pesquisa de mercado comparou soluções de home care e de ponto externo. A discussão priorizou aceite antecipado, cobertura de ausências e conciliação entre escala, realizado e pagamento. A empresa escolheu começar pelo fluxo operacional e deixar faturamento e estoque para depois. A stack escolhida foi Rust para a API, React/TypeScript para as telas e PostgreSQL para persistência. A proposta de um worker em Rust com tarefas no banco continua no planejamento. A escolha do registrador de ponto, os vínculos dos profissionais e o sistema de folha da contabilidade ainda precisam ser levantados. Referências da pesquisa: [+Vidas](https://hopesolution.helpjuice.com/pt_BR/da-escala-mensalmente-divulgada-a-comprovacao-do-plantao-realizado-para-pagamento-dos-profissionais), [Teia](https://teiasoftware.com.br/produtos/gestao-inteligente-de-escala), [Kuida](https://kuida.app.br/) e [Pontotel](https://www.pontotel.com.br/integracoes/).

### Ambiente local

O repositório é um workspace Cargo com um backend e um aplicativo web. O ambiente de trabalho original é Windows/PowerShell. Execute os comandos na raiz. Use Rust estável com suporte à edição 2024, Node.js 24 com npm e PostgreSQL 17. O Compose sobe **somente o banco**. API e Vite rodam em terminais separados.

```powershell
# Primeiro terminal, para uma instalação nova com Docker Desktop
if (!(Test-Path .env)) { Copy-Item .env.example .env }
docker compose up -d --wait db
cargo run --locked -p homecare-api
```

```powershell
# Segundo terminal
npm.cmd ci --prefix apps/web
npm.cmd run dev --prefix apps/web
```

| Serviço | Endereço de desenvolvimento | Particularidade |
| --- | --- | --- |
| Painel Vite | `http://127.0.0.1:5173` | Proxy de `/api` para a API Rust. A rota pública de webhook é atendida diretamente pela API. |
| API Axum | `http://127.0.0.1:3001` | Lê `DATABASE_URL` e `API_ADDR`. Aplica as migrações SQLx ao iniciar. |
| Banco do Compose | `127.0.0.1:15433` | Volume persistente. Credenciais de desenvolvimento no [.env.example](.env.example). |
| Banco local em uso | `127.0.0.1:15433` | Instância local isolada do PostgreSQL 17, com dados fictícios. Foi usada porque o Docker Desktop estava desligado na montagem inicial. Ocupa a mesma porta do Compose: os dois não sobem ao mesmo tempo. |

Na revisão deste guia havia serviços escutando em 5173, 3001 e 15433. Esse é um retrato da sessão, não uma garantia após reiniciar a máquina. Na mesma máquina, confira os processos e a resposta de `GET /api/shifts/today` antes de iniciar outra instância. O `.env`, o `.env.example` e o Compose apontam todos para a porta 15433. O banco do Compose e a instância local com os dados fictícios são ambientes distintos, mesmo usando a mesma porta. Pare a instância local antes de subir o Compose. Para usar um PostgreSQL próprio, aponte `DATABASE_URL` para um banco de desenvolvimento com permissão para migrar. Preserve o `.env` existente e mantenha os segredos fora do frontend e do controle de versão.

## Funcionalidades entregues

| Área | Fluxo disponível | Decisões relevantes |
| --- | --- | --- |
| Profissionais | Criar, listar e editar nome, telefone e função. | Nome obrigatório. Telefone e função opcionais. O código distingue homônimos. |
| Locais de atendimento | Criar, listar e editar nome e endereço. | Endereço opcional. A seleção no plantão usa o ID do cadastro. |
| Plantões de hoje | Consultar, atualizar a lista e cadastrar plantão com profissional, local, início e término. | Inclui plantões iniciados na véspera que ocupem parte do dia. Escala vazia e falha de consulta têm estados distintos. |
| Escala semanal | Profissionais nas linhas, segunda a domingo nas colunas, períodos e locais nas células. Navegação por semana anterior, atual e seguinte. | Os filtros de profissional e local podem ser combinados e são mantidos na navegação. O mesmo plantão noturno aparece dividido visualmente nas células dos dias que ocupa. |
| Edição e exclusão individual | Clicar em qualquer trecho abre o período completo. É possível mudar profissional, local e horários ou excluir após conferir o resumo. | Usa o ID do plantão e sua versão. A confirmação de exclusão mostra os dados persistidos. Cancelar preserva o registro. |
| Conflito de escala | A API detecta interseção de intervalos do mesmo profissional e apresenta os plantões em conflito. | A coordenação pode ajustar os dados ou confirmar expressamente a sobreposição. Um término às 7h e uma entrada às 7h são consecutivos. A edição exclui o próprio registro da comparação. |
| Duplicação | Escolher várias datas de início para reproduzir um plantão, inclusive fora da semana exibida. | Preserva profissional, local e horários do original salvo, inclusive a saída no dia seguinte. O lote passa pela conferência de conflitos antes da gravação conjunta. |
| Repetição semanal | Selecionar a data final, conferir quantidade e última data e gerar as ocorrências. | Primeira cópia sete dias após o início original. A data final é inclusiva para o **início**. As ocorrências são registros materializados em `shifts`, cada uma editável individualmente. |
| Edição de série | Escolher entre o plantão selecionado e todos os futuros da série. A API devolve uma prévia com quantidade, versões e conflitos. | “Futuros” abrange todos que ainda não começaram, inclusive ocorrências anteriores à selecionada. A edição coletiva aplica os campos escolhidos ao lote; alterar a data de referência desloca as ocorrências. |
| Exclusão de série | Conferir a lista futura com profissional, local, início e término. Voltar ou confirmar a exclusão em uma transação. | Mudança nos membros ou versões exige nova conferência ou reabertura. Ocorrências iniciadas e plantões avulsos ficam fora do lote. |
| Confirmação pelo WhatsApp | Na escala semanal, abrir um plantão salvo, conferir telefone e período, declarar autorização de contato e solicitar o envio. A grade acompanha a resposta. | Integração implementada para envio manual por ocorrência. A ativação e a entrega a um aparelho real permanecem pendentes. |

O painel usa cores e estilos próprios em [style.css](apps/web/src/style.css) e [auth.css](apps/web/src/auth.css), com Manrope nos títulos, Inter no texto e ícones Iconoir. A navegação passa para a base da tela em dispositivos menores. A tela [Hoje](apps/web/src/Today.tsx) combina busca e filtros por situação e alterna entre lista e linha do tempo. Ao abrir uma edição, consulta a semana para obter os identificadores e a versão do plantão. Na escala semanal, a coordenação pode iniciar um cadastro pelas células vazias. A versão compacta exibe um dia por vez.

## Mapa do código

| Arquivos | Responsabilidade |
| --- | --- |
| [Cargo.toml](Cargo.toml), [manifesto da API](apps/api/Cargo.toml), [Cargo.lock](Cargo.lock) | Workspace, dependências e versões resolvidas. Rust com Axum 0.8, Tokio, SQLx 0.8, Chrono, Serde e Reqwest. |
| [Entrada do backend](apps/api/src/main.rs), [build.rs](apps/api/build.rs) | Pool PostgreSQL, migrações, rotas e consulta do dia. O build acompanha mudanças nas migrações. |
| [catalog.rs](apps/api/src/catalog.rs), [create_shift.rs](apps/api/src/create_shift.rs) | Cadastros; criação, edição, exclusão, duplicação, bloqueios e verificação de conflitos de plantões. |
| [week.rs](apps/api/src/week.rs), [series.rs](apps/api/src/series.rs) | Consulta semanal e filtros; operações transacionais sobre o futuro da série. |
| [whatsapp.rs](apps/api/src/whatsapp.rs), [tests.rs](apps/api/src/whatsapp/tests.rs) | Envio à Graph API, autenticação do webhook, aplicação dos retornos e teste com servidor HTTP local. |
| [Entrada do painel](apps/web/src/main.tsx), [package.json](apps/web/package.json), [vite.config.ts](apps/web/vite.config.ts) | Navegação por estado React, tela de hoje, tema, dependências e proxy. React 19, TypeScript 5 e Vite 7. |
| [CatalogPage.tsx](apps/web/src/CatalogPage.tsx), [catalog.ts](apps/web/src/catalog.ts) | Formulários, listas e carregamento de opções de profissionais e locais. |
| [WeeklySchedule.tsx](apps/web/src/WeeklySchedule.tsx), [ShiftForm.tsx](apps/web/src/ShiftForm.tsx) | Grade, segmentação por dia, filtros, estados de confirmação e diálogo de ações sobre plantões. |
| [DuplicateShift.tsx](apps/web/src/DuplicateShift.tsx), [WhatsAppConfirmation.tsx](apps/web/src/WhatsAppConfirmation.tsx) | Datas avulsas ou semanais, confirmação de lote e solicitação individual pelo WhatsApp. |

## Dados e regras que afetam a próxima implementação

As [migrações](apps/api/migrations) são a referência para o esquema. Para evoluí-lo, adicione uma nova migração sequencial. Bancos já inicializados têm as migrações anteriores registradas pelo SQLx.

| Migração | Efeito |
| --- | --- |
| `0001_shifts.sql` | Cria `shifts` com horários `timestamptz`, nomes de profissional/local, índice de início e restrição de término posterior ao início. |
| `0002_catalogs.sql` | Cria `professionals` e `locations`, reaproveita nomes distintos dos registros antigos e preenche as chaves estrangeiras obrigatórias em `shifts`. |
| `0003_catalog_details.sql` | Acrescenta telefone e função ao profissional e endereço ao local. |
| `0004_shift_version.sql` | Acrescenta `version`. O cliente envia a versão lida para detectar edições desatualizadas. |
| `0005_weekly_series.sql` | Acrescenta `weekly_series_id` opcional e índice. O identificador sobrevive à exclusão do plantão de origem. Cópias manuais e repetições feitas antes dessa migração podem estar sem vínculo. Não inferir séries antigas por coincidência de datas e nomes. |
| `0006_shift_confirmations.sql` | Cria `shift_confirmations`, chave composta por plantão e versão, token por tentativa, número destinatário, IDs do provedor e estado. A exclusão física do plantão apaga as confirmações vinculadas por cascata. |
| `0007_users.sql` | Cria `users` (login, nome, perfil, hash Argon2 da senha, bloqueio por tentativas) e `sessions`, que guarda só o SHA-256 do token com validade de 12 horas. |

- **Identidade e nomes.** Use os IDs para relacionar registros. Todas as consultas de exibição (hoje, semana, conflitos e prévias de série) buscam o nome atual nos cadastros. As colunas de texto `shifts.professional` e `shifts.location` continuam gravadas ao salvar, mas nenhuma tela as lê.
- **Série e confirmação.** Vincular um plantão avulso a uma série semanal incrementa a versão dele. A confirmação de WhatsApp existente acompanha a nova versão, porque profissional, local e horários não mudaram. Qualquer outra edição continua exigindo nova solicitação.
- **Limite de lote.** Duplicação e repetição semanal aceitam no máximo 104 datas por pedido, na API e no painel.
- **Tempo.** Datas de formulário são locais de São Paulo, com precisão de minuto. O PostgreSQL armazena instantes. A agenda usa intervalos com início inclusivo e fim exclusivo. Um turno de domingo às 19h até segunda às 7h continua sendo **um plantão** mesmo quando ocupa duas semanas. Plantão que já começou é excluído das operações coletivas sobre o futuro.
- **Concorrência.** A criação verifica sobreposição dentro de transação e serializa alocações do mesmo profissional. Séries usam bloqueios e conferência dos registros e versões. Em uma prévia desatualizada, apresente os novos dados e solicite confirmação novamente; não reenvie um comando destrutivo às cegas.
- **Histórico e ponto.** O modelo atual é de escala editável. A exclusão é física, inclusive em lote. Antes de ligar ponto oficial, auditoria ou fechamento à escala, defina como preservar marcações e lançamentos aprovados quando a escala mudar ou for excluída.

## Contratos HTTP usados pelo painel

Todas as rotas abaixo pertencem à API Rust. As rotas em `/api` exigem sessão, criada por `POST /api/auth/login` (`login`, `password`) e guardada em cookie `HttpOnly` com `SameSite=Strict`. `GET /api/auth/me` devolve nome e perfil, e `POST /api/auth/logout` encerra a sessão. Sem sessão a resposta é `401`. O perfil `coordenacao` lê e altera; o perfil `dp` só usa `GET` e recebe `403` nas demais chamadas. O webhook fica fora do login e tem verificação própria. O código está em [auth.rs](apps/api/src/auth.rs) e [auth.tsx](apps/web/src/auth.tsx); a criação de usuários por linha de comando está no [README](README.md#criar-usuários).

| Método e rota | Contrato essencial |
| --- | --- |
| `GET/POST /api/catalog/{kind}`, `PUT /api/catalog/{kind}/{id}` | `kind` é `professionals` ou `locations`. Campos: `name` e, conforme o tipo, `phone`, `role` ou `address`. |
| `GET /api/shifts/today` | Devolve os plantões que interceptam o dia operacional, com horários para exibição. |
| `GET /api/shifts/week?start=AAAA-MM-DD` | `start` deve ser uma segunda-feira. Aceita `professional_id` e `location_id`. Linhas sem alocação podem ter `id: null`. O frontend agrupa por profissional e divide o período entre as células. |
| `POST /api/shifts`, `PUT /api/shifts/{id}` | Recebem `professional_id`, `location_id`, `starts_at`, `ends_at` no formato `AAAA-MM-DDTHH:MM`. Edição inclui `version`. Sobreposições podem ser reconhecidas por `acknowledged_conflicts`. |
| `DELETE /api/shifts/{id}?version=N` | Exclui a versão indicada após a confirmação no painel. |
| `POST /api/shifts/{id}/copies` | Recebe `dates`, `version`, `weekly` e, se aplicável, chaves em `acknowledged`. A UI calcula as datas até o limite final; o backend valida e grava o lote. |
| `PUT /api/shifts/{id}/future` | Recebe versão, novos dados e `confirmation`. Primeira chamada produz prévia; a seguinte devolve a prévia para confirmar o lote. |
| `DELETE /api/shifts/{id}/future` | Corpo JSON com `version` e `confirmation`. A prévia é uma lista de ocorrências. A confirmação precisa corresponder ao conjunto vigente. |
| `POST /api/shifts/{id}/confirmation` | Corpo com `version`, `phone` e `authorized`. Envia para o telefone conferido no cadastro. Resposta `202` indica aceite da solicitação pela API da Meta. |
| `GET /webhooks/whatsapp`, `POST /webhooks/whatsapp` | GET responde ao desafio de verificação; POST valida assinatura e processa eventos do número remetente configurado. |

**Interpretação dos retornos.** Nas operações de escala, `409` pode ser um fluxo normal de prévia ou conflito. O formato da resposta é específico de cada rota. `412` indica referência desatualizada e `422` aparece em validações de negócio. No envio de WhatsApp, `409` também cobre solicitação já existente, telefone alterado ou plantão que mudou/já começou. Consulte a mensagem do backend antes de sugerir uma nova tentativa.

## WhatsApp — estado real da integração

**Feito.** A API monta um template em `pt_BR` com início e término, dois botões de resposta rápida e token de correlação. A solicitação é reservada no banco antes do envio HTTP. O webhook verifica `X-Hub-Signature-256` com HMAC-SHA256 sobre o corpo original e confere o ID do número da empresa. O aceite ou a recusa exige token e remetente correspondentes, versão atual do plantão e horário anterior ao início. Texto livre não dispara esses dois estados. A grade consulta atualizações a cada 20 segundos enquanto houver solicitações abertas na semana exibida.

| Estado | Como interpretar |
| --- | --- |
| Sem registro | Nenhuma solicitação para a versão atual. |
| `pending` | Tentativa reservada. Uma falha de rede depois de aberta a conexão pode deixar o resultado indefinido. Não disparar novamente de forma automática. Se a conexão com a Meta nem chega a abrir, o registro vai direto para `failed`. |
| `sent` / `delivered` | Envio aceito ou entregue. O retorno de leitura também é mostrado como entregue. |
| `confirmed` / `declined` | O profissional acionou o botão de aceite ou recusa. Falta de resposta não constitui falta. |
| `failed` | Falha registrada. O painel permite nova tentativa para a versão, com novo token. |

**Dependências externas em aberto.** Configurar a conta remetente, o modelo aprovado, o callback HTTPS, a assinatura do campo `messages` e um destinatário autorizado para o piloto. As seis variáveis estão no [.env.example](.env.example): `WHATSAPP_GRAPH_VERSION`, `WHATSAPP_PHONE_NUMBER_ID`, `WHATSAPP_ACCESS_TOKEN`, `WHATSAPP_APP_SECRET`, `WHATSAPP_VERIFY_TOKEN` e `WHATSAPP_TEMPLATE`. Os valores reais pertencem ao ambiente privado do backend. O proxy do Vite só encaminha `/api`; a exposição externa pretendida é **somente** de `/webhooks/whatsapp` via HTTPS. A sessão de implementação usou um provedor simulado e nenhum telefone real recebeu mensagem. [Procedimento e texto do modelo](README.md#ativar-a-conta-da-empresa)

**Limites operacionais.** O envio exige ação da coordenação por ocorrência. A autorização de contato é declarada no formulário por envio; não há gestão persistente de opt-in/opt-out. O código não agenda lembretes, não concilia automaticamente envios indefinidos e não abre vaga de cobertura após recusa. Não há geolocalização nem foto nesse fluxo. O template atual leva apenas os horários, sem nome ou endereço do paciente.

## Validação e cobertura de testes

Na revisão de **11/12/2026**, o painel compilou, o clippy ficou sem avisos e os 4 testes Rust passaram contra o banco da porta 15433. O build do Vite emitiu um aviso de tamanho do bundle principal e terminou com sucesso. Depois da revisão, a API foi reiniciada e um roteiro manual no navegador passou: cadastro de profissional e local, plantão noturno dividido na grade, pedido de WhatsApp sem configuração (mensagem de integração pendente), repetição semanal com limite de 104 semanas, local renomeado refletido na grade e na prévia, edição e exclusão de série. Não foram exercitados no navegador o aviso de plantão já confirmado, o aviso de prévia alterada e o botão de WhatsApp oculto em plantão iniciado.

```powershell
# Na raiz, com DATABASE_URL apontando para PostgreSQL de desenvolvimento
cargo build --locked -p homecare-api
cargo test --locked -p homecare-api
npm.cmd run build --prefix apps/web
Invoke-WebRequest -UseBasicParsing http://127.0.0.1:5173/api/shifts/today
```

Os testes `#[sqlx::test]` precisam de PostgreSQL acessível e de um usuário com permissão para criar bancos de teste. O [teste da escala](apps/api/src/tests.rs) chama os handlers diretamente e cobre criação, plantões consecutivos, conflito com local renomeado, repetição semanal com confirmação preservada, limite de 104 datas, consulta semanal e prévias de edição e exclusão de série, inclusive a recusa de uma prévia desatualizada. O teste do WhatsApp sobe um servidor HTTP local para simular a Meta e valida montagem do template, normalização de telefone nacional, bloqueio do segundo envio, entrega, aceite, recusa, resposta duplicada, remetente divergente, versão antiga e rejeição de webhook sem assinatura. Há ainda um teste de normalização de telefone e outro que confirma a nova tentativa quando a Meta está inacessível. [Testes do WhatsApp](apps/api/src/whatsapp/tests.rs)

Nas etapas anteriores foram feitas **verificações manuais no navegador** com dados fictícios: cadastro e edição de profissionais/locais, criação e edição de plantão noturno, conflitos e limites consecutivos, filtros, troca de semana, duplicação, série, exclusão, cancelamento e nova confirmação após alteração concorrente. Esses roteiros **não estão automatizados no repositório**. Ao tocar nas regras da escala, reproduza o caso domingo 19h → segunda 7h, a edição pelo trecho de segunda-feira, o encerramento exatamente à meia-noite e a prévia que muda antes da confirmação.

## O que falta e em qual ordem avançar

Os itens a seguir são **propostas de continuidade**, não entregas concluídas nem autorizações para publicar serviços ou enviar mensagens reais.

| Prioridade proposta | Trabalho pendente | Dependência ou critério de conclusão |
| --- | --- | --- |
| 1. Piloto de confirmação | Ativar a integração real e verificar a jornada operacional de envio, entrega, aceite e recusa. | Conta e modelo da empresa, webhook e destinatário autorizados. Registrar o resultado do piloto e testar uma resposta antiga após editar o plantão. |
| 2. Acesso e operação | Login e perfis de coordenação e DP já existem. A coordenação gerencia usuários na tela **Usuários** (`GET/POST /api/users`, `PUT /api/users/{id}`: criar, editar, trocar perfil, redefinir senha, desativar) e ninguém consegue desativar o próprio usuário nem mudar o próprio perfil. Qualquer perfil troca a própria senha em **Alterar senha** (`POST /api/auth/password`), o que encerra as outras sessões dele. O primeiro usuário ainda nasce pela linha de comando. Falta perfil de administração, exclusão definitiva de usuário, permissões próprias do DP quando houver pré-folha, trilha de alterações e procedimentos de backup/restauração. Definir ambiente de implantação e proteção de dados. | Necessário para passar do painel local com dados fictícios a uma operação administrativa multiusuário. Avaliar retenção das confirmações hoje sujeitas a exclusão em cascata. |
| 3. Cobertura | Criar fila para recusas e plantões vagos, responsável por resolver, candidatos por função/disponibilidade e histórico de substituições. | A recusa deve abrir uma única pendência. Registrar quem estava previsto e quem assumiu, inclusive quando duas pessoas dividirem o mesmo plantão. |
| 4. Lembretes e ponto | Definir antecedência configurável, tarefas persistidas, política de novas tentativas e contingência sem conexão. Implementar entrada, intervalo, retorno e saída, além de consulta/comprovante conforme o registrador escolhido. | Validar com a empresa e o fornecedor o caminho até o sistema oficial de jornada. Projetar registros reais separados dos horários previstos. Decidir finalidade, acesso e retenção antes de implementar foto e localização. |
| 5. Pré-folha | Implementar períodos trabalhados, regras por vínculo, ajustes justificados, conferência, competência fechada/reaberta e exportação no layout da contabilidade. | Obter arquivo de destino e regras do DP. Fechar uma competência em paralelo e explicar cada lançamento, inclusive troca noturna e virada de mês. |
| 6. Expansão posterior | Faturamento, emissão automática de NFs, baixas automáticas, estoque, pesquisa de preços e quadro de tarefas estilo Trello. | Esses módulos fazem parte da visão inicial. Ainda não há telas, tabelas ou integrações específicas para eles. |

Também permanecem pendentes a importação de escalas, o painel de atrasos/ausências e o fechamento de folha completo. Autenticação, tratamento trabalhista e conformidade do ponto eletrônico não foram homologados. O frontend hoje não dispõe de páginas independentes por URL, suíte de testes de interface ou pipeline de implantação no repositório.

### Se a próxima solicitação for “comece pelo ponto”

Use um plantão previsto das 19h às 7h em que Ana trabalha até 1h e Bruno assume até 7h. O modelo atual tem uma única atribuição prevista em `shifts`; trocar o nome nesse registro não descreve as duas jornadas. O primeiro incremento recomendado é relacionar **dois períodos realizados** ao mesmo plantão, cada um com seu profissional, marcações e origem, mantendo a previsão consultável. A coordenação deve conseguir identificar quem assumiu, e o DP deve enxergar os períodos separados antes de aplicar regras de remuneração. Esse caso define um teste de aceitação concreto para o próximo módulo.
