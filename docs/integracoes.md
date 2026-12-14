# Central de Integrações

Abra **Configurações → Integrações**. A [prévia](previas/integracoes.png) usa dados fictícios e um simulador do WPPConnect.

## Primeiro acesso

1. A coordenação tem acesso pelo perfil padrão. Para delegar, use **Cadastros → Acessos → Integrações**. Conceda esse acesso somente a quem pode substituir credenciais e alterar destinos de envio. Um usuário com acesso personalizado precisa receber a nova permissão.
2. Use o painel em HTTPS. Clique em **Criar chave**. Guarde os 64 caracteres em um gerenciador de senhas e confirme a cópia. A aplicação não exibe a chave novamente. A perda da chave impede recuperar as credenciais salvas. Mapas e endereços dispensam a chave.
3. Abra **Configurar** no serviço. Salve os dados de teste, depois clique em **Testar conexão**. “Configurada” indica que os campos necessários foram preenchidos. O teste não envia mensagens, notas ou eventos e não comprova a entrega de webhooks.
4. Após a homologação, selecione a conta e o ambiente de produção. Digite **PRODUÇÃO** apenas se o ambiente real estiver autorizado. Há uma configuração vigente por integração. Para manter teste e produção simultâneos, use instâncias e bancos separados.

## O que configurar

| Serviço | No Homecare | No provedor |
| --- | --- | --- |
| [WhatsApp oficial](whatsapp-business.md) | Selecione Meta, informe os IDs, versão da API, tokens, segredo, modelos e telefone opcional de avisos. O teste consulta o ID do número. | Prepare a conta, o remetente e os modelos. Cadastre a URL HTTPS com final `/webhooks/whatsapp` e o token de verificação. |
| [WPPConnect](whatsapp-wppconnect.md) | Informe URL, sessão, chave do servidor e token do webhook. O teste consulta a sessão. Em **WhatsApp**, faça o pareamento e ative os avisos e a presença conforme as autorizações. | Instale e mantenha o serviço separado. Configure a mesma chave e a URL `/webhooks/wppconnect/{seu-token}` com o token real. O provedor é não oficial e pode haver bloqueio do número. |
| [Asaas](faturamento-testes.md) | Informe a chave do ambiente, o token próprio do webhook e, para NFS-e, as seis alíquotas e a retenção de ISS conferidas pela contabilidade. O teste usa a [consulta de situação cadastral](https://docs.asaas.com/reference/consultar-situacao-cadastral-da-conta). | Crie a [chave da conta](https://docs.asaas.com/docs/authentication-2), configure o emissor e registre o webhook HTTPS com final `/webhooks/asaas`. A cobrança de Pix ou boleto precisa ser vinculada pelo ID em **Faturamento**. |
| [eSocial](folha.md) | Informe o documento do transmissor e importe o A1 em PFX, P12 ou PEM com chave privada. Limite de 500 KB. A senha do arquivo é usada na importação. O teste consulta a descrição do serviço com o certificado. | Habilite o transmissor e valide o processo em [produção restrita](https://www.gov.br/esocial/pt-br/acesso-ao-sistema/ambiente-de-producao-restrita/ambiente-de-producao-restrita/). A contabilidade fornece o XML assinado. A transmissão fica em **Folha**. |
| Mapas e endereços | Em **Locais de atendimento**, controle a exibição do OpenStreetMap, a consulta de CEP pelo ViaCEP, a busca por endereço no Nominatim e o zoom. Reabra o cadastro após ajustar. | O teste consulta os serviços habilitados pelo servidor com dados públicos fixos. No uso normal, o navegador consulta diretamente cada serviço habilitado. A conferência de ponto por coordenadas continua disponível. |

O domínio exibido para o webhook parte do endereço atual do painel. Use o endereço público da API se for diferente. Não publique tokens nos logs de URLs, prints ou mensagens. No Asaas, o vínculo e a emissão respeitam o ambiente de cada cobrança. Em produção, a solicitação de nota também exige digitar **EMITIR**. O fluxo de NFS-e atual é voltado ao padrão nacional em Porto Alegre.

## Alterações e acompanhamento

- Antes do primeiro salvamento de cada integração, valem as variáveis do servidor. Ao salvar, o painel assume os dados daquele serviço, inclusive os segredos existentes. Deixe o campo de segredo salvo em branco para conservá-lo. As novas operações usam a versão salva. Uma operação em andamento pode terminar com a versão anterior.
- **Pausar** suspende as chamadas e os webhooks do conector. **Restaurar padrões do servidor** apaga a configuração do painel e deixa o serviço pausado. Confira os dados antes de usar **Retomar**. Após trocar de conexão WhatsApp ou pausar, revise as autorizações de avisos e presença na tela WhatsApp.
- **Envios** mostra os 100 registros operacionais mais recentes dos módulos permitidos. Inclui os estados atuais dos pedidos de confirmação e presença, tentativas de avisos, eventos de cobrança e lotes do eSocial. A data de confirmação de plantão só está disponível para pedidos feitos após a migração 0019.
- **Consultar situação** usa um vínculo ou protocolo existente no ambiente ativo. Uma consulta bancária pode registrar baixa integral quando o provedor confirmar o pagamento. Em retorno incerto, confira primeiro no provedor. Para recuperar uma NFS-e por ID, abra a cobrança em Faturamento. Não há reenvio cego de transações.
- **Histórico** registra as últimas 100 alterações e testes de conexão, com responsável, versão, horário e resultado. Se outra pessoa salvar primeiro, atualize a Central e revise as alterações.

## Implantação

As migrações 0018 e 0019 são aplicadas ao iniciar a API. O banco guarda as configurações sensíveis cifradas com AES-256-GCM e uma impressão digital da chave. A [orientação da OWASP](https://cheatsheetseries.owasp.org/cheatsheets/Cryptographic_Storage_Cheat_Sheet.html) detalha a separação entre chaves e dados.

- **Desbloqueio pelo painel** mantém a chave na memória do processo até ele parar. Após cada reinício, use **Desbloquear**. Até lá, os conectores protegidos ficam indisponíveis, sem recorrer a credenciais antigas.
- **Desbloqueio automático** usa a mesma chave em `INTEGRATIONS_KEY`, fornecida como segredo da infraestrutura em cada instância. Use essa opção para múltiplas réplicas. Uma chave divergente precisa ser corrigida no servidor. Guarde separadamente os backups do banco e da chave.
- **WPPConnect** aceita os endereços HTTP locais `127.0.0.1`, `localhost`, `wppconnect` e `wppconnect-server` na porta 21465, a URL do servidor em `WPPCONNECT_URL` e os endereços exatos de `WPPCONNECT_ALLOWED_URLS` separados por vírgula. Para serviços remotos, use HTTPS. Ao trocar de URL, informe a chave da nova conexão.
- O comando `check-whatsapp` continua avaliando as variáveis do servidor. Para verificar credenciais do painel use **Testar conexão** na Central.
