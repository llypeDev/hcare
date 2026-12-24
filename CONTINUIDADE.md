# Homecare — guia de continuidade para a próxima IA

**CI e backup em 22/12/2026.** O [CI](.github/workflows/ci.yml) confere API, painel e imagem. A `main` é protegida e exige os três em cada pull request, porque o Dokploy implanta a cada push sem consultar o CI. O [guia de backup](docs/backup.md) foi ensaiado com dados fictícios em PostgreSQL 17 local. O backup da produção ainda precisa ser conferido no Dokploy.

**Central de Integrações em 14/12/2026.** O [guia da Central](docs/integracoes.md) descreve o acesso em Configurações, a proteção das credenciais e a ativação de cada serviço. As migrações 0018 e 0019 acrescentam configuração, histórico e datas de solicitações. O painel assume uma integração no primeiro salvamento. As variáveis de ambiente continuam como padrão para instalações existentes. Os testes locais usam dados fictícios e simuladores. A validação com as contas reais continua pendente.

**Folha em 14/12/2026.** O [guia da Folha](docs/folha.md) descreve o módulo em Gestão, separado da pré-folha em horas. A migração `0017_pay_runs.sql` acrescenta o fechamento interno por mês, histórico e lotes do eSocial. A API está em `apps/api/src/payroll.rs` e a tela em `apps/web/src/PayRunPage.tsx`. A validação com a contabilidade e a homologação com certificado continuam pendentes. Os registros mais antigos abaixo descrevem o projeto antes desse módulo.

**Atualização local em 12/12/2026.** A revisão acrescentou [coberturas](README.md#coberturas), [ponto e pré-folha em horas](README.md#ponto-e-pré-folha) e [geolocalização e alertas](README.md#geolocalização-e-alertas-de-ponto). O [comparativo com cinco fornecedores](docs/comparativo-mercado.md) documenta o diagnóstico inicial.

## Comece aqui

O objetivo da empresa é ligar **escala prevista → jornada realizada → pré-folha → folha da contabilidade**. Hoje o sistema chega até a conferência das horas e a exportação mensal em CSV. A integração de WhatsApp foi testada com simulador. A confirmação de um plantão não comprova chegada, horas trabalhadas ou valor a pagar.

1. Para retomar o **WhatsApp**, leia a seção de integração abaixo e o [guia de ativação](README.md#confirmação-de-plantão-pelo-whatsapp). A primeira entrega pendente é realizar um envio e receber uma resposta reais com a conta da empresa e um destinatário autorizado. O envio individual e o webhook já têm implementação.
2. Para retomar a **escala**, comece por [WeeklySchedule.tsx](apps/web/src/WeeklySchedule.tsx), [ShiftForm.tsx](apps/web/src/ShiftForm.tsx) e pelas rotas de [main.rs](apps/api/src/main.rs). Para entender séries, leia também [series.rs](apps/api/src/series.rs).
3. Para avançar em **ponto e pré-folha**, confira os testes de jornadas e valide com a empresa as regras de remuneração, o sistema de ponto e o formato de importação do DP.

## Como executar e saber qual ambiente está usando

### Decisões anteriores ao código

A pesquisa de mercado comparou soluções de home care e de ponto externo. A discussão priorizou aceite antecipado, cobertura de ausências e conciliação entre escala, realizado e pagamento. A empresa escolheu começar pelo fluxo operacional e deixar faturamento e estoque para depois. A stack escolhida foi Rust para a API, React/TypeScript para as telas e PostgreSQL para persistência. Os avisos de ponto agora usam uma tarefa no servidor Rust com reservas no PostgreSQL. A escolha do registrador de ponto, os vínculos dos profissionais e o sistema de folha da contabilidade ainda precisam ser levantados. Referências da pesquisa: [+Vidas](https://hopesolution.helpjuice.com/pt_BR/da-escala-mensalmente-divulgada-a-comprovacao-do-plantao-realizado-para-pagamento-dos-profissionais), [Teia](https://teiasoftware.com.br/produtos/gestao-inteligente-de-escala), [Kuida](https://kuida.app.br/) e [Pontotel](https://www.pontotel.com.br/integracoes/).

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
| Coberturas | A coordenação registra desistências manuais ou recebe recusas pelo WhatsApp, busca candidatos sem sobreposição e substitui um profissional. | A troca vale para uma ocorrência inteira. O histórico mostra as últimas 100 trocas registradas no módulo. O DP só consulta. |

O painel usa [Untitled UI React](https://www.untitledui.com/react), Tailwind CSS 4, Instrument Sans e os ícones de `@untitledui/icons`. O [código dos componentes](apps/web/src/untitled) inclui a [licença MIT](apps/web/src/untitled/LICENSE). O alias `@/` aponta para essa pasta. Os controles compartilhados ficam em [ui.tsx](apps/web/src/ui.tsx) e os estilos em [style.css](apps/web/src/style.css), que importa os demais arquivos de estilo. A [tela inicial](apps/web/src/Home.tsx) reutiliza as consultas dos módulos permitidos. A preferência de tema fica no navegador e as cores estão em [themes.css](apps/web/src/themes.css). A [navegação superior](apps/web/src/Navigation.tsx) agrupa os módulos por seção e oferece busca e atalhos conforme o acesso do usuário. A tela [Plantões de hoje](apps/web/src/Today.tsx) combina busca e filtros por situação e alterna entre lista e linha do tempo. Ao abrir uma edição, consulta a semana para obter os identificadores e a versão do plantão. Na escala semanal, a coordenação pode iniciar um cadastro pelas células vazias. A versão compacta exibe um dia por vez.

## Mapa do código

| Arquivos | Responsabilidade |
| --- | --- |
| [Cargo.toml](Cargo.toml), [manifesto da API](apps/api/Cargo.toml), [Cargo.lock](Cargo.lock) | Workspace, dependências e versões resolvidas. Rust com Axum 0.8, Tokio, SQLx 0.8, Chrono, Serde e Reqwest. |
| [Entrada do backend](apps/api/src/main.rs), [build.rs](apps/api/build.rs) | Pool PostgreSQL, migrações, rotas e consulta do dia. O build acompanha mudanças nas migrações. |
| [catalog.rs](apps/api/src/catalog.rs), [create_shift.rs](apps/api/src/create_shift.rs) | Cadastros; criação, edição, exclusão, duplicação, bloqueios e verificação de conflitos de plantões. |
| [week.rs](apps/api/src/week.rs), [series.rs](apps/api/src/series.rs) | Consulta semanal e filtros; operações transacionais sobre o futuro da série. |
| [coverage.rs](apps/api/src/coverage.rs), [CoveragePage.tsx](apps/web/src/CoveragePage.tsx) | Fila, candidatos, pedido manual, gravação transacional de substituição e histórico. |
| [timekeeping.rs](apps/api/src/timekeeping.rs), [time_list.sql](apps/api/src/time_list.sql), [payroll.sql](apps/api/src/payroll.sql) | Acesso individual, validação da jornada e cálculo mensal em segundos. |
| [TimePage.tsx](apps/web/src/TimePage.tsx), [Payroll.tsx](apps/web/src/Payroll.tsx), [time.ts](apps/web/src/time.ts) | Meu ponto, conferência, lançamento manual, anulação e exportação CSV do filtro atual. |
| [geolocation.rs](apps/api/src/geolocation.rs), [Geolocation.tsx](apps/web/src/Geolocation.tsx) | Cadastro de referência e comparação pontual com a precisão reportada. |
| [alerts.rs](apps/api/src/alerts.rs), [AttendanceAlerts.tsx](apps/web/src/AttendanceAlerts.tsx) | Alertas recalculados pela escala e primeira entrada válida, atalho em Hoje e conferência pela coordenação. |
| [notifications.rs](apps/api/src/whatsapp/notifications.rs), [WhatsAppPage.tsx](apps/web/src/WhatsAppPage.tsx) | Ativação explícita para um destino mascarado, processamento no servidor e histórico de entregas. Confira o [procedimento de ativação](README.md#avisos-de-ponto-pelo-whatsapp). |
| [whatsapp.rs](apps/api/src/whatsapp.rs), [tests.rs](apps/api/src/whatsapp/tests.rs) | Núcleo comum aos provedores: variáveis, escolha do provedor, conteúdo das mensagens, pedido de confirmação, registro de entrega e resumo para a página WhatsApp. |
| [meta.rs](apps/api/src/whatsapp/meta.rs), [check.rs](apps/api/src/whatsapp/meta/check.rs) | API oficial: envio de templates à Graph API, webhook assinado e diagnóstico de leitura da conta. |
| [presence.rs](apps/api/src/whatsapp/presence.rs), [Presence.tsx](apps/web/src/Presence.tsx), [0016](apps/api/migrations/0016_whatsapp_presence.sql) | Presença pelo WhatsApp: pedido manual ou automático, foto e localização recebidas pelo webhook, entrada automática dentro do raio, conferência pela coordenação e saída por mensagem. Só com o provedor wppconnect. |
| [wppconnect.rs](apps/api/src/whatsapp/wppconnect.rs), [tests.rs](apps/api/src/whatsapp/wppconnect/tests.rs) | Provedor não oficial: envio de texto pelo wppconnect-server, webhook com token, respostas digitadas e pareamento por código QR. |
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
| `0008_coverage.sql` | Cria `shifts.coverage_by` para pedidos manuais, as visões `coverage_queue` e `coverage_candidates` e a tabela `substitutions`. As substituições preservam IDs e horários após exclusão do plantão. Os nomes vêm dos cadastros atuais. |
| `0009_timekeeping.sql` | Perfil profissional, jornadas, anulações e proteção da escala com ponto. |
| [0010_attendance_alerts.sql](apps/api/migrations/0010_attendance_alerts.sql) | Configurações por local, verificações de posição, visão dinâmica de alertas e tabela de conferências. Os limites do local valem também para consultas históricas. |
| [0011_whatsapp_alerts.sql](apps/api/migrations/0011_whatsapp_alerts.sql) | Configuração inicial desativada, tentativas persistidas e visões de eventos e entrega. A chave única combina plantão, versão, etapa, primeira entrada e tentativa. |
| [0012_operations.sql](apps/api/migrations/0012_operations.sql), [API de faturamento](apps/api/src/operations/billing.rs), [API de estoque](apps/api/src/operations/stock.rs) | Cobranças em centavos, recebimento integral, cancelamento e histórico de movimentações do estoque central. |
| [Faturamento](apps/web/src/BillingPage.tsx), [Estoque](apps/web/src/StockPage.tsx), [formulário](apps/web/src/OperationForm.tsx) e [CSV](apps/web/src/csv.ts) | Cadastros e filtros restritos à coordenação. No celular, abra o menu e procure o grupo **Gestão**. A pré-folha compartilha a exportação CSV. |

- **Identidade e nomes.** Use os IDs para relacionar registros. Todas as consultas de exibição (hoje, semana, conflitos e prévias de série) buscam o nome atual nos cadastros. As colunas de texto `shifts.professional` e `shifts.location` continuam gravadas ao salvar, mas nenhuma tela as lê.
- **Série e confirmação.** Vincular um plantão avulso a uma série semanal incrementa a versão dele. A confirmação de WhatsApp existente acompanha a nova versão, porque profissional, local e horários não mudaram. Qualquer outra edição continua exigindo nova solicitação.
- **Limite de lote.** Duplicação e repetição semanal aceitam no máximo 104 datas por pedido, na API e no painel.
- **Tempo.** Datas de formulário são locais de São Paulo, com precisão de minuto. O PostgreSQL armazena instantes. A agenda usa intervalos com início inclusivo e fim exclusivo. Um turno de domingo às 19h até segunda às 7h continua sendo **um plantão** mesmo quando ocupa duas semanas. Plantão que já começou é excluído das operações coletivas sobre o futuro.
- **Concorrência.** A criação verifica sobreposição dentro de transação e serializa alocações do mesmo profissional. Séries usam bloqueios e conferência dos registros e versões. Em uma prévia desatualizada, apresente os novos dados e solicite confirmação novamente; não reenvie um comando destrutivo às cegas.
- **Histórico e ponto.** A migração [0009](apps/api/migrations/0009_timekeeping.sql) vincula usuários profissionais a cadastros e cria `work_periods`. Um gatilho protege profissional, local e horários do plantão enquanto houver período válido. A chave estrangeira bloqueia a exclusão mesmo depois de anulações. As marcações pessoais usam o relógio do banco. A coordenação lança períodos encerrados e anula com justificativa. O histórico preserva autor, datas, horários e motivo.

## Contratos HTTP usados pelo painel

### Faturamento e estoque

O piloto de [NFS-e e baixas por Pix e boleto](docs/faturamento-testes.md) usa o Asaas Sandbox. O município informado é Porto Alegre, RS. A escolha do banco está em aberto. A [migração 0013](apps/api/migrations/0013_billing_integrations.sql) mantém os registros de teste separados e identifica as baixas automáticas sem atribuí-las a um operador. A [tela de integração](apps/web/src/BillingIntegration.tsx) fica em Faturamento → Área de testes. A [API](apps/api/src/operations/integration.rs) aceita somente credenciais de teste.

O parâmetro `sandbox=true` seleciona os lançamentos fictícios na listagem e na criação. As rotas da coordenação usam o prefixo `/api/billing/{id}`. `GET /integration` traz rascunho e eventos, `PUT /invoice` salva o rascunho, `POST /invoice/issue` solicita emissão com confirmação e revisão, `POST /bank` vincula um pagamento e `POST /refresh` consulta o provedor. Fora desse grupo, `POST /webhooks/asaas` confere o token próprio e consulta o Asaas antes de aplicar os eventos. Nenhuma implantação ou conexão com uma conta Asaas foi realizada nesta revisão.

Todos os endpoints abaixo usam autenticação e `editor_only` inclusive para GET. Os testes de [operações](apps/api/src/tests/operations.rs) cobrem acesso negado para DP e profissional, recebimento concorrente, lançamento duplicado, cancelamento, saldo insuficiente, concorrência e reversão automática da atualização de saldo se o histórico falhar.

| Rota | Comportamento |
| --- | --- |
| `GET /api/billing?month=AAAA-MM` | Cobranças por vencimento. A situação vencida compara a data com o dia atual em São Paulo. |
| `POST /api/billing` | Recebe `request_id` de 32 caracteres hexadecimais por formulário, pagador em `payer`, descrição em `description`, valor inteiro em `cents`, `due_on` e `location_id` opcional. |
| `POST /api/billing/{id}/close` | `action=receive` com `received_on` ou `action=cancel` com `reason`. Encerra uma única vez. |
| `GET/POST /api/stock` | Lista materiais por necessidade de reposição ou cria com `name`, `unit`, `minimum` e `initial`. Impede repetição de nome e unidade. |
| `GET/POST /api/stock/{id}/movements` | Lista os 100 movimentos mais recentes ou registra com `revision`, `direction` (in/out), `quantity`, `reason` e `location_id` opcional. Atualização e histórico são gravados juntos. Saldo insuficiente ou versão desatualizada devolvem 409. |

### Escala, acesso e ponto

As rotas administrativas exigem sessão criada por `POST /api/auth/login` e guardada em cookie `HttpOnly` com `SameSite=Strict`. A coordenação altera dados administrativos, o DP consulta e o profissional tem acesso à própria conta, aos plantões vinculados e à marcação pessoal. O webhook usa verificação própria. Consulte [auth.rs](apps/api/src/auth.rs) e [auth.tsx](apps/web/src/auth.tsx).

O limite de senhas erradas fica em [attempts.rs](apps/api/src/attempts.rs), na memória de cada instância. Ele conta a tentativa antes de conferir a senha, no login e em **Alterar senha**. `users.failed_logins` e `users.locked_until` guardam só o limite da conta inteira: `locked_until` marca o fim da janela aberta pela primeira senha errada. O teste `login_limits` cobre o fluxo.

| Método e rota | Contrato essencial |
| --- | --- |
| `GET /api/time?day=AAAA-MM-DD` | Plantões da data e jornadas abertas. O perfil profissional vê somente as suas alocações e marcações. |
| `POST /api/time/checks/{id}` | O profissional vinculado pode enviar uma leitura por entrada e saída em até dois minutos. Aceita `status` igual a `located` com latitude, longitude e accuracy, ou `denied` e `unavailable`. Uma mudança de referência invalida verificações pendentes. |
| `GET /api/time/alerts?day=AAAA-MM-DD` | Coordenação e DP. Inclui plantões que interceptam o dia e já atingiram a condição de alerta. |
| `GET/PUT /api/time/alerts/whatsapp` | Apenas coordenação. O GET retorna destino mascarado, modelo, estado, revisão e histórico. O PUT recebe `revision`, `key`, `enabled` e `authorized`. A chave associa a autorização ao destino e à configuração. |
| `POST /api/time/alerts/{id}/review` | Coordenação. Recebe versão, tipo de alerta, ID da primeira entrada ou zero, nota e indicação de falta. Uma mudança de situação ou repetição retorna 412. |
| `POST /api/time/{id}/punch` | Exclusivo do profissional vinculado. Recebe `version`, `action` (enter, pause, resume, exit) e `period_id` (último ID visível ao entrar ou ID aberto nas demais ações). |
| `POST /api/time/{id}/manual`, `POST /api/time/periods/{id}/void` | Coordenação. Lançamento com versão do plantão, profissional e horários locais, ou anulação por ID do período. Ambos exigem `reason`. |
| `GET /api/payroll?month=AAAA-MM` | DP e coordenação. Uma linha por profissional e plantão. Lacunas são calculadas na linha prevista considerando todos os substitutos. |
| `GET/POST /api/catalog/{kind}`, `PUT /api/catalog/{kind}/{id}` | `kind` é `professionals` ou `locations`. Campos: `name` e, conforme o tipo, `phone`, `role` ou `address`. |
| `GET /api/shifts/today` | Devolve os plantões que interceptam o dia operacional, com horários para exibição. |
| `GET /api/coverage`, `GET /api/coverage/history` | Fila por início e últimas 100 substituições, respectivamente. A fila consulta a versão atual, até o fim da ocorrência. |
| `PUT /api/coverage/{id}` | Recebe `version` e `open` para abrir ou cancelar um pedido manual. Incrementa a versão. Enquanto o pedido estiver aberto, o envio pelo WhatsApp fica bloqueado. |
| `GET /api/coverage/{id}/candidates?version=N` | Exclui o profissional previsto e quem tem outra alocação sobreposta. O filtro opcional de função é aplicado no painel. |
| `POST /api/coverage/{id}/assign` | Recebe `version` e `professional_id`. Bloqueia profissional e plantão, revalida sobreposição, registra a troca e incrementa a versão. Aqui um conflito de horário retorna 409 sem opção de ignorar. |
| `GET /api/shifts/week?start=AAAA-MM-DD` | `start` deve ser uma segunda-feira. Aceita `professional_id` e `location_id`. Linhas sem alocação podem ter `id: null`. O frontend agrupa por profissional e divide o período entre as células. |
| `POST /api/shifts`, `PUT /api/shifts/{id}` | Recebem `professional_id`, `location_id`, `starts_at`, `ends_at` no formato `AAAA-MM-DDTHH:MM`. Edição inclui `version`. Sobreposições podem ser reconhecidas por `acknowledged_conflicts`. |
| `DELETE /api/shifts/{id}?version=N` | Exclui a versão indicada após a confirmação no painel. |
| `POST /api/shifts/{id}/copies` | Recebe `dates`, `version`, `weekly` e, se aplicável, chaves em `acknowledged`. A UI calcula as datas até o limite final; o backend valida e grava o lote. |
| `PUT /api/shifts/{id}/future` | Recebe versão, novos dados e `confirmation`. Primeira chamada produz prévia; a seguinte devolve a prévia para confirmar o lote. |
| `DELETE /api/shifts/{id}/future` | Corpo JSON com `version` e `confirmation`. A prévia é uma lista de ocorrências. A confirmação precisa corresponder ao conjunto vigente. |
| `POST /api/shifts/{id}/confirmation` | Corpo com `version`, `phone` e `authorized`. Envia para o telefone conferido no cadastro. Resposta `202` indica aceite da solicitação pela API da Meta. |
| `GET /webhooks/whatsapp`, `POST /webhooks/whatsapp` | GET responde ao desafio de verificação; POST valida assinatura e processa eventos do número remetente configurado. |
| `POST /webhooks/wppconnect/{token}` | Eventos do wppconnect-server. Exige `WHATSAPP_PROVIDER=wppconnect` e o token de `WPPCONNECT_WEBHOOK_TOKEN`. Processa `onack` e `onmessage` da sessão configurada. |
| `GET /api/presence?day=`, `GET /api/presence/{id}/photo`, `POST /api/presence/{id}/decision`, `POST /api/shifts/{id}/presence` | Escrita em Ponto. Lista os plantões do dia com o último pedido, devolve a foto, registra a decisão (`confirm`, `note`) e envia um pedido (`version`, `authorized`). |
| `GET/PUT /api/whatsapp/presence` | Módulo WhatsApp. Consulta e altera o pedido automático (`enabled`, `authorized`, `revision`). |
| `GET/POST /api/whatsapp/session` | Apenas coordenação. O GET retorna o provedor em uso, se está configurado e, no wppconnect, o estado da sessão e o código QR durante o pareamento. O POST inicia a sessão no wppconnect-server. |

**Interpretação dos retornos.** Nas operações de escala, `409` pode ser um fluxo normal de prévia ou conflito. O formato da resposta é específico de cada rota. `412` indica referência desatualizada e `422` aparece em validações de negócio. No envio de WhatsApp, `409` também cobre solicitação já existente, telefone alterado ou plantão que mudou/já começou. Consulte a mensagem do backend antes de sugerir uma nova tentativa.

## WhatsApp — estado real da integração

**Preparação do piloto em 12/12/2026.** O [guia de primeiro cadastro](docs/whatsapp-business.md) inclui os modelos em JSON e o diagnóstico `homecare-api check-whatsapp`. A opção `--meta` faz consultas de leitura com `WHATSAPP_BUSINESS_ACCOUNT_ID` e `WHATSAPP_APP_ID`, sem abrir o banco ou o servidor. Na consulta ao domínio público, a verificação GET com `hub.mode=subscribe` devolveu HTTP 503 com a mensagem de configuração pendente do HOMECARE. O ambiente local é independente do Dokploy. Não houve publicação, cadastro na Meta ou envio real nesta etapa.

**Feito.** A API monta um template em `pt_BR` com início e término, dois botões de resposta rápida e token de correlação. A solicitação é reservada no banco antes do envio HTTP. O webhook verifica `X-Hub-Signature-256` com HMAC-SHA256 sobre o corpo original e confere o ID do número da empresa. O aceite ou a recusa exige token e remetente correspondentes, versão atual do plantão e horário anterior ao início. Texto livre não dispara esses dois estados. A grade consulta atualizações a cada 20 segundos enquanto houver solicitações abertas na semana exibida.

| Estado | Como interpretar |
| --- | --- |
| Sem registro | Nenhuma solicitação para a versão atual. |
| `pending` | Tentativa reservada. Uma falha de rede depois de aberta a conexão pode deixar o resultado indefinido. Não disparar novamente de forma automática. Se a conexão com a Meta nem chega a abrir, o registro vai direto para `failed`. |
| `sent` / `delivered` | Envio aceito ou entregue. O retorno de leitura também é mostrado como entregue. |
| `confirmed` / `declined` | O profissional acionou o botão de aceite ou recusa. Falta de resposta não constitui falta. |
| `failed` | Falha registrada. O painel permite nova tentativa para a versão, com novo token. |

**Dependências externas em aberto.** Configurar a conta remetente, o modelo aprovado, o callback HTTPS, a assinatura do campo `messages` e um destinatário autorizado para o piloto. As seis variáveis de confirmação estão no [.env.example](.env.example): `WHATSAPP_GRAPH_VERSION`, `WHATSAPP_PHONE_NUMBER_ID`, `WHATSAPP_ACCESS_TOKEN`, `WHATSAPP_APP_SECRET`, `WHATSAPP_VERIFY_TOKEN` e `WHATSAPP_TEMPLATE`. Os valores reais pertencem ao ambiente privado do backend. O proxy do Vite só encaminha `/api`; a exposição externa pretendida é **somente** de `/webhooks/whatsapp` via HTTPS. A sessão de implementação usou um provedor simulado e nenhum telefone real recebeu mensagem. [Procedimento e texto do modelo](README.md#ativar-a-conta-da-empresa)

**Limites operacionais.** O envio exige ação da coordenação por ocorrência. A autorização de contato é declarada no formulário a cada envio. Ainda falta gestão persistente de opt-in/opt-out. O código não agenda lembretes nem concilia automaticamente envios indefinidos. A recusa válida aparece na fila de Coberturas sem disparar ofertas aos candidatos. Não há geolocalização nem foto nesse fluxo. O template atual leva apenas os horários, sem nome ou endereço do paciente.

### Provedor não oficial (wppconnect-server)

Em **14/12/2026** foi adicionado um segundo provedor, escolhido por `WHATSAPP_PROVIDER=wppconnect`. O padrão continua sendo a API oficial. [Guia de configuração](docs/whatsapp-wppconnect.md).

- **Envio.** `Route` em [whatsapp.rs](apps/api/src/whatsapp.rs) decide entre o template da Meta e o texto livre. A reserva no banco, os estados e as novas tentativas são os mesmos.
- **Identificador.** `message_id` guarda só o trecho final do ID da mensagem, porque o WhatsApp alterna o identificador da conversa entre telefone e LID de um evento para outro.
- **Resposta.** Sem botões, o profissional digita **1** ou **2**. A resposta em cima do pedido identifica o plantão pelo `message_id`. A resposta solta só vale com um único pedido em aberto para o número. Remetentes em LID são resolvidos pelo endpoint `contact/pn-lid` do serviço.
- **Webhook.** O serviço não assina os eventos. A proteção é o token no caminho, comparado em tempo constante, e a conferência do nome da sessão.
- **Pendente.** Envio e resposta reais com um chip pareado. Os testes usam um serviço HTTP simulado.

### Avisos de ponto pelo WhatsApp

O envio automático para a coordenação é independente do envio manual de confirmações aos profissionais. A primeira ativação exige `WHATSAPP_ALERT_PHONE`, as credenciais do provedor em uso e autorização na página **WhatsApp**. O servidor começa com o canal desativado. A tarefa roda dentro da API HTTP. Os comandos de administração de usuários não iniciam envios.

As tentativas são persistidas antes da chamada HTTP e passam por nova verificação de situação e autorização. Conferir um alerta interrompe seu envio pendente. Confirmar uma falta cria uma etapa própria quando o plantão ainda está na janela de uma hora após o encerramento. O webhook assinado usa o identificador da mensagem ou o token da tentativa para atualizar o histórico. Não reenviar avisos incertos sem conciliar o resultado com o provedor.

## Validação e cobertura de testes

Na revisão de integração, os 14 testes Rust, Clippy e os builds do painel e da API passaram. Os [testes de avisos](apps/api/src/whatsapp/notifications/tests.rs) usam um servidor HTTP local para verificar concorrência, autorização, transições, pausa, falhas transitórias e retornos assinados. No Chromium, a ativação, o histórico com dados simulados, a pausa e a restrição do DP foram conferidos com credenciais fictícias em banco temporário. O piloto real permanece pendente.

Em **12/12/2026**, os sete testes Rust passaram com PostgreSQL 17 isolado. O novo teste de cobertura inclui recusa, virada da noite, horários consecutivos, conflito surgido após consulta, atribuição concorrente, manutenção da série, pedido manual, cancelamento, restrição de perfil e histórico após excluir o plantão. Clippy e build web passaram. No Chromium, com dados fictícios, foram verificados o pedido manual, a sinalização semanal, a escolha no celular, o histórico e a consulta do DP. A validação não incluiu implantação nem envio real de WhatsApp.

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
| 2. Acesso e operação | Login e perfis de coordenação e DP já existem. A coordenação gerencia usuários na tela **Usuários** (`GET/POST /api/users`, `PUT /api/users/{id}`: criar, editar, trocar perfil, redefinir senha, desativar) e ninguém consegue desativar o próprio usuário nem mudar o próprio perfil. Quem gerencia usuários só alcança contas com acesso igual ou menor que o seu e só libera níveis que tem (`CurrentUser::manages` em [auth.rs](apps/api/src/auth.rs), teste `access_ceiling`). Qualquer perfil troca a própria senha em **Alterar senha** (`POST /api/auth/password`), o que encerra as outras sessões dele. O primeiro usuário ainda nasce pela linha de comando. Falta perfil de administração, exclusão definitiva de usuário, permissões próprias do DP quando houver pré-folha, trilha de alterações e o ensaio do [backup](docs/backup.md) com um arquivo da produção. Definir ambiente de implantação e proteção de dados. | Necessário para passar do painel local com dados fictícios a uma operação administrativa multiusuário. Avaliar retenção das confirmações hoje sujeitas a exclusão em cascata. |
| 3. Cobertura | Faltam vagas sem alocação inicial, responsável pelo acompanhamento, pendências expiradas e oferta aos candidatos. | Medir o tempo até resolver cada pedido e permitir a troca parcial planejada. |
| 4. Lembretes e ponto | Planejar lembretes, contingência sem conexão, múltiplos intervalos e comprovante conforme o registrador escolhido. | Validar o registrador oficial, a política de retenção dos resultados de localização e o piloto em aparelhos reais. |
| 5. Pré-folha | Obter regras por vínculo e modelo de importação da contabilidade. Implementar aprovação, fechamento e reabertura. | Conferir uma competência em paralelo com a contabilidade, incluindo a troca noturna e a virada de mês. |
| 6. Expansão posterior | Faturamento interno e estoque central implementados. NFS-e e recebimentos com Asaas limitados ao ambiente de testes. Faltam homologação externa, produção, estornos, estoque por local, lotes, validade, pesquisa de preços e quadro de tarefas. | Validar o emissor, os parâmetros tributários e a plataforma de cobrança com a empresa. |

Permanecem pendentes a importação de escalas, o piloto de avisos de ponto com a conta da empresa e o fechamento de folha completo. Autenticação, tratamento trabalhista e conformidade do ponto eletrônico não foram homologados. O frontend hoje não dispõe de páginas independentes por URL nem de suíte de testes de interface.

### Validação de ponto e pré-folha

Os [testes de jornada](apps/api/src/tests/attendance.rs) passaram com PostgreSQL 17 isolado, totalizando 12 testes da API após a inclusão dos alertas e da geolocalização. O plantão das 19h às 7h manteve Ana na previsão, com seis horas realizadas por Ana e seis por Bruno. Também foram verificados controle de acesso, dupla entrada, sobreposição, anulação, lacuna parcial, proteção da escala e intervalo atravessando competências. O navegador foi testado com dados fictícios nos três perfis, incluindo marcações pessoais no celular e exportação CSV pelo DP.

Em 12/12/2026, os testes cobriram a precisão na borda do raio, a mudança de referência após a marcação, tentativa duplicada, conferência de possível falta e atualização após entrada de substituto. Em Chromium com localização simulada foram validados o cadastro, os resultados dentro e fora do raio, a permissão negada sem impedir a saída, o atalho em Hoje, a confirmação de falta e as restrições do DP. Clippy e os builds da API e da interface passaram. Não houve implantação nem coleta em aparelho real.
