# Folha mensal do Homecare

A tela **Gestão → Folha** usa as horas da pré-folha. Cada competência mantém uma ficha por profissional. Esta versão cobre a apuração mensal, a conferência com a contabilidade e os registros internos de pagamento. Para implantar, valide um mês em paralelo com a folha da empresa.

## Acessos e dados

A migração `0017_pay_runs.sql` é aplicada na inicialização da API. O acesso **Folha** é independente de **Ponto**. O padrão é edição para coordenação, consulta para DP e nenhum acesso para profissionais. As contas que já tinham uma matriz de acessos personalizada recebem **Sem acesso** na migração. Confira **Cadastros → Acessos** antes de lançar valores reais.

A consulta dá acesso aos valores de toda a equipe, aos horários considerados, aos demonstrativos, ao histórico e ao CSV. A edição inclui fechar, reabrir, registrar pagamentos e operar o conector eSocial. Proteja as cópias do banco, os arquivos exportados e as impressões. Evite incluir dados clínicos em qualquer campo.

## Conferência

1. Selecione o mês. Os profissionais com escala ou jornada aparecem automaticamente. Use **Incluir profissional** para um mensalista sem escala.
2. Em **Definir valores**, escolha CLT, pessoa jurídica ou autônomo. Se houver folha fechada no mês imediatamente anterior, o atalho recupera vínculo, referência, base, tarifa, dependentes e preferência de cálculo. Quantidades, lançamentos, tributos informados e pagamentos precisam de nova conferência.
3. Por hora, o sistema usa os segundos trabalhados em jornadas válidas com saída, desconta intervalos e separa os meses no horário de São Paulo. Arredonda uma vez para centavos no total mensal da pessoa. Por plantão, informe a quantidade devida e o valor unitário. Combine com o DP como alocar plantões parciais e viradas de mês. Para mensalistas, informe o valor devido naquela competência, inclusive a proporcionalidade aplicável. Uma confirmação de escala por WhatsApp, sozinha, não gera horas.
4. Adicione rubricas de proventos, descontos e encargos da empresa. Proventos aumentam o bruto. Descontos, INSS e IRRF reduzem o líquido. Encargos da empresa, incluindo FGTS, compõem o custo adicional. Evite lançar o mesmo valor nos campos de tributos e nas rubricas.
5. Salve um rascunho ou marque **Conferir valores**. Uma jornada aberta impede a conferência. Lacunas, valores zerados ou remuneração sem horas pedem observação. Uma mudança nos totais ou nas linhas de ponto invalida a conferência antes do fechamento. Atualize a tela após corrigir o ponto.
6. Exporte o CSV e valide com a contabilidade os vínculos, proventos, descontos e encargos. O CSV usa UTF-8, ponto e vírgula e vírgula decimal. A exportação respeita a busca e o filtro. Os indicadores e o fechamento abrangem a competência completa.
7. Depois de conferir todas as linhas, informe a empresa, o CNPJ numérico e a referência da validação. O fechamento preserva uma cópia das horas e valores. Ajustes posteriores no ponto ficam fora dessa cópia. Em **Ver valores**, imprima ou salve o holerite CLT ou demonstrativo de serviços em PDF. Um demonstrativo de serviços não substitui nota fiscal ou RPA.
8. Registre valores já pagos, inclusive parciais, com data e referência. O servidor recusa duplicação de uma mesma revisão e valores superiores ao saldo. Para corrigir o registro, estorne com justificativa. Nenhuma dessas ações movimenta dinheiro.
9. A reabertura exige justificativa e nova conferência. Pagamentos ativos ou envios de produção sem rejeição impedem a reabertura. O histórico preserva as ações e o banco mantém as versões fechadas. A retificação fiscal e a conciliação de um envio incerto são externas nesta versão.

## Limites dos cálculos

A estimativa automática é exclusiva das competências de 2026. Pressupõe um vínculo, recebimento mensal no mesmo mês, todos os proventos sujeitos às mesmas incidências e nenhuma outra dedução legal além do INSS e dependentes. A simulação compara essa dedução com o desconto simplificado mensal e aplica a redução mensal da [Receita Federal](https://www.gov.br/receitafederal/pt-br/assuntos/meu-imposto-de-renda/tabelas/2026).

Para CLT comum, a estimativa aplica as [faixas progressivas do INSS](https://www.gov.br/inss/pt-br/direitos-e-deveres/inscricao-e-contribuicao/tabela-de-contribuicao-mensal/) e [FGTS de 8%](https://www.fgts.gov.br/Paginas/sobre-o-fgts/regras.aspx). Para autônomo, considera a hipótese de prestação a empresa em geral, com retenção de 11% limitada ao teto e sem FGTS, conforme [orientação do INSS, art. 107](https://portalin.inss.gov.br/portaria990). Verifique com a contabilidade se o caso se enquadra.

Use **Informar valores da contabilidade** para substituir as estimativas. Para PJ e demais anos, os valores são sempre manuais. Preencha os campos sem incidência com zero após conferir. Registre tributos adicionais em rubricas identificadas.

O módulo ainda exige apuração externa de horas extras, adicionais, pisos e convenções, férias, 13º, afastamentos, rescisão, múltiplos vínculos, incidências específicas, regimes tributários e encargos patronais além do FGTS. A competência aceita uma única empresa e uma regra base por pessoa. Um fechamento interno não comprova cumprimento de obrigações fiscais.

## Conector eSocial

Consulte a [documentação técnica](https://www.gov.br/esocial/pt-br/documentacao-tecnica/) e a página de [produção restrita](https://www.gov.br/esocial/pt-br/acesso-ao-sistema/ambiente-de-producao-restrita/ambiente-de-producao-restrita/). O conector usa SOAP com certificado de cliente e fica desligado por padrão. Foi testado localmente com respostas simuladas. A transmissão real e a homologação estão pendentes.

1. Em **Configurações → Integrações → eSocial**, escolha **Produção restrita**, informe CPF ou CNPJ do transmissor e importe o certificado A1 PFX, P12 ou PEM. Use **Testar conexão**. Consulte o [guia de proteção da chave](integracoes.md).
2. Para usar os padrões do servidor, monte o PEM com a chave privada e a cadeia como segredo de leitura exclusiva do serviço. Configure `ESOCIAL_CERT_PEM` com o caminho, `ESOCIAL_TRANSMISSOR` com o documento numérico e `ESOCIAL_AMBIENTE=restrita`. Esse caminho só é usado enquanto o serviço estiver no padrão do servidor.
3. Use apenas dados de teste autorizados. A contabilidade deve gerar, validar contra o XSD, conciliar com a folha e assinar o XML individual S-1.3 antes da transmissão. A aplicação não gera o XML automaticamente, não assina e não faz validação criptográfica local. Ela confere a estrutura básica, a presença da assinatura, o ambiente, a inscrição da empresa e a competência. A rubrica, o trabalhador e os valores do arquivo precisam de conferência externa.
4. Na competência fechada, abra **eSocial**, selecione o evento S-1200, S-1210 ou S-1299 de até 700 KB e confirme o envio. Use o mês de apuração do evento, observando o mês do pagamento no S-1210. O serviço envia um evento por lote. O arquivo XML permanece apenas em memória durante a solicitação.
5. Consulte o protocolo até obter o recibo ou a rejeição. O protocolo confirma a recepção do lote. O recibo identifica o processamento do evento. O identificador fica reservado por ambiente antes do envio. Se a resposta for incerta, consulte o portal e concilie antes de qualquer nova tentativa. Não existe reenvio automático.
6. Só após a homologação e a autorização da empresa, `ESOCIAL_AMBIENTE=producao` habilita o destino oficial. O botão exige a confirmação textual **TRANSMITIR**. A parametrização de tabelas e rubricas, procurações, retificações, reabertura no eSocial e geração de guias permanecem fora do conector.
