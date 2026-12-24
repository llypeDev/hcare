# Backup e restauração

O banco `homecare-db` guarda todos os dados: usuários, escala, ponto, folha, cobranças, fotos e as credenciais cifradas da Central de Integrações. A imagem da aplicação não guarda nada.

## O que precisa existir

1. **Backup agendado.** No Dokploy, abra `homecare-db` → **Backups** e confira o destino, o banco, o agendamento e a data do último arquivo. Use um destino S3 fora do servidor e com criptografia. **Run Manual Backup** gera uma cópia na hora. [Guia do Dokploy](https://docs.dokploy.com/docs/core/databases/backups)
2. **`INTEGRATIONS_KEY` guardada à parte**, em um gerenciador de senhas. Sem ela, as credenciais de WhatsApp, Asaas e eSocial não podem ser recuperadas do backup.
3. **Cópia das variáveis do `homecare-app`**, também fora do servidor.

O arquivo contém dados pessoais, fotos, localização e salários. Restrinja o acesso e apague as cópias usadas em ensaios.

## Ensaio de restauração

Um backup só é confiável depois de restaurado. Baixe o arquivo mais recente para a raiz do projeto como `homecare.sql.gz` e restaure em um banco novo:

```powershell
docker compose up -d --wait db
docker compose cp homecare.sql.gz db:/tmp/ensaio.gz
docker compose exec db sh -c "createdb -U homecare ensaio && gunzip -c /tmp/ensaio.gz | pg_restore -U homecare -d ensaio --no-owner --exit-on-error"
docker compose exec db psql -U homecare -d ensaio -c "UPDATE presence_settings SET auto_enabled_at = NULL; UPDATE whatsapp_alert_channel SET enabled_at = NULL, target_key = NULL;"
```

**Não pule o último comando.** Ele desliga os envios automáticos na cópia. Sem isso, uma cópia da produção com a chave de proteção manda mensagens reais pelo WhatsApp assim que a API inicia.

Apesar do nome `.sql.gz`, o arquivo usa o formato próprio do `pg_dump`. O `psql` não o abre. Use `pg_restore`.

Inicie a API na cópia, com a senha de `POSTGRES_PASSWORD`, e abra o painel como no [desenvolvimento](../README.md#executar-no-windows). Confira o login, a escala da semana, uma foto e uma folha fechada.

```powershell
$env:DATABASE_URL = "postgres://homecare:homecare_local@127.0.0.1:15433/ensaio"
cargo run --locked -p homecare-api
```

Ao terminar, encerre a API e apague a cópia:

```powershell
Remove-Item Env:DATABASE_URL
docker compose exec db sh -c "dropdb -U homecare ensaio && rm /tmp/ensaio.gz"
Remove-Item homecare.sql.gz
```

## Restaurar a produção

**Não restaure por cima do banco em uso.** Se o backup for anterior a uma migração, o resultado mistura dados antigos e novos e a API não inicia mais. Use sempre um banco vazio:

1. Pare o `homecare-app`.
2. No terminal do `homecare-db`, crie o banco com o usuário do serviço: `createdb -U USUARIO homecare_restaurado`.
3. Em **Backups → Restore**, escolha o arquivo e informe `homecare_restaurado` como nome do banco.
4. No `homecare-app`, troque o nome do banco no final de `DATABASE_URL` e implante. A API aplica as migrações que faltarem.
5. Desbloqueie a [Central de Integrações](integracoes.md), se preciso, e confira os envios automáticos na página **WhatsApp**.
6. Aponte o backup agendado para o novo banco. Apague o antigo só depois da conferência.
