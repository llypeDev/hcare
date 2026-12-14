# NFS-e e baixa automática em testes

Este roteiro usa **Asaas Sandbox** em **Faturamento → Área de testes**. A [Central de Integrações](integracoes.md) também permite ativar produção com confirmação explícita e chave própria. Os registros de cada ambiente permanecem separados.

## Experimentar sem credenciais

1. Crie uma cobrança fictícia na área de testes. Escolha o mês pelo vencimento.
2. Em **NFS-e e baixa automática**, abra **NFS-e** e informe o serviço, a descrição, as observações e a data prevista. O ID do cliente pode ficar em branco para salvar o rascunho. Os dados do paciente e informações clínicas devem ficar fora da descrição e das observações.
3. Salve, confira o rascunho e abra **Baixa bancária** para consultar a referência única. Volte à operação e confira que seus totais permanecem separados. O arquivo CSV de testes inclui o ambiente e usa o prefixo `faturamento-testes-`.
4. As [prévias da NFS-e](previas/nota-servico.png) e [da baixa bancária](previas/baixa-automatica.png) usam dados inventados. O código de serviço que aparece na captura é fictício.

## Preparar a conta do piloto

A [Prefeitura de Porto Alegre](https://prefeitura.poa.br/smf/nota-legal/noticias/emissao-da-nfs-e-pelo-padrao-nacional-passa-ser-obrigatoria) orienta o uso do padrão nacional. Porto Alegre tem [código IBGE 4314902](https://www.ibge.gov.br/cidades-e-estados/rs/porto-alegre). O município do prestador vem da configuração fiscal da conta de teste. A escolha de um local de atendimento na cobrança não modifica esse cadastro.

1. Configure a [conta Sandbox](https://docs.asaas.com/docs/sandbox) e as [informações fiscais do emissor](https://docs.asaas.com/docs/notas-fiscais) para Porto Alegre, RS, no padrão nacional. Cadastre um cliente de teste com os campos exigidos pelo emissor. Guarde o ID `cus_…`. Utilize somente dados fictícios.
2. Confirme com a contabilidade o regime, o serviço, eventual complemento municipal, o código NBS e os tributos. A [orientação do Asaas sobre os códigos](https://docs.asaas.com/changelog/nfs-e-migra%C3%A7%C3%A3o-obrigat%C3%B3ria-do-simples-nacional-para-o-portal-nacional-em-01112026) apresenta o formato `XX.XX.XX` ou `XX.XX.XX.XXX`. O sistema envia o código em `municipalServiceCode`, sem consultar a lista municipal.
3. Em **Configurações → Integrações → Asaas**, escolha **Sandbox** e informe os dados da conta. A tabela abaixo também descreve os padrões opcionais por variável de ambiente. Não envie chaves, certificados ou tokens no chat.
4. No painel do Asaas Sandbox, configure um webhook HTTPS para `/webhooks/asaas` na API de homologação. Use o mesmo token de webhook do servidor. Assine os eventos de cobranças e notas fiscais, incluindo recebimento, estorno, autorização, erro e cancelamento. Confira a [autenticação e as retentativas do Asaas](https://docs.asaas.com/docs/faq-de-webhooks). O Vite local não publica esse endereço. A configuração local não atualiza o servidor.

| Variável do servidor | Configuração |
| --- | --- |
| `ASAAS_ENVIRONMENT` | `sandbox`. Qualquer outro valor mantém o conector desligado. |
| `ASAAS_API_KEY` | [Chave de API Sandbox](https://docs.asaas.com/docs/autentica%C3%A7%C3%A3o-1). Use aspas simples no arquivo local para preservar o cifrão inicial. |
| `ASAAS_WEBHOOK_TOKEN` | Segredo da assinatura do webhook, diferente da chave da API. Foi preparado um valor privado no ambiente local. |
| `ASAAS_NFSE_TAXES` | Objeto JSON em uma linha com `retainIss` booleano e `iss`, `cofins`, `csll`, `inss`, `ir` e `pis` numéricos. Sem parâmetros fiscais aprovados, mantenha vazio. |

## Solicitar uma NFS-e de teste

Preencha o tomador no rascunho usando o ID do cliente do Asaas. Confira os dados, tributos e data antes de solicitar a emissão. Esta primeira versão usa a cobrança inteira, sem deduções, e envia uma NFS-e avulsa pelo cliente, correlacionada ao lançamento pelo campo `externalReference`. O conector não altera o valor do pagamento. O [agendamento da nota](https://docs.asaas.com/reference/agendar-nota-fiscal) inicia o processamento para a data escolhida. O painel só mostra **Autorizada** depois do retorno correspondente do emissor. O número aparece quando o provedor o disponibilizar.

Um envio sem resposta conclusiva bloqueia o reenvio. Consulte o painel do Asaas, localize a nota e informe o ID `inv_…` para verificar cliente, valor e referência. Caso o emissor não apresente um ID ou não devolva a referência, mantenha o caso em conferência. **Consultar nota no Asaas** somente lê a situação. Para notas que já receberam ID, acompanhe a situação pelo [webhook de notas](https://docs.asaas.com/docs/webhook-para-notas-fiscais) ou pela consulta. Cancelamento fiscal e reemissão pelo HOMECARE estão fora deste piloto.

## Conferir uma baixa por Pix ou boleto

1. Na aba **Baixa bancária**, copie a referência `hc-…` do lançamento. Na [cobrança de teste do Asaas](https://docs.asaas.com/reference/criar-nova-cobranca), preencha `externalReference` com essa referência. Use o mesmo cliente, vencimento e valor integral, sem desconto, multa ou juros.
2. Informe no HOMECARE o ID do cliente e o ID do pagamento `pay_…`. Ao vincular, a API [consulta a cobrança](https://docs.asaas.com/reference/recuperar-uma-unica-cobranca) com a chave do servidor. Uma cobrança já recebida pode ter baixa imediata. O vínculo bloqueia baixa manual e cancelamento local.
3. Simule o pagamento no ambiente de testes. O aviso inicia uma nova consulta autenticada. Apenas o estado `RECEIVED` com valor bruto, referência, vencimento, ID, cliente e data de pagamento válidos permite a baixa. O estado `CONFIRMED` permanece em espera, conforme os [eventos de pagamento](https://docs.asaas.com/docs/webhook-para-cobrancas). Eventos repetidos são deduplicados.
4. Confira **Histórico** e a situação no faturamento de testes. Reabra a janela para ver eventos recentes. Se o webhook estiver indisponível, use **Consultar pagamento**. Em caso de divergência ou estorno posterior, confira a sinalização de revisão. A aplicação preserva a baixa anterior e não executa devoluções ou reaberturas automáticas.

O vínculo inicial é manual. Não há leitura de extratos, Open Finance, importação CNAB, baixas parciais, criação automática de boletos ou transferência de dinheiro pelo HOMECARE. Em produção, o pedido de emissão tem valor fiscal e exige a confirmação **EMITIR**.

## Verificação técnica

Com PostgreSQL de desenvolvimento e permissão de criar bancos isolados, execute `cargo test --locked -p homecare-api`. Os [testes do conector](../apps/api/src/operations/integration/tests.rs) usam servidor HTTP local para verificar envio único, resposta incerta, consulta do documento, autenticação, recebimento, estorno e repetição de eventos. Os [testes de faturamento](../apps/api/src/tests/operations.rs) cobrem autorização, concorrência e isolamento dos lançamentos. A validação de ponta a ponta com uma conta externa ainda depende das credenciais e do webhook de homologação.
