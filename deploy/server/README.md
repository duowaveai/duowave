# Хаб на своём сервере в частной сети

Свой сервер (арендованный или домашний) держит хаб DuoWave круглые сутки: агенты, работы, часы и бот Telegram
работают, когда Mac и телефон закрыты. Пульт сервера в интернет не открывается. До него доходят только устройства вашей
частной сети (план, решение 6).

**Частная сеть** — это Tailscale, Headscale, NetBird, обычный WireGuard или ZeroTier. Вы ставите её приложение на
сервер, телефон и Mac, и каждое устройство получает адрес, по которому до него доходят только устройства этой же сети.
Порты DuoWave открыты только в частной сети, на публичном адресе сервера их нет.

Здесь три рецепта. Каждый дополняет `compose.yaml` в корне проекта:

| Рецепт | Когда | Адреса устройств |
|---|---|---|
| [tailscale.yaml](tailscale.yaml) | Tailscale или Headscale | 100.64.0.0/10 |
| [netbird.yaml](netbird.yaml) | NetBird: их облако или свой сервер NetBird | 100.64.0.0/10 |
| [wireguard.yaml](wireguard.yaml) | на сервере уже есть WireGuard (`wg0`) или ZeroTier | обычно 10.x |

Нужны Docker и Docker Compose 2.24.4 или новее (`docker compose version`).

## Образ

Рецепты берут образ `server`: шлюз и всё, с чем работают агенты: Claude Code, Codex (с переходником
`codex-acp` для карточки Codex), git, ssh, Node и uv. Один `compose.yaml` без рецепта берёт образ поменьше, только шлюз. Вход в Claude Code и Codex хранится в томе данных шлюза
(`/data`) и переживает обновления образа. Проекты лежат в отдельном томе, в папке `/projects`.

С рецептом, но без агентов, образ поменьше: `GATEWAY_IMAGE=ghcr.io/duowaveai/duowave/gateway:latest` и
`GATEWAY_TARGET=production` в `.env`.

Чтобы не писать `-f … -f …` в каждой команде, впишите рецепт в `.env` рядом с `compose.yaml`:

```sh
COMPOSE_FILE=compose.yaml:deploy/server/tailscale.yaml
```

Дальше все команды — просто `docker compose …`. Ниже они написаны так.

## Tailscale

1. В [панели Tailscale](https://login.tailscale.com/admin/settings/keys) создайте ключ (Auth key): одноразовый, не
   временный (не Ephemeral).
2. В `.env` рядом с `compose.yaml`:

   ```sh
   COMPOSE_FILE=compose.yaml:deploy/server/tailscale.yaml
   TS_AUTHKEY=tskey-auth-...
   ```

   Headscale вместо Tailscale: ещё строка `TS_EXTRA_ARGS=--login-server=https://headscale.example.com`.
3. Запустите и узнайте адрес сервера в сети:

   ```sh
   docker compose up -d
   docker compose exec tailscale tailscale ip -4
   ```

   Без `TS_AUTHKEY` ссылку для входа покажет `docker compose logs tailscale`.
4. В панели Tailscale у машины `duowave` выключите срок ключа (Disable key expiry). Иначе через полгода сервер
   выпадет из сети. Строку `TS_AUTHKEY` из `.env` после первого запуска можно удалить: вход хранится в томе
   `tailscale-state`.
5. **Телефон и Mac:** поставьте приложение Tailscale (App Store, Google Play, сайт Tailscale) и войдите тем же
   аккаунтом. Пульт: `http://duowave:7780/panel` (имя работает с MagicDNS) или `http://<адрес из шага 3>:7780/panel`.

## NetBird

1. В панели NetBird создайте ключ установки (Setup Keys): одноразовый.
2. В `.env`:

   ```sh
   COMPOSE_FILE=compose.yaml:deploy/server/netbird.yaml
   NB_SETUP_KEY=...
   ```

   Свой сервер NetBird: ещё строка `NB_MANAGEMENT_URL=https://netbird.example.com`.
3. Запустите и узнайте адрес:

   ```sh
   docker compose up -d
   docker compose exec netbird netbird status
   ```

   Адрес — в строке `NetBird IP`. После первого запуска `NB_SETUP_KEY` из `.env` можно удалить: вход хранится в
   томе `netbird-state`.
4. **Телефон и Mac:** поставьте приложение NetBird и войдите в ту же сеть. Пульт: `http://<адрес NetBird>:7780/panel`.
   Полное имя вида `duowave.netbird.cloud` шлюз примет, если вписать его в `.env`:
   `ALLOWED_HOSTS=duowave.netbird.cloud`.

## WireGuard (и ZeroTier)

Для сервера, где WireGuard уже настроен, например `wg0` с адресом `10.8.0.1/24`. Порты шлюза открываются только на
этом адресе. Из интернета виден только порт самого WireGuard (обычно UDP 51820).

1. В `.env`:

   ```sh
   COMPOSE_FILE=compose.yaml:deploy/server/wireguard.yaml
   WG_ADDRESS=10.8.0.1
   ```

   Сети 10.x, 172.16–31.x и 192.168.x шлюз и так считает домашними. Сеть WireGuard вне них:
   `WG_NETWORK=100.80.0.0/24`.
2. Docker должен стартовать после WireGuard, иначе после перезагрузки порт на `10.8.0.1` не откроется и шлюз не
   запустится. `sudo systemctl edit docker`, затем:

   ```ini
   [Unit]
   After=wg-quick@wg0.service
   Wants=wg-quick@wg0.service
   ```

3. `docker compose up -d`.
4. **Телефон и Mac:** каждому устройству свой ключ и свой адрес. На сервере:

   ```sh
   wg genkey | tee phone.key | wg pubkey > phone.pub
   ```

   В `/etc/wireguard/wg0.conf` сервера добавьте:

   ```ini
   [Peer]
   PublicKey = <содержимое phone.pub>
   AllowedIPs = 10.8.0.2/32
   ```

   Файл `phone.conf` для телефона:

   ```ini
   [Interface]
   PrivateKey = <содержимое phone.key>
   Address = 10.8.0.2/32

   [Peer]
   PublicKey = <открытый ключ сервера: sudo wg show wg0 public-key>
   Endpoint = <публичный адрес сервера>:51820
   AllowedIPs = 10.8.0.0/24
   PersistentKeepalive = 25
   ```

   `sudo systemctl restart wg-quick@wg0`, затем `qrencode -t ansiutf8 < phone.conf`. В приложении WireGuard на
   телефоне: «Добавить» → «Сканировать QR-код». Mac: приложение WireGuard из App Store, «Импорт туннеля из файла».
   Потом удалите `phone.key` и `phone.conf` с сервера. Пульт: `http://10.8.0.1:7780/panel`.

ZeroTier на сервере: то же самое, `WG_ADDRESS` — адрес сервера в сети ZeroTier.

## Первый вход

Код первой настройки пульта — в журнале шлюза: `docker compose logs gateway`. Откройте пульт с телефона или Mac по
адресу частной сети и введите код. Устройства частной сети шлюз считает домашними (`HOME_NETWORKS` в рецепте), ещё
сети добавляют в пульте: «Настройки» → «Люди и доступ» → «Сети дома». `PANEL_REMOTE` оставьте `false`: вход в пульт
из интернета не нужен.

## Телефон: один VPN

На телефоне одновременно работает только один VPN. Пока включён Tailscale (NetBird, WireGuard), другой VPN выключен,
и наоборот. Хаб доступен с телефона, только пока включено приложение частной сети. Tailscale и NetBird пускают через
себя только трафик своей сети, остальное идёт как обычно. В рецепте WireGuard выше то же делает
`AllowedIPs = 10.8.0.0/24`.

## https и микрофон

Браузер даёт микрофон только странице по https. Пульт по `http://…:7780` откроется, но голос в браузере телефона и Mac
работать не будет.

- **Tailscale:** `tailscale serve` даёт адрес `https://duowave.<имя сети>.ts.net` с настоящим сертификатом.
  1. В панели Tailscale, DNS: включите MagicDNS и HTTPS Certificates.
  2. В [tailscale.yaml](tailscale.yaml) уберите `#` у строки `TS_SERVE_CONFIG` и у строки с
     `tailscale-serve.json`. Если `GATEWAY_PORT` не 7780, поправьте порт в [tailscale-serve.json](tailscale-serve.json).
  3. В `.env`: `ALLOWED_HOSTS=duowave.<имя сети>.ts.net`.
  4. `docker compose up -d`, пульт: `https://duowave.<имя сети>.ts.net/panel`.

  Такие запросы приходят к шлюзу от `tailscale serve` с адреса 127.0.0.1, но с заголовком `X-Forwarded-For`. Шлюз
  судит по адресу устройства из заголовка и никогда не считает их запросами «с этого компьютера».
- **NetBird и WireGuard:** https-адреса для частной сети пока нет, в браузере пульт работает без голоса. С голосом
  работает приложение DuoWave на Mac: в первых шагах «Хаб на сервере или в другой сети», адрес хаба в частной сети.
  Mac становится окном хаба и ничего ему не отдаёт, «Помогать» выключено. Приложения для телефона пока нет.

## Claude Code и Codex: вход

Войти нужно один раз, вход сохранится в томе данных.

```sh
docker compose exec gateway claude
```

В Claude Code наберите `/login`, откройте показанную ссылку в браузере, войдите и вставьте код обратно. Выход из
Claude Code: `/exit`.

```sh
docker compose exec gateway codex login --device-auth
```

Откройте ссылку, войдите и введите одноразовый код. Вход по коду сначала включают в настройках безопасности ChatGPT.
Обычный `codex login` ждёт ответа браузера на `localhost` контейнера, с другого устройства он не завершится. Если
вход по коду недоступен, войдите в Codex на Mac, скопируйте `~/.codex/auth.json` с Mac на сервер (например, `scp`) и
на сервере, в папке с ним:

```sh
docker compose exec gateway mkdir -p /data/.codex
docker compose cp auth.json gateway:/data/.codex/auth.json
docker compose exec -u root gateway chown -R duowave:duowave /data/.codex
rm auth.json
```

В файле входа ключи доступа: держите его как пароль.

## Проекты

Проекты лежат в томе `projects`, в контейнере это `/projects`. Агенту нужен git с вашим именем и, для закрытых
репозиториев, ключ ssh:

```sh
docker compose exec gateway git config --global user.name "Ваше имя"
docker compose exec gateway git config --global user.email "you@example.com"
docker compose exec gateway ssh-keygen -t ed25519           # Enter на все вопросы: ключ ляжет в /data/.ssh
docker compose exec gateway cat /data/.ssh/id_ed25519.pub     # добавьте его в GitHub, GitLab или свой сервер git
docker compose exec gateway git clone git@github.com:<владелец>/<проект>.git /projects/<проект>
```

Затем в пульте: «Работы» → «Рабочие папки» → «Добавить папку», путь `/projects/<проект>`.

## Проверка

1. С устройства в частной сети откройте `http://<частный адрес>:7780/panel`: пульт открывается.
2. Из интернета (телефон с выключенным VPN, на мобильной сети, или другой сервер) публичный адрес сервера не
   отвечает: тайм-аут или отказ в соединении.

   ```sh
   curl -m 5 http://<публичный адрес>:7780/health
   curl -m 5 -k https://<публичный адрес>:7781/
   ```

3. На сервере: `sudo ss -tlnp | grep -E ':778[01]'`. С Tailscale и NetBird здесь пусто: порты шлюза есть только
   внутри сети контейнера. С WireGuard порты открыты только на `WG_ADDRESS`, не на `0.0.0.0`.
4. `docker compose ps`: у `gateway` состояние `healthy`.

## Агент на сервере

Встроенный «Агент» работает в своём контейнере рядом со шлюзом: [agent.yaml](agent.yaml). Наружу у него выхода нет,
кроме прокси шлюза. Из `/data` он видит только свои папки. Шлюз никогда не считает его запросы запросами «из дома».

```sh
COMPOSE_FILE=compose.yaml:deploy/server/tailscale.yaml:deploy/server/agent.yaml:deploy/server/agent-tailscale.yaml
```

С NetBird вместо двух последних: `deploy/server/agent.yaml:deploy/server/agent-netbird.yaml`. С WireGuard хватает
`agent.yaml`. Потом `docker compose build agent && docker compose up -d`, в пульте «Агент» → «Включить». Машину
выбирают в `.env`: `AGENT_BOX=hermes` (по умолчанию, 2 ГБ ОЗУ) или `AGENT_BOX=light` с `AGENT_MEMORY=700m`. Нужен
Docker Engine 26 или новее.

## Ключ отдельно от базы

Секреты хаба (ключи моделей, токены, пароли приложений) лежат в базе зашифрованными. Ключ к ним по умолчанию лежит
рядом, в томе данных: у кого копия тома, у того и секреты. На арендованном сервере ключ лучше держать отдельно, на
диске самого сервера. Рецепт [key.yaml](key.yaml) так и делает.

1. Достаньте ключ из тома и положите на диск сервера:

   ```sh
   sudo mkdir -p /etc/duowave
   docker compose cp gateway:/data/state/secrets.key /tmp/secrets.key
   sudo mv /tmp/secrets.key /etc/duowave/secrets.key
   sudo chown 1000:1000 /etc/duowave/secrets.key && sudo chmod 400 /etc/duowave/secrets.key
   ```

   На новом сервере, где хаба ещё нет, ключ делают сами: `openssl rand -base64 32`, вывод в тот же файл.
2. В `.env` допишите рецепт: `COMPOSE_FILE=compose.yaml:deploy/server/tailscale.yaml:deploy/server/key.yaml`.
3. `docker compose up -d`. Пульт открывается, ключи моделей на месте.
4. Только после этого удалите ключ из тома: `docker compose exec gateway rm /data/state/secrets.key`. Пока он там,
   шлюз пишет об этом в журнал.

Без файла ключа шлюз не запускается и пишет почему. Новый ключ он сам не делает: с новым ключом старые секреты уже не
открыть.

## Копия дома

`duowave backup` делает одну зашифрованную копию: база и ключ секретов, под фразой-паролем. Шлюз при этом работает
дальше, база не меняется. Копию держите не на этом сервере, а фразу отдельно от копии: без фразы копию не открыть.

```sh
docker compose exec gateway duowave backup --to /data/home.dwb        # фразу спросит дважды
docker compose cp gateway:/data/home.dwb ./duowave-$(date +%F).dwb
docker compose exec gateway rm /data/home.dwb
```

Затем заберите файл к себе (`scp`) и удалите его с сервера. Фразу можно дать и через `DUOWAVE_BACKUP_PASSPHRASE`.
Копия не включает проекты из `/projects`: они в git.

Восстановление на новом сервере, пока шлюз не запущен и тома пустые:

```sh
docker compose -f compose.yaml run --rm --no-deps -v "$PWD/home.dwb:/tmp/home.dwb:ro" gateway \
  duowave restore --from /tmp/home.dwb
```

Хаб с базой поверх не восстановится: сначала уберите старую базу сами. Ключ ляжет в том рядом с базой. Если ключ
держите отдельно, перенесите его, как сказано выше. Потом `docker compose up -d`.

## Обновление

```sh
docker compose pull && docker compose up -d
```

Шлюз с Tailscale или NetBird работает в сети их контейнера. Если вы перезапустили только `tailscale` или `netbird`
вручную (`docker restart …`), перезапустите и шлюз: `docker compose restart gateway`.
