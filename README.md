# Homecare

MVP de escala, confirmação pelo WhatsApp, coberturas, registro de jornada, pré-folha em horas, faturamento e estoque. Consulte o [comparativo com o mercado](docs/comparativo-mercado.md) e o [guia de continuidade](CONTINUIDADE.md).

## Painel

[Início](docs/previas/inicio.png) · [Tema escuro](docs/previas/inicio-escuro.png) · [Início no celular](docs/previas/inicio-celular.png) · [Login](docs/previas/login.png) · [Plantões de hoje](docs/previas/hoje.png) · [Escala semanal](docs/previas/semana.png) · [Painel no celular](docs/previas/celular.png)

A aba **Início** mostra as pendências disponíveis para o seu perfil. Abra uma delas para conferir a lista correspondente. O gráfico semanal conta cada plantão nos dias em que ele ocupa a escala. O total da semana conta cada plantão uma única vez. Profissionais continuam entrando diretamente em **Meu ponto**.

Escolha **Claro**, **Escuro** ou **Sistema** no login ou no menu do avatar. O navegador guarda a escolha neste dispositivo. A opção Sistema acompanha as mudanças de aparência do dispositivo.

No topo, escolha a seção e depois o módulo. O botão **+** abre os formulários de criação disponíveis para o seu perfil. A lupa abre a busca de módulos (Ctrl + K ou ⌘ + K), a engrenagem abre Integrações e o sino mostra os alertas de ponto. Use o avatar para alterar a senha ou sair. Cada perfil vê apenas os módulos que pode acessar. As capturas usam dados fictícios.

## Central de Integrações

Abra **Configurações → Integrações** para conectar WhatsApp, Asaas e eSocial e ajustar os serviços de mapas e endereços. Crie uma chave de proteção, guarde uma cópia privada e use **Configurar** e **Testar conexão** em cada serviço. As alterações se aplicam às novas operações sem reiniciar a API. Acompanhe [os envios e as alterações](docs/integracoes.md) e confira a [prévia da Central](docs/previas/integracoes.png).

## Faturamento

A coordenação acessa [Faturamento](docs/previas/faturamento.png) no grupo **Gestão**. O controle manual está disponível com ou sem conector. A ativação do Asaas em produção exige confirmação explícita na Central.

1. Em **Nova cobrança**, informe o pagador, a descrição, o valor em reais e o vencimento. Use vírgula para os centavos. O vínculo com um local é opcional.
2. Confira o mês de vencimento, a situação e a busca. O total do mês soma cobranças a vencer, vencidas e recebidas. O vencimento considera a data em São Paulo. O recebimento de um título em outro mês continua vinculado ao mês de vencimento.
3. Use **Dar baixa** para registrar o recebimento integral e a data efetiva. Use **Cancelar** com o motivo para invalidar uma cobrança em aberto. As duas ações encerram o registro. Consulte o responsável e as datas em **Histórico**.
4. **Exportar CSV** baixa os registros da lista filtrada, inclusive cancelamentos visíveis e seus valores originais. Para somar recebimentos, filtre por **Recebida** antes de exportar.

### NFS-e e baixa automática

Abra **Faturamento → Área de testes**, crie uma cobrança fictícia e selecione **NFS-e e baixa automática**. O rascunho fica disponível mesmo sem credenciais. O conector do Asaas Sandbox solicita notas de serviço no padrão nacional para Porto Alegre e acompanha recebimentos integrais de Pix e boleto após o vínculo inicial. A [configuração e os testes](docs/faturamento-testes.md) detalham a preparação do emissor, da cobrança e do webhook.

O piloto tem totais e CSV separados. A operação normal continua manual. O sistema não emite notas reais, não envia cobranças e não movimenta dinheiro. Pagamentos parciais, estornos automáticos e importação de extratos ficam para outra etapa.

## Estoque

Em **Gestão → Estoque**, a coordenação acompanha o estoque central. [Ver materiais](docs/previas/estoque.png) · [Ver histórico no celular](docs/previas/historico-estoque.png)

1. Em **Novo material**, escolha o nome, a unidade, o saldo inicial e o mínimo. O controle usa quantidades inteiras na unidade cadastrada. Um saldo inicial positivo gera a primeira entrada no histórico.
2. Em **Movimentar**, escolha entrada ou saída, informe quantidade e motivo e confira o saldo projetado. O local opcional identifica a origem ou o destino da movimentação. Cada material tem um saldo central único.
3. **Histórico** mostra as 100 movimentações mais recentes do material, com horário de São Paulo, responsável, motivo e saldo após cada operação. Se o saldo mudar em outra sessão, reabra a movimentação com o dado atualizado.
4. O filtro **Precisam de reposição** inclui materiais com saldo menor ou igual ao mínimo, inclusive sem estoque. **Exportar CSV** respeita o filtro e a busca. Os totais no painel contam tipos de material no cadastro inteiro.

O painel não controla lotes, validade, compras automáticas ou saldos separados por local. As unidades são independentes e não há conversão de caixas em unidades.

## Ponto e pré-folha

Versão inicial para conferência interna. O sistema ainda não foi homologado como registrador oficial. A pré-folha apresenta durações para o DP. Os valores, o fechamento e os pagamentos ficam em [Gestão → Folha](docs/folha.md), com permissão própria.

1. **Coordenação.** Cadastre o profissional, atribua um plantão e acesse **Usuários → Novo usuário**. Escolha **Profissional** e vincule o cadastro correto. Cada profissional pode ter um login ativo. O vínculo é feito no painel.
2. **Profissional.** Entre com o login individual. Em **Meu ponto**, confira o local e o horário antes de registrar a entrada. Use **Iniciar intervalo**, **Registrar retorno** e **Registrar saída** conforme a jornada. As marcações usam o relógio do servidor. Cada período admite um intervalo opcional. A entrada fica disponível no dia de início, até o término previsto, em plantões atribuídos sem pedido de cobertura. Jornadas abertas continuam visíveis após a virada do dia. Em caso de falha de conexão, atualize a tela para conferir o resultado.
3. **Coordenação.** Em **Ponto**, escolha a data do plantão. Use **Lançar período** para registrar uma jornada já realizada, com os horários reais, o profissional e uma justificativa. Se Ana trabalhou das 19h à 1h e Bruno da 1h às 7h, registre os dois períodos no mesmo plantão. A escala original permanece disponível. Para corrigir um erro, use **Anular** com justificativa e lance o período correto. O original continua no histórico.
4. **DP ou coordenação.** Em **Ponto e pré-folha → Pré-folha**, escolha o mês e expanda o nome de cada profissional. Confira jornadas abertas e trechos de turnos encerrados sem marcação. **Exportar CSV** baixa as linhas dos profissionais filtrados, uma por plantão e pessoa, em UTF-8 com separador `;`. O layout é de conferência e ainda precisa ser conciliado com o arquivo da contabilidade.

O mês segue o fuso de São Paulo. A apuração divide jornadas e intervalos na fronteira entre competências. A previsão inclui plantões futuros. Somente períodos encerrados e válidos entram nas horas trabalhadas, descontado o intervalo registrado. Um intervalo declarado não gera lacuna de cobertura. As horas sem registro indicam necessidade de conferência e não classificam faltas. O painel de ponto atualiza a cada 20 segundos. Na pré-folha, use **Atualizar** após novos lançamentos.

[Meu ponto](docs/previas/meu-ponto.png) · [Registro de jornada](docs/previas/ponto.png) · [Pré-folha](docs/previas/pre-folha.png)

## Folha

Em **Gestão → Folha**, selecione a competência. Use **Definir valores** para configurar CLT, PJ ou autônomo por hora, plantão ou mês. Confira os lançamentos e envie o CSV para validação contábil. O fechamento preserva os valores e libera o registro de pagamentos. Em **Ver valores**, imprima o demonstrativo individual ou salve em PDF.

Consulte o [guia da Folha](docs/folha.md) antes de usar valores reais. Ele explica as hipóteses das estimativas de 2026, as rubricas manuais e o envio de XML assinado ao eSocial. A integração ainda precisa de homologação com certificado.

[Folha mensal](docs/previas/folha.png) · [Pagamentos](docs/previas/folha-pagamentos.png) · [Holerite](docs/previas/folha-holerite.png) · [Exemplo em PDF](docs/previas/holerite-exemplo.pdf)

## Geolocalização e alertas de ponto

### Conferência de localização

1. Em **Locais de atendimento → Editar**, a coordenação pode ativar **Conferir localização na entrada e na saída**. Informe a latitude, a longitude e o raio em metros. Se estiver no local, use **Usar minha posição atual** e confira a precisão antes de salvar. A opção começa desligada. O raio sugerido de 150 m é ajustável.
2. Em **Meu ponto**, o profissional registra a entrada ou saída normalmente. Após a gravação, tem dois minutos para selecionar **Verificar localização**. O navegador pede permissão para obter uma posição. Em celular, use o painel por HTTPS. A verificação é opcional e pontual, sem rastreamento em segundo plano.
3. O profissional e a coordenação veem o resultado na marcação. O servidor considera a precisão informada pelo dispositivo. Se a área de precisão cruza a borda do raio, aparece **Precisão insuficiente**. Fora do raio, recusa de permissão ou indisponibilidade não invalidam o horário nem provocam descontos.

O cadastro guarda as coordenadas de referência do **local de atendimento**. A API usa a posição enviada pelo profissional apenas durante a comparação e guarda o resultado, o raio, a precisão estimada e dados de controle da verificação. O DP não recebe as coordenadas de referência nem os resultados individuais. A posição informada pelo dispositivo é um indício sujeito a erro. A conferência não comprova presença por si só.

### Alertas de atrasos e faltas

Abra **Ponto e pré-folha → Alertas** ou use o aviso em **Plantões de hoje**. A lista considera os plantões que passam pela data selecionada em São Paulo, inclusive os noturnos. As telas consultam o servidor a cada 20 segundos enquanto abertas. A coordenação pode ativar os [avisos pelo WhatsApp](#avisos-de-ponto-pelo-whatsapp).

| Situação | Critério inicial |
| --- | --- |
| Entrada pendente | Passaram 10 minutos do início sem entrada válida. |
| Possível falta | Passaram 60 minutos sem entrada e o plantão ainda está no horário previsto. |
| Entrada em atraso | A primeira entrada válida ocorreu no limite de atraso ou depois dele. Uma substituição mostra quem entrou e quem estava previsto. |
| Encerrado sem entrada | O horário previsto terminou sem registro válido, mesmo em turnos curtos. |
| Falta confirmada | A coordenação verificou um plantão encerrado sem entrada, marcou a confirmação e justificou. |

Os dois limites são configuráveis por local em **Locais**. Mudanças recalculam a lista também em datas anteriores. Recusas e pedidos manuais sem entrada são tratados em **Coberturas** durante o turno e ficam fora dos alertas de falta. A coordenação usa **Conferir** para registrar a providência. O DP consulta. Uma mudança de etapa, versão do plantão ou primeira entrada pode gerar outra pendência. A lista mostra o estado atual da escala, sem histórico completo de etapas. A conferência não muda a pré-folha.

[Configurar local](docs/previas/configurar-local.png) · [Localização no celular](docs/previas/localizacao-ponto.png) · [Alertas do dia](docs/previas/alertas.png)

## Provedor do WhatsApp

Escolha o provedor em **Configurações → Integrações → WhatsApp**. A variável `WHATSAPP_PROVIDER` define o padrão do servidor. Confirmações de plantão e avisos de ponto usam o mesmo provedor.

| Valor | Como funciona | Guia |
| --- | --- | --- |
| `meta` (padrão) | API oficial da Meta, com modelos aprovados, botões e webhook assinado. | [WhatsApp Business](docs/whatsapp-business.md) |
| `wppconnect` | Serviço [wppconnect-server](https://github.com/wppconnect-team/wppconnect-server) com um número pareado por código QR. Texto livre e resposta digitada, sem cadastro na Meta. Não oficial: o número pode ser bloqueado. | [wppconnect-server](docs/whatsapp-wppconnect.md) |

No painel, a página **WhatsApp** (menu Gestão, perfil de coordenação) mostra o provedor em uso, a conexão do número no caso do wppconnect e a ativação dos avisos de ponto.

As duas seções abaixo descrevem a ativação pela API oficial. Com `wppconnect`, a operação no painel é a mesma e a configuração segue o guia próprio.

## Avisos de ponto pelo WhatsApp

**Primeiro cadastro da empresa** — siga o [guia de configuração do WhatsApp Business](docs/whatsapp-business.md) para criar a conta, cadastrar o número, preparar o webhook e testar sem enviar mensagens.

O envio automático começa **desativado**. Esta versão avisa um número individual da coordenação. O painel de alertas continua funcionando mesmo sem conta da Meta ou com o envio pausado.

1. Configure o remetente, o token de acesso, a versão da Graph API, o segredo do aplicativo e a verificação do webhook como descrito em [Ativar a conta da empresa](#ativar-a-conta-da-empresa). O fluxo reutiliza o callback assinado de mensagens.
2. No WhatsApp Manager, solicite a aprovação de um modelo de texto em `pt_BR`, sem botões, com três variáveis posicionais no corpo. Sugestão de nome e texto para o piloto em `alerta_ponto`.

   > Alerta de ponto do plantão {{1}}, com início previsto em {{2}} (São Paulo). {{3}}. Consulte Ponto → Alertas no Homecare.

   Use como exemplos `42`, `14/12/2026 07:00` e `Entrada pendente`. O modelo de aceite e recusa dos profissionais é separado. Consulte o [exemplo de envio da Meta](https://www.postman.com/meta/whatsapp-business-platform/request/o65u5m5/send-message-template-text).
3. No ambiente privado do servidor, defina `WHATSAPP_ALERT_PHONE` com o número autorizado da coordenação, incluindo `+`, DDI, DDD e número. Defina `WHATSAPP_ALERT_TEMPLATE` com o nome do modelo aprovado. Reinicie a API. Os campos estão em [.env.example](.env.example).
4. Em **WhatsApp → Avisos de ponto para a coordenação**, confira os últimos quatro dígitos e o modelo, selecione **Ativar avisos** e confirme a autorização do destinatário. Para interromper novos envios, use **Pausar avisos**. A alteração do remetente, do destino, do modelo ou do segredo exige ativação para a nova configuração.
5. Para o piloto, acompanhe um plantão de teste após a ativação. Consulte **Ver detalhes** para conferir as últimas 20 tentativas. “Enviado” indica aceite da API da Meta. “Entregue” depende do retorno do webhook. O DP vê o estado do aviso na linha do alerta e não gerencia o canal.

**Quando há envio.** A API verifica os eventos mesmo com o navegador fechado, em lotes de até 20, com pausa de 20 segundos entre ciclos. Cada etapa atual pode gerar um aviso. A entrada pendente pode evoluir para possível falta, entrada em atraso ou encerramento sem entrada. Uma conferência comum encerra o aviso pendente. Uma falta confirmada pela coordenação é uma etapa distinta. O servidor verifica o estado novamente antes da chamada externa. Avisos já encaminhados podem chegar após uma mudança.

**Limites.** Só entram etapas iniciadas após a ativação, com até uma hora de idade e até uma hora após o fim do plantão. A API não envia o histórico ao ser ativada. Uma interrupção prolongada pode deixar alertas apenas no painel. A mensagem inclui número do plantão, início e situação. Ficam de fora nomes, endereço, coordenadas e notas de conferência.

**Falhas.** Se a conexão nem se estabelecer ou se a Meta responder HTTP 429, o servidor pode repetir após um e cinco minutos, no máximo três tentativas no total, sempre reavaliando o alerta. Envio incerto não gera nova tentativa automática. Nesse caso, confira a entrega na conta da empresa. Uma tentativa reservada que não recebeu resposta aparece como incerta após um minuto.

[Ativação com dados fictícios](docs/previas/ativar-avisos.png) · [Histórico simulado](docs/previas/avisos-whatsapp.png)

## Coberturas

1. Em **Plantões de hoje** ou **Escala semanal**, abra um plantão salvo que ainda não terminou e selecione **Solicitar cobertura**. Confira o resumo e confirme. Para desistir de um pedido manual, reabra o plantão e selecione **Cancelar pedido de cobertura**. As duas ações invalidam confirmações anteriores e não enviam mensagens.
2. Uma recusa pelo WhatsApp já entra na fila automaticamente. Falhas de envio, silêncio ou respostas a versões anteriores ficam fora. **Plantões de hoje** destaca as pendências do dia. **Coberturas** reúne todas as semanas até o término de cada plantão. As consultas do dia e da fila são atualizadas a cada 20 segundos.
3. Em **Coberturas → Pendentes**, selecione **Substituir**. A lista exclui quem já tem plantão sobreposto e, quando há função cadastrada, inicia com **Somente a mesma função** marcado. Confirme a qualificação e a disponibilidade com o profissional antes de **Registrar substituição**. A troca vale para toda a ocorrência, preserva os demais plantões da série e deixa a nova confirmação em aberto.
4. Em **Histórico**, a coordenação e o DP consultam as últimas 100 substituições feitas por essa tela. O DP tem acesso de leitura. A edição comum de um plantão fica fora desse histórico. Editar uma ocorrência recusada invalida a recusa. Um pedido manual permanece enquanto o profissional for o mesmo e o plantão ainda não tiver terminado.

O profissional anterior permanece na escala até a troca. A substituição altera a previsão e não informa quem trabalhou. Com uma jornada já registrada, use **Ponto** para lançar a divisão entre pessoas e preservar a previsão.

## Confirmação de plantão pelo WhatsApp

Na **Escala semanal**, abra um plantão futuro já salvo e escolha **Solicitar confirmação pelo WhatsApp**. Confira o destinatário, o horário e a autorização de contato. O envio é manual por ocorrência. A escala recebe as respostas dos botões **Confirmar** e **Recusar** (ou, com o wppconnect-server, as respostas digitadas **1** e **2**) e atualiza a situação a cada 20 segundos enquanto houver solicitações em aberto na semana exibida. O aceite registra o compromisso com a escala.

### Ativar a conta da empresa

1. No WhatsApp Manager, submeta um modelo em português do Brasil com o nome configurado em `WHATSAPP_TEMPLATE`. Use duas variáveis posicionais no corpo, início e término, e dois botões de resposta rápida nesta ordem: **Confirmar**, **Recusar**. Sugestão de texto: “Seu plantão está previsto de {{1}} até {{2}} (horário de São Paulo). Você pode assumir esse plantão?” Use valores de exemplo como “14/12/2026 19:00” e “15/12/2026 07:00”.
2. No ambiente privado da API, configure os campos de WhatsApp de `.env.example`: versão da Graph API, ID do número remetente, token com permissão `whatsapp_business_messaging`, segredo do aplicativo, token de verificação escolhido pela empresa e nome do modelo aprovado. Reinicie a API. Use números com DDD para o Brasil e prefixo internacional explícito para outros países.
3. No aplicativo Meta, cadastre o callback HTTPS `https://hcare.llypedev.com.br/webhooks/whatsapp` com o token de verificação de produção. Assine o campo `messages` e vincule o aplicativo à conta WhatsApp Business remetente. O backend confere a assinatura das notificações com o segredo do aplicativo. O Vite de desenvolvimento só encaminha `/api`.
4. Faça o piloto com um destinatário autorizado. Acompanhe a entrega e a resposta na escala. Uma alteração no plantão inicia uma nova versão que pode receber outra solicitação. Após uma recusa de envio confirmada pela Meta, a coordenação pode tentar de novo. Se a resposta da rede for inconclusiva, confira o resultado na conta antes de qualquer intervenção manual.

Referências da Meta: [modelos com botões](https://developers.facebook.com/docs/whatsapp/api/messages/message-templates/interactive-message-templates/), [webhook de mensagens](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/reference/messages) e [permissão de contato](https://business.whatsapp.com/policy).

## Presença pelo WhatsApp

Com o provedor `wppconnect`, o profissional registra a entrada respondendo a um pedido com uma **foto** e a **localização em tempo real**. A API oficial ainda não carrega esse fluxo.

1. **Pedido.** Em **Ponto e pré-folha → Presença**, a coordenação seleciona **Solicitar presença** no plantão e declara a autorização do profissional. Para pedir sozinho no início de cada plantão, ative **Pedido automático** em **WhatsApp → Presença pelo WhatsApp**. O automático vale para plantões que começam depois da ativação, até 30 minutos após o início, com telefone cadastrado e sem entrada no ponto.
2. **Resposta.** O profissional envia, na mesma conversa, uma foto e a **localização em tempo real** (clipe → Localização → Localização em tempo real, 15 minutos). A ordem não importa e cada envio recebe uma confirmação. A opção "Localização atual" e links de mapa são recusados, porque deixam escolher qualquer ponto; nesse caso o profissional recebe a orientação de como enviar.
3. **Validação.** Com as duas evidências, o servidor mede a distância até a posição cadastrada em **Locais**. Dentro do raio, a entrada é registrada no ponto com o horário da última evidência e o profissional é avisado. Fora do raio, ou em local sem raio, o pedido fica em **Conferir**: a coordenação vê a foto, o mapa e a distância e escolhe **Confirmar presença** ou **Recusar**, com justificativa.
4. **Saída.** O profissional envia `SAÍDA` na conversa para encerrar a jornada aberta pelo WhatsApp. Quem tem login continua podendo usar **Meu ponto**.

**O que fica guardado.** A foto (reduzida para até 1280 px), as coordenadas, a distância e o raio usados na comparação ficam no pedido, visíveis apenas para quem tem escrita em Ponto. Diferente da conferência de localização do aplicativo, aqui a evidência é mantida. Combine isso com os profissionais antes de ativar.

**Limites.** A localização em tempo real vem do GPS do aparelho e não pode ser arrastada no WhatsApp, mas um aplicativo de localização falsa instalado no celular ainda consegue enganá-la. A foto não passa por reconhecimento facial. Fotos enviadas como documento são ignoradas. A jornada aberta pelo WhatsApp não tem intervalo. Mensagens de quem não tem pedido aberto são descartadas.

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

O painel exige login. Crie o primeiro usuário de coordenação pela linha de comando, com a API parada ou em execução. Os demais podem ser criados, editados e desativados na tela **Usuários**, visível por padrão só para a coordenação. Cada pessoa troca a própria senha em **Alterar senha**, no topo do painel. A senha é lida da entrada padrão e precisa ter pelo menos 10 caracteres.

```powershell
Read-Host "Senha" | cargo run --locked -p homecare-api -- set-user maria.silva coordenacao Maria Silva
Read-Host "Senha" | cargo run --locked -p homecare-api -- set-user joao.souza dp João Souza
cargo run --locked -p homecare-api -- disable-user joao.souza
```

| Perfil | Permissão |
| --- | --- |
| `coordenacao` | Gerencia cadastros, usuários, escala, WhatsApp, coberturas, lançamentos justificados, folha, faturamento e estoque. Consulta e exporta a pré-folha. |
| `dp` | Consulta escala, cadastros, jornadas, pré-folha e folha, incluindo valores. Sem acesso a faturamento, estoque e gestão de usuários. |
| `profissional` | Consulta os próprios plantões e registra o próprio ponto. Sem acesso aos módulos administrativos. |

A tabela mostra o acesso padrão de cada perfil. Em **Cadastros → Acessos**, quem tem acesso a **Usuários e acessos** ajusta, pessoa por pessoa, o nível em cada área: **Sem acesso**, **Consulta** ou **Edição**.

- As áreas são Escala (Plantões de hoje e Escala semanal), Coberturas, Ponto e pré-folha, Folha, Faturamento, Estoque, WhatsApp, Profissionais, Locais de atendimento e Usuários e acessos.
- Faturamento, Estoque, WhatsApp e Usuários não têm modo de consulta: o acesso é completo ou nenhum.
- A API aplica a regra a cada chamada, então a mudança vale na hora. O menu da pessoa se ajusta quando ela recarrega a página.
- Quem tem Escala, Coberturas ou Ponto sem a área de Profissionais ou de Locais continua vendo os nomes nas listas, sem telefone, endereço nem posição no mapa.
- Ninguém altera o próprio acesso. Trocar o perfil de um usuário devolve o acesso dele ao padrão do novo perfil.
- Cada pessoa gerencia apenas usuários com acesso igual ou menor que o seu, área por área, e só libera níveis que ela mesma tem. Quem tem somente **Usuários e acessos** cuida dos logins de profissionais.
- Mantenha ao menos uma pessoa com **Edição** em todas as áreas. Sem ela, o painel não consegue liberar a área que falta: repita `set-user` no servidor com um login de coordenação para devolver o acesso completo.
- Logins de profissionais continuam restritos ao próprio ponto.

Repetir `set-user` com um login existente troca a senha e o perfil, volta o acesso ao padrão do perfil, desbloqueia o usuário e encerra as sessões dele. A sessão dura 12 horas.

As senhas erradas são contadas por endereço de internet, em janelas de 15 minutos:

- **Cinco no mesmo login** bloqueiam novas tentativas nele, só a partir daquele endereço. Quem está em outra rede continua entrando.
- **Trinta somando todos os logins** bloqueiam qualquer tentativa daquele endereço até o fim da janela. Um escritório ou uma operadora de celular costuma dividir o mesmo endereço entre várias pessoas.
- **Cinquenta no mesmo login, vindas de vários endereços,** bloqueiam a conta para todos. Ela aparece como **Bloqueado** em **Usuários**.

Definir uma nova senha libera o login na hora. A resposta não revela se um login existe.

Abra [Plantões de hoje](http://127.0.0.1:5173). O Vite encaminha as chamadas em `/api` para a porta 3001. Se alterar `API_ADDR`, ajuste também o destino em `apps/web/vite.config.ts`.

## Verificar a integração

Com a API em execução, `GET /api/shifts/today` devolve uma lista JSON. Um banco recém-criado retorna `[]`. O painel distingue uma escala vazia de uma consulta com falha. A data operacional usa o fuso `America/Sao_Paulo`.

Cadastre os nomes em **Profissionais** e **Locais de atendimento**. Em **Plantões de hoje → Novo plantão**, selecione os cadastros, informe início e término e clique em **Salvar plantão**. Para um turno que atravessa a meia-noite, use a data do dia seguinte no término. O painel confirma o cadastro e atualiza a escala de hoje. Plantões futuros aparecem na lista quando o dia correspondente chegar.

Em **Profissionais**, alterne entre **Lista** e **Cards** ou filtre a equipe por função. Quem tem permissão de edição pode adicionar, trocar ou remover a foto no cadastro. O navegador aceita JPEG, PNG ou WebP de até 10 MB, recorta a imagem em um quadrado e a reduz antes do envio. A API guarda apenas o JPEG resultante. Sem foto, o card mostra as iniciais.

Nos filtros da **Escala semanal** e no formulário de **Novo plantão**, busque profissionais por nome ou função e locais por nome ou trecho do endereço, quando disponível. A foto ajuda a identificar o profissional na lista de opções e na escala. Para selecionar a data, digite dia, mês e ano ou abra o calendário pelo ícone.

[Cards da equipe](docs/previas/profissionais.png) · [Busca de profissionais](docs/previas/filtro-profissionais.png) · [Busca de locais](docs/previas/filtro-locais.png) · [Calendário](docs/previas/calendario-plantao.png) · [Calendário no celular](docs/previas/calendario-celular.png)

Em **Locais de atendimento**, quem tem permissão de edição começa na visualização **Mapa**. O mapa acompanha o tema [claro](docs/previas/mapa-locais.png) ou [escuro](docs/previas/mapa-locais-escuro.png). Selecione um nome ou marcador para destacar o local e ver o raio configurado. Pelo teclado, use **Tab** para chegar ao marcador e **Enter** ou **Espaço** para selecioná-lo. Use **Ver todos** para enquadrar os marcadores.

Use **Marcar no mapa** ou **Editar** para posicionar um local com um clique. A conferência de ponto é opcional e depende da configuração do raio. O mapa carrega imagens de `tile.openstreetmap.org`, então o navegador precisa de acesso a esse endereço. A lista fica disponível também para quem tem acesso de leitura.

No formulário do local, informe o **CEP** e, se quiser, o **Número** e use **Buscar CEP**. O painel consulta o ViaCEP (`viacep.com.br`), preenche o campo **Endereço** com rua, bairro, cidade e UF e posiciona o marcador no trecho da rua com o CEP mais próximo. O CEP e o número não são campos separados no cadastro: ficam gravados dentro do texto do endereço.

Sem CEP, **Localizar endereço no mapa** envia o texto do campo **Endereço** ao Nominatim (`nominatim.openstreetmap.org`) e posiciona o marcador no primeiro resultado. A consulta só acontece ao clicar no botão e prioriza a região de um local já marcado. Confira o endereço encontrado antes de salvar. Sem cidade no endereço, o primeiro local cadastrado pode cair em outro município.

Na tela **Plantões de hoje**, selecione um dos totais para filtrar os plantões por situação ou busque por profissional e local. Na **Linha do tempo**, o traço vertical marca a hora de São Paulo. No computador, passe o cursor sobre os horários no cabeçalho da tabela ou use as setas do teclado com a régua em foco para consultar quantos dos plantões exibidos cobrem aquele horário. As situações são calculadas pelos horários da escala e não comprovam presença.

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
| `wppconnect` (opcional) | Imagem `wppconnect/wppconnect-server`, só na rede interna, usada quando `WHATSAPP_PROVIDER=wppconnect`. |

O `Dockerfile` já define `API_ADDR=0.0.0.0:3001`, `STATIC_DIR=/srv/web` e `COOKIE_SECURE=true`. A única variável obrigatória no Dokploy é `DATABASE_URL`, com o valor de **Internal Connection URL** do serviço `homecare-db`. As variáveis `WHATSAPP_*` e `WPPCONNECT_*` são opcionais. As migrações rodam na inicialização.

O limite de senhas erradas usa o endereço que o Traefik do Dokploy acrescenta em `X-Forwarded-For`. Se outro proxy entrar na frente, como o da Cloudflare, os visitantes passam a chegar com o endereço dele. Ajuste antes a função `visitor_address` em [attempts.rs](apps/api/src/attempts.rs).

O serviço `homecare-app` está ligado ao repositório `llypeDev/hcare` no GitHub, branch `main`, com implantação automática a cada push. O build usa o `Dockerfile` da raiz.

O [CI](.github/workflows/ci.yml) roda em cada pull request e em cada push na `main`: Clippy e testes da API, build do painel e inicialização da imagem com um banco vazio. O Dokploy não espera esse resultado. Por isso a `main` é protegida: só recebe mudanças por pull request, com **API**, **Painel** e **Imagem** aprovados.

Antes de cadastrar dados reais, siga o guia de [backup e restauração](docs/backup.md).

Para criar o primeiro usuário em produção, abra **Open Terminal** no serviço `homecare-app` e rode:

```sh
printf '%s\n' 'SUA-SENHA' | homecare-api set-user seu.login coordenacao Seu Nome
```
