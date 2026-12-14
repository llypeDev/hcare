# WhatsApp pelo wppconnect-server (sem a API oficial)

Configure a conexão em **Configurações → Integrações → WhatsApp**. Veja a [Central de Integrações](integracoes.md). As instruções de variáveis de ambiente e do comando `check-whatsapp` abaixo se referem aos padrões do servidor. A ativação externa do número e o cadastro do webhook continuam necessários.

Alternativa ao [cadastro na Meta](whatsapp-business.md). O HOMECARE conversa por HTTP com um serviço [wppconnect-server](https://github.com/wppconnect-team/wppconnect-server), que mantém uma sessão do WhatsApp Web em um Chromium e usa o [WA-JS](https://wppconnect.io/wa-js/) por baixo. O número remetente é pareado por código QR, como qualquer dispositivo conectado.

**Antes de adotar.** Esse caminho não é oficial e contraria os termos do WhatsApp. O número pode ser bloqueado sem aviso e uma atualização do WhatsApp Web pode interromper os envios até sair uma versão nova do wppconnect-server. Use um chip dedicado da empresa, nunca o número principal. A integração oficial continua no código: voltar para ela é trocar `WHATSAPP_PROVIDER`.

## O que muda em relação à API oficial

| Assunto | API oficial (`meta`) | wppconnect-server (`wppconnect`) |
| --- | --- | --- |
| Cadastro | Conta Meta, número registrado e modelos aprovados | Parear um número pelo painel |
| Mensagem | Modelo aprovado | Texto livre, montado pela API |
| Resposta do profissional | Botões **Confirmar** e **Recusar** | Resposta digitada: **1** confirma, **2** recusa |
| Retorno de entrega | Webhook assinado pela Meta | Webhook interno com token no endereço |
| Custo por mensagem | Sim | Não |

**Como a resposta é ligada ao plantão.** Uma resposta escrita em cima da mensagem do pedido (segurar a mensagem → Responder) vale para aquele plantão. Uma resposta solta só vale quando o número tem um único pedido em aberto. Com dois ou mais pedidos abertos, a resposta solta é ignorada e a mensagem orienta o profissional a responder em cima do pedido. Também são aceitos `sim`, `confirmo`, `não` e `recuso`. Qualquer outro texto é ignorado.

## 1. Subir o serviço

Produção, no Dokploy, no mesmo projeto do `homecare-app`:

1. Crie um serviço a partir da imagem `wppconnect/wppconnect-server:2.10.110`. Fixe a versão e atualize de forma deliberada.
2. **Não** cadastre domínio nem publique a porta 21465. O serviço só precisa ser alcançado pelo `homecare-app` na rede interna.
3. Monte volumes persistentes em `/usr/src/wpp-server/tokens` e `/usr/src/wpp-server/userDataDir`. Sem eles, cada reinício pede um novo pareamento.
4. Reserve memória para um Chromium. Cerca de 1 GB é um ponto de partida.
5. Defina as variáveis do serviço:

| Variável | Valor |
| --- | --- |
| `SECRET_KEY` | Valor aleatório gerado no cofre da empresa. Letras, números, `-` e `_`. |
| `WEBHOOK_URL` | `http://NOME-INTERNO-DO-HOMECARE-APP:3001/webhooks/wppconnect/TOKEN`, com o mesmo `TOKEN` de `WPPCONNECT_WEBHOOK_TOKEN` |
| `WEBHOOK_AUTO_DOWNLOAD_MAX_SIZE` | `1`, para fotos e áudios recebidos não serem anexados aos eventos |
| `MANAGER_ENABLED` | `false` |

Desenvolvimento local: preencha `WPPCONNECT_SECRET_KEY` e `WPPCONNECT_WEBHOOK_TOKEN` no `.env` e rode `docker compose --profile whatsapp up -d`. O [compose.yaml](../compose.yaml) já aponta o webhook para a API na porta 3001 da máquina.

## 2. Configurar o HOMECARE

No ambiente privado do `homecare-app`. Os campos estão no [.env.example](../.env.example).

| Variável | Valor |
| --- | --- |
| `WHATSAPP_PROVIDER` | `wppconnect` |
| `WPPCONNECT_URL` | Endereço interno do serviço, como `http://NOME-INTERNO-DO-WPPCONNECT:21465` |
| `WPPCONNECT_SECRET_KEY` | O mesmo valor de `SECRET_KEY` do serviço |
| `WPPCONNECT_WEBHOOK_TOKEN` | Valor aleatório com 24 caracteres ou mais. Letras, números, `-` e `_`. É a única proteção do webhook. |
| `WPPCONNECT_SESSION` | Opcional. Nome da sessão, por padrão `homecare`. |
| `WHATSAPP_ALERT_PHONE` | Opcional. Destino dos avisos de ponto, com `+`, país, DDD e número, diferente do remetente. |

Reinicie a API. As variáveis da Meta (`WHATSAPP_GRAPH_VERSION`, `WHATSAPP_ACCESS_TOKEN`, modelos e demais) ficam sem uso enquanto o provedor for `wppconnect`.

## 3. Parear o número

1. Entre no painel com o perfil de coordenação e abra **WhatsApp** no menu Gestão. O cartão **Conexão do número** aparece abaixo do provedor.
2. Selecione **Conectar número** e aguarde o código QR.
3. No celular do chip remetente, abra **WhatsApp → Dispositivos conectados → Conectar dispositivo** e leia o código.
4. O cartão passa para **Conectado**. A sessão é retomada sozinha quando o serviço reinicia.

Para trocar de número ou encerrar, remova o dispositivo em **Dispositivos conectados** no próprio celular e pareie de novo. O celular precisa abrir o WhatsApp de tempos em tempos, ou o WhatsApp desconecta os dispositivos vinculados.

## 4. Conferir e ativar

```sh
homecare-api check-whatsapp
homecare-api check-whatsapp --online
```

O primeiro comando confere o formato das variáveis. O segundo consulta o serviço e confirma se a sessão está conectada. Nenhum dos dois envia mensagem.

- **Confirmação de plantão.** Funciona assim que a sessão conecta. Faça o piloto com um profissional que autorizou o contato: [procedimento](../README.md#confirmação-de-plantão-pelo-whatsapp).
- **Avisos de ponto.** Continuam desativados até a coordenação selecionar **Ativar avisos** no cartão **Avisos de ponto para a coordenação**, na mesma página. Trocar o provedor ou o destino exige ativar de novo.

## Presença com foto e localização

Com a sessão conectada, a coordenação pode pedir a presença de um plantão em **Ponto e pré-folha → Presença** e ativar o pedido automático na página **WhatsApp**. O funcionamento está em [Presença pelo WhatsApp](../README.md#presença-pelo-whatsapp). Para o piloto, cadastre a posição e o raio do local em **Locais**, crie um plantão em andamento para um profissional com telefone e selecione **Solicitar presença**.

## Situações de envio

| Situação | Significado com o wppconnect-server |
| --- | --- |
| Falha no envio | O serviço estava fora do ar, a sessão estava desconectada ou o número não tem WhatsApp. Nada saiu. A coordenação pode tentar de novo. |
| Envio incerto ou pendente | O serviço falhou durante o envio ou demorou mais de 15 segundos. A mensagem pode ter saído. Confira a conversa no celular conectado antes de qualquer nova tentativa. |
| Enviado | O servidor do WhatsApp recebeu a mensagem. |
| Entregue | Chegou ao aparelho do destinatário ou foi lida. |

## Limites conhecidos

- O serviço marca como lidas as conversas que respondem ao número conectado.
- A situação **Entregue** depende do evento do serviço. Se a API estiver fora do ar nesse momento, o registro permanece em **Enviado**.
- O endereço `/webhooks/wppconnect/TOKEN` também responde pelo domínio público do painel. Quem não conhece o token recebe HTTP 403. Trate o token como senha e troque-o se vazar.
- A integração foi validada com um serviço simulado. O primeiro envio real com um chip pareado ainda precisa ser feito.
