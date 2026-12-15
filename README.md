<div align="center">

# 📡 Nodara

**English** · [Bahasa Indonesia](README.id.md)

### JSON remote configuration for Android players over MQTT

**Rust + Axum** · **React + TypeScript** · **MySQL/MariaDB** · **MQTT**

**License:** [Apache-2.0](LICENSE)

Manage configuration in a dashboard, select one or many players, deliver the complete JSON over MQTT, and see each player's acknowledgment.

</div>

> [!IMPORTANT]
> Nodara focuses on **remote configuration and feature flags**. MQTT carries the complete JSON, rather than a notification that makes the player fetch JSON from an API. The Android app must read each key for that key to change app behavior.

## 🧭 Contents

- [Purpose and data flow](#-purpose-and-data-flow)
- [Current feature status](#-current-feature-status)
- [Understanding the dashboard](#-understanding-the-dashboard)
- [Run in simulation mode](#-run-in-simulation-mode)
- [Run with a real database and MQTT broker](#-run-with-a-real-database-and-mqtt-broker)
- [Connect an Android player](#-connect-an-android-player)
- [Send your first configuration](#-send-your-first-configuration)
- [MQTT topics and API](#-mqtt-topics-and-api)
- [Security](#-security)
- [License](#-license)
- [Verification and troubleshooting](#-verification-and-troubleshooting)
- [Project layout](#-project-layout)

## 🎯 Purpose and data flow

Nodara was built to replace the **Firebase Remote Config** use case in an Android player. An administrator can change runtime flags or settings in the dashboard and send them to one or many players without waiting for the next startup fetch.

**About the name:** “Nodara” was established as a product name in the initial design. It has no documented expansion or official philosophy; the subtitle above describes what the product actually does.

```mermaid
sequenceDiagram
    actor Admin
    participant UI as React dashboard
    participant API as Rust backend
    participant DB as MySQL / MariaDB
    participant MQTT as MQTT broker
    participant Player as Android player

    Admin->>UI: Select players + enter JSON + Send
    UI->>API: Create deployment
    API->>DB: Store revision and desired config
    API->>MQTT: PUBLISH config/desired (QoS 1, retained)
    MQTT-->>Player: Complete JSON configuration
    Player->>Player: Verify checksum and save locally
    Player->>MQTT: PUBLISH config/ack (APPLIED / FAILED)
    MQTT-->>API: Player acknowledgment
    API->>DB: Store reported version and status
    UI-->>Admin: Show delivery result
```

The **database** stores devices, parameter definitions, templates, revisions, and deployment results. The **broker** delivers JSON to players. A `retained` desired message can be received again when a player subscribes after reconnecting.

## ✅ Current feature status

| Area | Current state |
| --- | --- |
| Backend and dashboard | Rust Axum API, React dashboard, authentication, roles, audit logs, and Swagger UI are implemented. |
| Database | MySQL repository with automatic migrations. Local testing has also used MariaDB XAMPP 10.4. |
| Real MQTT | The backend can publish complete JSON and receive player presence and acknowledgments. |
| Delivery targets | One player, several players, a group, or all active players. |
| Templates | Draft, publish, duplicate, and revision flows are available; templates are optional. |
| Simulation mode | Runs without a database or broker. Simulation does not prove that a physical player is connected. |
| Automatic Android registration | **Not implemented yet.** Register the player's Device ID in the dashboard. |
| Key usage in the Android player | JSON is received and saved. In the integration tested so far, `is_auto_restart` is read to change behavior; other keys still need to be wired into Android code. |
| TLS | Supported by the backend. Full JSON over plaintext MQTT requires an explicit development setting and a private broker IP. |

> [!NOTE]
> **APPLIED** means the player acknowledged that valid JSON was received and saved. It does not prove that every key has changed application behavior.

## 🧩 Understanding the dashboard

The table uses the **actual menu labels** shown in the current dashboard.

| Menu | What it does | Needed for a first test? |
| --- | --- | --- |
| **Player Android** | Shows Device ID, player MQTT status, and desired/reported versions. Register the Device ID here. | Yes |
| **Daftar Parameter** | Defines a key's name, type, default, and sensitivity. Adding a key here **does not send** it to Android. | Only for a new key |
| **Kirim Config** | Selects a target, edits JSON, previews the impact, and sends with **Kirim ke Player**. | Yes |
| **Status Pengiriman** | Shows versions, `APPLIED`/`FAILED` acknowledgments, and per-player details. | Yes |
| **Template Config** | Saves reusable JSON values. | Optional |
| **Grup Player** | Lets you address a group of devices. | Optional |
| **MQTT Monitor** | Shows messages recorded by the backend and one selected test topic. It is not a list of all broker clients. | Diagnostics only |

### Definitions, templates, saved rules, and deployments

- **Daftar Parameter** is the dictionary of permitted keys. For example, `is_auto_restart` may be a `BOOLEAN` with default `false`. Register a new key once before sending it.
- **Template Config** is a reusable collection of values. Creating or publishing a template does not send an MQTT message.
- **Simpan sebagai aturan** saves a target and values for future configuration resolution. It does not create a new delivery.
- **Kirim ke Player** creates a revision and deployment, then publishes the JSON over MQTT. Use this button to test a real player.

For a simple change, open **Kirim Config** directly. If the key does not exist yet, open **Fitur lainnya → Daftar Parameter**, add it once, and return to the send page.

## 🚀 Run in simulation mode

Simulation mode helps you explore the dashboard without MySQL or an MQTT broker. Data is held in process memory and returns to the sample dataset after the backend restarts.

**Requirements:** Rust toolchain/Cargo, Node.js/npm capable of running Vite 6, and two terminals. Start in the directory containing this README.

For a new installation, create the backend configuration **only if it does not already exist**:

```bash
test -e apps/server/.env || cp .env.example apps/server/.env
```

Set these values in `apps/server/.env`:

```dotenv
APP_ENV=development
MOCK_MODE=true
MOCK_AUTH_ENABLED=true
HTTP_HOST=127.0.0.1
HTTP_PORT=1512
MQTT_ENABLED=false
```

**Terminal 1 — backend:**

```bash
cd apps/server
cargo run
```

**Terminal 2 — dashboard:**

```bash
cd apps/dashboard
npm ci
npm run dev
```

Open **http://localhost:5174**. The health endpoint is **http://127.0.0.1:1512/api/v1/system/health** and Swagger UI is at **http://127.0.0.1:1512/docs**. Simulation mode seeds the local example account `superadmin@fleet.local` with password `MockAdmin#2026!`; this account is for local simulation only.

## 🗄️ Run with a real database and MQTT broker

### 1. Prepare the database

The backend uses a MySQL connection URL. You can use MySQL 8.x; this project has also been tested locally with MariaDB XAMPP 10.4. **phpMyAdmin is a database management UI**: `http://localhost/phpmyadmin` is not a `DATABASE_URL`.

For a **new database**, run this example SQL as a database administrator. Replace the example password first:

```sql
CREATE DATABASE remote_config CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
CREATE USER 'nodara_app'@'127.0.0.1' IDENTIFIED BY 'replace-with-a-strong-password';
GRANT ALL PRIVILEGES ON remote_config.* TO 'nodara_app'@'127.0.0.1';
```

If `remote_config` already exists, use its existing database and account. The backend runs any unapplied migrations at startup; existing data does not need to be imported again.

### 2. Prepare the MQTT broker

Both the **backend** and the **Android player** must be able to reach the broker. The backend account needs permission to publish desired config and subscribe to status/ACK topics. A player account needs permission to read its desired topic and write its status/ACK topics. Give the backend a unique `MQTT_CLIENT_ID` so another client does not disconnect it.

> [!TIP]
> `MQTT_HOST=127.0.0.1` points to the **backend PC itself**. The same address entered on Android points to the Android device itself. If the broker is on another PC, use an IP address or DNS name reachable from each machine.

### 3. Edit the right file: `apps/server/.env`

When `cargo run` starts in `apps/server`, the backend reads **`apps/server/.env`**. The root `.env` is a different file; changing only the root file does not change that backend process.

This example is for **development on a LAN without TLS**. Replace the host, usernames, and all secret placeholders with values for your installation:

```dotenv
APP_ENV=development
MOCK_MODE=false
MOCK_AUTH_ENABLED=false

HTTP_HOST=127.0.0.1
HTTP_PORT=1512
CORS_ORIGIN=http://localhost:5174

DATABASE_DRIVER=mysql
DATABASE_URL=mysql://nodara_app:<database-password>@127.0.0.1:3306/remote_config
DATABASE_MAX_CONNECTIONS=20
INITIAL_ADMIN_PASSWORD=<initial-admin-password>
CONFIG_SECRET_KEY_HEX=<64-hex-characters>

MQTT_ENABLED=true
MQTT_HOST=192.168.1.10
MQTT_PORT=1883
MQTT_CLIENT_ID=rcp-server-01
MQTT_USERNAME=<backend-broker-username>
MQTT_PASSWORD=<backend-broker-password>
MQTT_TLS_ENABLED=false
MQTT_ALLOW_INSECURE_DEV_CONFIG=true
```

- URL-encode special characters such as `@`, `:`, `/`, and `#` in the password part of `DATABASE_URL`.
- Generate an encryption key once with `openssl rand -hex 32`. Put the result in `CONFIG_SECRET_KEY_HEX` and keep a private backup. This key protects values marked as sensitive.
- `INITIAL_ADMIN_PASSWORD` is used only when the users table is empty; changing it **does not reset** an existing user's password. On a new database with `MOCK_AUTH_ENABLED=false`, the initial account is `admin@fleet.local`.
- Full JSON over plaintext is permitted only when `APP_ENV=development`, `MQTT_TLS_ENABLED=false`, and `MQTT_HOST` is a private or loopback IP address.

### 4. Start and inspect both services

**Terminal 1 — backend**, starting at the project root:

```bash
cd apps/server
cargo run
```

**Terminal 2 — dashboard**, starting at the project root:

```bash
cd apps/dashboard
npm ci
npm run dev
```

From another terminal, check the backend:

```bash
curl -fsS http://127.0.0.1:1512/api/v1/system/health
```

Look for `app_mode: connected`, a ready database, and `mqtt_status: Connected`. **Backend Connected proves only that the server reached the broker.** Check Android separately in **Player Android**. Restart the Rust process after editing `apps/server/.env`.

## 📱 Connect an Android player

1. Find the **Device ID** in the player's diagnostics screen.
2. In the dashboard, open **Player Android → Register Device** and enter that Device ID **exactly**. Automatic MQTT registration is not implemented yet.
3. On the player, open **System Diagnostics → Atur Nodara MQTT**. Enter the host, port, username, and password of an account that actually exists on the broker.
4. For a debug APK testing on LAN port `1883`, turn off **Gunakan TLS** and enable the backend development plaintext setting above. For real use, configure a TLS listener and enable **Gunakan TLS**.
5. Reopen the player or reconnect MQTT. The dashboard's MQTT Player column should become **ONLINE**.

The **Device ID** selects the MQTT topic and dashboard device row. The **MQTT username** authenticates to the broker. They may differ if the broker ACL permits the device's topics. If the player connected before its Device ID was registered in the dashboard, reconnect it so it sends `ONLINE` again.

## ✉️ Send your first configuration

Use test values without tokens or passwords while the broker still uses plaintext port `1883`.

1. Open **Player Android** and confirm that the target player is **ONLINE** in the MQTT Player column.
2. Open **Fitur lainnya → Daftar Parameter**. Search for `is_auto_restart`. If it is missing, click **Add Parameter**, create `is_auto_restart` as a `BOOLEAN`, and save. This is a one-time step per key.
3. Open **Kirim Config**. Under **Kirim ke**, choose **Satu player** and select the target player.
4. Keep the template selector on **Tulis JSON sendiri** and enter:

   ```json
   {
     "is_auto_restart": false
   }
   ```

5. Click **Periksa tujuan**, then **Kirim ke Player**.
6. Open **Status Pengiriman**. Inspect the deployment and wait for an **APPLIED** ACK. Under **Player Android**, `Desired / Reported` versions should match after a valid acknowledgment.

For **one-to-many**, choose **Beberapa player** and select multiple Device IDs. **Grup player** uses a previously created group. **Semua player** targets all active devices. If you often send the same JSON, create and publish a **Template Config**, then select that template on **Kirim Config**.

## 📨 MQTT topics and API

| Direction | Topic | Purpose |
| --- | --- | --- |
| Backend → player | `fleet/v1/devices/{deviceId}/config/desired` | Desired JSON; QoS 1, retained. |
| Player → backend | `fleet/v1/devices/{deviceId}/status` | `ONLINE` / `OFFLINE`; the player also uses a Last Will. |
| Player → backend | `fleet/v1/devices/{deviceId}/config/ack` | Version, checksum, correlation ID, and `APPLIED` / `FAILED` result. |

The desired message includes the complete `config` object and `config_json` for a byte-level UTF-8 checksum. The player verifies Device ID, version, and checksum before saving. MQTT Monitor shows sanitized data; it is not a place to inspect raw tokens or every client connected to the broker.

The API lives under `/api/v1`; Swagger UI is at `/docs`. Example body for `POST /api/v1/deployments` after logging in as a user with publish permission:

```json
{
  "target_type": "SINGLE_DEVICE",
  "target_ids": ["player-01"],
  "profile_id": null,
  "config_values": {"is_auto_restart": false},
  "change_reason": "First remote configuration test"
}
```

Log in with `POST /api/v1/auth/login` and body `{"email":"...","password":"..."}`. The deployment endpoint accepts the login session cookie or an `Authorization: Bearer <token>` header using the token returned by login. A request without authentication returns `UNAUTHORIZED`.

## 🔐 Security

**Development LAN:** `MQTT_ALLOW_INSECURE_DEV_CONFIG=true` allows complete JSON over plaintext port `1883` when all development conditions are met. Plaintext is available in the Android debug APK only. **MQTT credentials and JSON can be read by someone observing the network**; use test data on a closed LAN.

**Real use:** configure an MQTT TLS listener, usually on port `8883`, with a valid certificate for the broker hostname. Set `MQTT_TLS_ENABLED=true` and `MQTT_ALLOW_INSECURE_DEV_CONFIG=false`. Use per-player accounts and ACLs. Values marked sensitive are encrypted in the database using `CONFIG_SECRET_KEY_HEX`, but the desired `retained` configuration remains on the broker until it is replaced or cleared. Restrict access to the broker and its topics.

Do not commit `.env`, database dumps, broker passwords, or encryption keys. The project `.gitignore` already excludes `.env`.

## 📜 License

Nodara's original code and documentation in this repository are provided under the [Apache License, Version 2.0](LICENSE). Third-party dependencies retain their own licenses. This repository's license does not cover separate Android player projects.

## 🧪 Verification and troubleshooting

**Backend**, starting at the project root:

```bash
cd apps/server
cargo fmt --check
cargo check
cargo test
```

**Dashboard**, starting at the project root in another terminal:

```bash
cd apps/dashboard
npm ci
npm run build
```

Cargo tests and a dashboard build do not prove that a physical Android player received JSON. Check `ONLINE`, the deployment, and the acknowledgment separately.

| Symptom | First check |
| --- | --- |
| MySQL pool timeout on startup | Check database service, host, port, and account in `DATABASE_URL`. phpMyAdmin is not the database address. |
| Backend `Connected`, player `UNKNOWN` | Check registered Device ID, player's MQTT host/port/account, and reconnect the player. |
| Broker replies `not authorised` | Match the broker username and password, then inspect topic ACLs. |
| `Unknown configuration key` | Register the key and type in **Daftar Parameter**, then retry. |
| Sent but not `APPLIED` | Inspect player presence, desired subscription, ACK permission, and deployment details. `QUEUED_MQTT` does not mean the player received the config. |
| `APPLIED` but no behavior changes | Confirm the Android code reads that key. In the Android integration tested so far, only `is_auto_restart` is wired to behavior. |
| MQTT Monitor is empty | The monitor follows one selected test topic and application-recorded messages, not every broker topic. |
| Vite blocks the website host | Add the hostname to `server.allowedHosts` in `apps/dashboard/vite.config.ts`, then restart Vite. |

## 🗂️ Project layout

```text
remote-config-platform/
├── .env.example             # Example; copy to apps/server/.env
├── apps/
│   ├── server/              # Rust Axum API, repositories, MQTT, SQL migrations
│   │   ├── migrations/mysql/
│   │   └── src/
│   └── dashboard/           # React, Vite, admin screens
│       └── src/
├── docs/                    # Local technical documentation
├── LICENSE                  # Apache License 2.0
├── README.md                # English
└── README.id.md             # Bahasa Indonesia
```

Further documentation in the local checkout:

- [Dashboard user guide](docs/06-DASHBOARD-USER-GUIDE.md)
- [Autostart and broker connection](docs/18-AUTOSTART-DASHBOARD-DAN-MQTT.md)
- [Real MQTT payload, TLS, and broker ACLs](docs/19-REAL-MQTT-REMOTE-CONFIG.md)
- [Local MariaDB XAMPP](docs/20-MARIADB-XAMPP-LOKAL.md)

> [!NOTE]
> `docs/` is currently ignored by `.gitignore`. These links work in the local checkout, but the documents will not automatically accompany a published Git repository. This README includes the complete primary workflow so it can stand on its own.

---

<div align="center">

**📡 One dashboard · One or many players · JSON over MQTT**

</div>
