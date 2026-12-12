# HOMECARE e o mercado brasileiro de gestão de plantões

**Atualização após o comparativo.** Foram implementados localmente [ponto e pré-folha em horas](../README.md#ponto-e-pré-folha), [geolocalização e alertas](../README.md#geolocalização-e-alertas-de-ponto), [faturamento interno](../README.md#faturamento) e [estoque central](../README.md#estoque). O diagnóstico abaixo registra a situação que orientou o desenvolvimento da fila de coberturas.

**12 de dezembro de 2026** · Referência inicial do sistema em `4490c43`. A coluna de prioridades considera também o módulo desenvolvido nesta revisão local.

A lacuna mais imediata estava entre receber uma recusa e encontrar outra pessoa para o plantão. A coordenação já conseguia visualizar a recusa, mas precisava percorrer a grade e alterar o cadastro do turno. A nova fila reúne pedidos de todas as semanas, verifica a agenda do substituto e registra a troca. A próxima lacuna é saber quem efetivamente trabalhou e em quais horários.

## Comparação por tarefa

A análise cruza código e testes do HOMECARE com documentação e páginas públicas dos fornecedores. Os produtos têm escopos diferentes. Pontotel entra como referência de ponto e integração com o DP, e IW Care como referência de operação domiciliar completa. A análise não inclui demonstrações comerciais, preços, contratação de módulos ou validação independente do desempenho anunciado.

| Tarefa | HOMECARE antes desta revisão | Recursos anunciados pelo mercado | Decisão para o HOMECARE |
| --- | --- | --- | --- |
| Montar a escala | Cadastro de profissional, telefone, função, local e endereço. Grade semanal, turnos noturnos, cópias, séries e alertas de sobreposição com confirmação. | [Escala Plantões](https://escala.app/produtos/escala-plantoes/) oferece recorrência e limites de carga por profissional ou escala. [Teia](https://teiasoftware.com.br/produtos/gestao-inteligente-de-escala) verifica descanso, teto de horas e cobertura mínima. | Manter a montagem atual. Levantar limites por vínculo e necessidade por local antes de automatizar bloqueios. |
| Obter um aceite | Solicitação individual por WhatsApp com confirmação, recusa e controle de versão. Testada com simulador. | [+Vidas](https://hopesolution.helpjuice.com/pt_BR/escalasduvidasfrequentes) permite solicitar confirmações por período e acompanhar pendências pelo aplicativo. | Pilotar envio e retorno reais antes de programar lembretes e lotes. |
| Cobrir uma desistência | Recusa na grade e troca por edição genérica, sem fila ou histórico dedicado. | [+Vidas](https://hopesolution.helpjuice.com/pt_BR/escalasduvidasfrequentes) acompanha vagas, ofertas e recusas. [Escala Plantões](https://escala.app/produtos/escala-plantoes/) permite anunciar coberturas e substituir profissionais. | **Desenvolvido nesta revisão.** Fila de recusas e pedidos manuais, alerta em Hoje, substituição de uma ocorrência e histórico. |
| Encontrar candidatos | Consulta por profissional e conflito ao salvar. | [Teia](https://teiasoftware.com.br/produtos/gestao-inteligente-de-escala) considera função, agenda, distância, experiência e documentação, com oferta por WhatsApp. | **Desenvolvido parcialmente.** A lista exclui sobreposições e inicia filtrada pela função quando cadastrada. A coordenação confirma disponibilidade e qualificação fora do sistema. |
| Acompanhar o atendimento | Hoje, linha do tempo e contagem por horário representam a escala prevista. | [+Vidas](https://hopesolution.helpjuice.com/pt_BR/escalasduvidasfrequentes) acompanha atrasos e entradas sem saída. [Escala Plantões](https://escala.app/produtos/escala-plantoes/) anuncia registro de entrada e saída com localização. | Próxima etapa proposta. Separar períodos trabalhados da previsão e sinalizar divergências. Localização e foto ficam fora desta entrega. |
| Fechar pagamentos | DP consulta a escala. Sem apuração de jornada, valores ou exportação. | [Escala Plantões](https://escala.app/produtos/escala-plantoes/) trata valores por hora ou alocação e relatórios de fechamento. [Pontotel](https://www.pontotel.com.br/integracoes/) integra o ponto com sistemas de folha e ERP. | Validar um arquivo aceito pela contabilidade, regras por vínculo e processo de conferência antes do cálculo. |
| Gerir atendimento domiciliar | Locais e endereços. Sem prontuário, plano assistencial, logística ou cobrança. | [IW Care](https://iwsoftware.com.br/care/) reúne plano domiciliar, evolução, dispensação, estoque, faturamento, TISS e glosas. | Tratar como expansão separada após validar o fluxo de escala, realização e pré-folha. |

## Entrega local

[Ver no computador](previas/coberturas.png) · [Ver no celular](previas/coberturas-celular.png) · [Como usar](../README.md#coberturas) · [API](../apps/api/src/coverage.rs) · [Painel](../apps/web/src/CoveragePage.tsx)

Uma recusa válida gera uma única pendência enquanto a versão estiver vigente e o plantão não tiver terminado. A coordenação também pode abrir um pedido manual, inclusive sem WhatsApp configurado. A troca preserva o local, o horário e os demais plantões da série. Uma nova recusa do substituto pode reabrir a necessidade de cobertura.

**Limites.** O módulo cobre a ocorrência inteira, inclusive se o horário já começou. O histórico registra trocas feitas pela tela Coberturas. Uma edição direta na escala continua sendo uma alteração da previsão. A fila não identifica vagas que nunca tiveram profissional cadastrado nem mantém um relatório de pedidos expirados. Para verificar o preenchimento de uma escala de 24 horas, ainda falta cadastrar a demanda mínima de cada local.

## Próximas entregas e critérios de aceite

1. **Rastrear pedidos em aberto.** Registrar horário da abertura, responsável pelo acompanhamento, motivo e resultado, inclusive expiração e cancelamento. Medir tempo até a substituição e proporção de pedidos resolvidos antes do início. Os dados atuais não permitem calcular essas duas métricas com segurança.
2. **Separar previsão de realização.** Usar um plantão das 19h às 7h no qual Ana trabalha até 1h e Bruno assume até 7h. O DP deve visualizar a previsão original e dois períodos realizados de seis horas, sem sobreposição. Confirmar a origem das marcações e testar também a virada de mês.
3. **Conferir a pré-folha.** Comparar uma competência com o fechamento da contabilidade, explicar divergências por profissional e garantir que um aceite por WhatsApp sozinho jamais gere horas pagas.
4. **Ampliar as ofertas.** Depois do piloto real do WhatsApp, avaliar oferta para múltiplos candidatos, prazo de resposta, autorização de contato e encerramento das ofertas concorrentes após a escolha.

A ordem prioriza a rotina já coberta pelo produto e as dependências de dados. O piloto do WhatsApp pode avançar em paralelo com os pedidos manuais.
