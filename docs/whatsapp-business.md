# Primeiro cadastro do WhatsApp Business no HOMECARE

Configure a conexão em **Configurações → Integrações → WhatsApp**. Veja a [Central de Integrações](integracoes.md). As instruções de variáveis de ambiente e do comando `check-whatsapp` abaixo se referem aos padrões do servidor. A ativação externa do número e o cadastro do webhook continuam necessários.

Este guia cobre a API oficial (`WHATSAPP_PROVIDER=meta`, o padrão). Para enviar por um número pareado, sem cadastro na Meta, siga o [guia do wppconnect-server](whatsapp-wppconnect.md).

Os avisos de ponto saem de um número da empresa e chegam a um número individual autorizado da coordenação. Mantenha **WhatsApp → Avisos de ponto para a coordenação** pausado durante o cadastro. O cadastro na Meta, a configuração no servidor e a ativação no painel são etapas separadas.

## 1. Criar o aplicativo e vincular a empresa

1. Um administrador entra no [painel de aplicativos da Meta](https://developers.facebook.com/apps/). Se for o primeiro acesso, conclui o [registro de desenvolvedor](https://developers.facebook.com/async/registration/).
2. Em **Criar aplicativo**, informe um nome como *HOMECARE Plantões* e o e-mail corporativo. Escolha o caso de uso **Conectar-se com clientes pelo WhatsApp** e selecione o portfólio empresarial correto. Crie um portfólio se a empresa ainda não tiver um. [Guia de início da Meta](https://developers.facebook.com/documentation/business-messaging/whatsapp/get-started).
3. Na configuração da API do WhatsApp, confira se a empresa já tem uma conta do WhatsApp Business (WABA) vinculada antes de criar outra. Identifique o ID do aplicativo e o ID da WABA.

## 2. Cadastrar o número remetente

- Use uma linha da empresa apta a receber SMS ou ligação. Em **WhatsApp → Configuração da API**, adicione o número e valide a posse diretamente na Meta. Separe o **ID do número** do telefone com DDI. [Cadastro do número comercial](https://developers.facebook.com/documentation/business-messaging/whatsapp/business-phone-numbers/phone-numbers).
- Se a linha já estiver em uso no celular, confira a [elegibilidade para coexistência](https://developers.facebook.com/documentation/business-messaging/whatsapp/embedded-signup/onboarding-business-app-users) antes de fazer qualquer migração. Preserve a conta existente.
- Para uma linha nova, após comprovar a posse, conclua o [registro na Cloud API](https://developers.facebook.com/documentation/business-messaging/whatsapp/business-phone-numbers/registration) com o endpoint `POST /{PHONE_NUMBER_ID}/register`. Guarde o PIN de duas etapas no cofre da empresa. Confira se o número de produção está conectado e se há pendências de cobrança ou de verificação no painel da empresa.
- Cadastre um usuário do sistema com acesso aos ativos necessários e gere o token do aplicativo para uso no backend. Os envios usam `whatsapp_business_messaging`. A consulta administrativa opcional exige `whatsapp_business_management`. Confira o [procedimento de tokens da Meta](https://developers.facebook.com/documentation/business-messaging/whatsapp/get-started).

## 3. Preparar os modelos

Use o WhatsApp Manager da mesma conta remetente. Os arquivos trazem o corpo, os exemplos e os botões para preencher no painel ou usar na [API de modelos](https://developers.facebook.com/docs/graph-api/reference/whats-app-business-account/message_templates/). A categoria proposta é `UTILITY`, sujeita à análise da Meta. Os dois modelos têm aprovações independentes.

| Arquivo | Finalidade | Campos em ordem |
|---|---|---|
| [alerta_ponto.json](whatsapp/alerta_ponto.json) | Avisar a coordenação em `pt_BR` | ID do plantão, início em São Paulo e situação do ponto. Somente corpo de texto. |
| [confirmacao_plantao.json](whatsapp/confirmacao_plantao.json) | Solicitar confirmação manual ao profissional em `pt_BR` | Início e término. Botões **Confirmar** e **Recusar** nessa ordem. |

Aguarde a aprovação de `alerta_ponto` para o piloto de alertas. Os modelos usam exemplos fictícios e dispensam nome, endereço e localização do paciente.

## 4. Configurar o servidor e o webhook

Use o ambiente privado de **Homecare → homecare-app** no Dokploy. Preserve o `DATABASE_URL` existente. O arquivo local `.env` permanece na máquina de desenvolvimento. O [arquivo de exemplo](../.env.example) contém apenas as chaves e os padrões. Mantenha tokens, segredo do aplicativo, PIN e códigos recebidos fora do chat, do Git e do frontend.

| Variável | Origem ou valor |
|---|---|
| `WHATSAPP_GRAPH_VERSION` | `v27.0`, conforme o [versionamento da Meta](https://developers.facebook.com/docs/graph-api/guides/versioning) |
| `WHATSAPP_PHONE_NUMBER_ID` | ID numérico da linha remetente na configuração da API |
| `WHATSAPP_ACCESS_TOKEN` | Token do usuário do sistema autorizado |
| `WHATSAPP_APP_SECRET` | Segredo do aplicativo na Meta, usado para conferir a assinatura dos eventos |
| `WHATSAPP_VERIFY_TOKEN` | Valor aleatório exclusivo de produção, gerado no cofre da empresa e repetido no cadastro do webhook |
| `WHATSAPP_ALERT_PHONE` | Destino autorizado da coordenação com `+`, país, DDD e número, diferente do remetente |
| `WHATSAPP_ALERT_TEMPLATE` | `alerta_ponto` ou o nome aprovado para avisos |
| `WHATSAPP_TEMPLATE` | `confirmacao_plantao` para solicitações manuais |
| `WHATSAPP_BUSINESS_ACCOUNT_ID` | ID da WABA, usado somente pelo diagnóstico online |
| `WHATSAPP_APP_ID` | ID do aplicativo, usado somente pelo diagnóstico online |

Aplique as variáveis no serviço que estiver executando a versão com os alertas. Reinicie a API. No [cadastro de webhooks](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/create-webhook-endpoint), use o token de verificação de produção e o endereço abaixo.

```text
https://hcare.llypedev.com.br/webhooks/whatsapp
```

O GET inicial deve devolver o desafio da Meta. Se o HOMECARE retornar HTTP 503 com integração pendente, confira se o serviço carregou `WHATSAPP_VERIFY_TOKEN`. Para HTTP 403, confira o modo e o token. Evite registrar parâmetros da URL nos logs do proxy. Assine o campo `messages` e confira o [vínculo do aplicativo à WABA](https://developers.facebook.com/documentation/business-messaging/whatsapp/reference/whatsapp-business-account/subscribed-apps-api). O POST precisa chegar com o corpo original e a assinatura `X-Hub-Signature-256`.

## 5. Conferir antes de ativar

No terminal privado do contêiner atualizado, o primeiro comando confere o formato dos campos dos alertas. O segundo usa o token configurado em consultas GET à Meta.

```sh
homecare-api check-whatsapp
homecare-api check-whatsapp --online
```

Na máquina de desenvolvimento, use `cargo run --locked -p homecare-api -- check-whatsapp` e acrescente `--online` apenas para consultar a conta. A forma antiga `--meta` continua aceita. O comando dispensa banco de dados. Pendências retornam código de saída diferente de zero e os valores das variáveis permanecem ocultos.

O diagnóstico online confere o remetente conectado na WABA, se o destino difere do remetente, o vínculo do aplicativo e o modelo de alertas aprovado com três variáveis. Ainda é preciso confirmar no painel da Meta o webhook, a assinatura de `messages`, a permissão de envio e as condições da conta. O diagnóstico não dispara mensagens nem ativa o canal.

Com a autorização da coordenação e uma janela definida para o piloto, confira o final do telefone em **WhatsApp → Avisos de ponto para a coordenação**. **Ativar avisos** habilita os próximos alertas elegíveis da operação. Acompanhe **Ver detalhes** até receber o estado **Entregue**. Se necessário, use **Pausar avisos**. Consulte o [funcionamento dos avisos](../README.md#avisos-de-ponto-pelo-whatsapp).
