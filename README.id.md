<div align="center">

# 📡 Nodara

**Bahasa Indonesia** · [English](README.md)

### Remote config JSON untuk Android player melalui MQTT

**Rust + Axum** · **React + TypeScript** · **MySQL/MariaDB** · **MQTT**

**Lisensi:** [Apache-2.0](LICENSE)

Kelola konfigurasi dari dashboard, pilih satu atau banyak player, kirim JSON lengkap melalui MQTT, lalu lihat konfirmasi dari player.

</div>

> [!IMPORTANT]
> Nodara berfokus pada **remote config dan feature flag**. MQTT membawa JSON lengkap, bukan sekadar pemicu untuk mengambil JSON dari API. Player harus membaca setiap key agar nilainya benar-benar mengubah perilaku aplikasi.

## 🧭 Daftar isi

- [Tujuan dan cara kerja](#-tujuan-dan-cara-kerja)
- [Status fitur](#-status-fitur)
- [Memahami menu dashboard](#-memahami-menu-dashboard)
- [Menjalankan mode simulasi](#-menjalankan-mode-simulasi)
- [Menjalankan dengan MySQL dan MQTT nyata](#-menjalankan-dengan-mysql-dan-mqtt-nyata)
- [Menghubungkan Android player](#-menghubungkan-android-player)
- [Kirim config pertama](#-kirim-config-pertama)
- [Topik MQTT dan API](#-topik-mqtt-dan-api)
- [Keamanan](#-keamanan)
- [Lisensi](#-lisensi)
- [Pengujian dan troubleshooting](#-pengujian-dan-troubleshooting)
- [Struktur proyek](#-struktur-proyek)

## 🎯 Tujuan dan cara kerja

Nodara dibuat sebagai pengganti kebutuhan **Firebase Remote Config** pada Android player. Admin dapat mengubah flag atau pengaturan runtime dari dashboard dan mengirimkannya ke satu atau banyak player tanpa menunggu pengambilan config pada startup berikutnya.

**Tentang nama:** “Nodara” adalah nama produk yang ditetapkan pada rancangan awal. Tidak ada kepanjangan atau filosofi resmi; deskripsi di atas menjelaskan fungsi sebenarnya.

```mermaid
sequenceDiagram
    actor Admin
    participant UI as Dashboard React
    participant API as Backend Rust
    participant DB as MySQL / MariaDB
    participant MQTT as Broker MQTT
    participant Player as Android Player

    Admin->>UI: Pilih player + isi JSON + Kirim
    UI->>API: Buat deployment
    API->>DB: Simpan revisi dan desired config
    API->>MQTT: PUBLISH config/desired (QoS 1, retained)
    MQTT-->>Player: JSON konfigurasi lengkap
    Player->>Player: Validasi checksum dan simpan lokal
    Player->>MQTT: PUBLISH config/ack (APPLIED / FAILED)
    MQTT-->>API: ACK player
    API->>DB: Simpan reported version dan status
    UI-->>Admin: Tampilkan hasil pengiriman
```

**Database** menyimpan perangkat, parameter, template, revisi, dan hasil pengiriman. **Broker** mengantar JSON ke player. Pesan desired yang `retained` dapat diterima lagi saat player kembali berlangganan.

## ✅ Status fitur

| Area | Kondisi saat ini |
| --- | --- |
| Backend dan dashboard | Rust Axum API, React dashboard, autentikasi, role, audit log, dan Swagger UI tersedia. |
| Database | Repository MySQL dengan migrasi otomatis. Pengujian lokal juga memakai MariaDB XAMPP 10.4. |
| MQTT nyata | Backend dapat mengirim JSON lengkap dan menerima status serta ACK dari player. |
| Target | Satu player, beberapa player, grup, atau semua player aktif. |
| Template | Draft, publish, duplicate, dan revisi tersedia; pemakaiannya opsional. |
| Mode simulasi | Berjalan tanpa database atau broker; hasilnya bukan bukti koneksi player fisik. |
| Registrasi Android otomatis | **Belum tersedia.** Device ID player masih didaftarkan di dashboard. |
| Pemakaian key pada Android player | JSON diterima dan disimpan. Pada integrasi yang diuji, `is_auto_restart` sudah dibaca untuk mengubah perilaku; key lain masih perlu dihubungkan ke kode Android. |
| TLS | Didukung backend. Plaintext JSON penuh hanya dapat diaktifkan khusus development dengan IP broker privat. |

> [!NOTE]
> **APPLIED** berarti player mengonfirmasi bahwa JSON valid sudah diterima dan disimpan. Status itu tidak membuktikan bahwa setiap key telah mengubah perilaku aplikasi.

## 🧩 Memahami menu dashboard

| Menu | Untuk apa? | Tes pertama |
| --- | --- | --- |
| **Player Android** | Melihat Device ID, status MQTT player, serta versi desired/reported. Device ID didaftarkan di sini. | Ya |
| **Daftar Parameter** | Mendaftarkan nama key, tipe, default, dan apakah nilainya sensitif. **Belum mengirim** ke Android. | Jika key belum ada |
| **Kirim Config** | Memilih tujuan, menulis JSON, memeriksa dampak, lalu menekan **Kirim ke Player**. | Ya |
| **Status Pengiriman** | Melihat versi, ACK `APPLIED`/`FAILED`, dan detail per player. | Ya |
| **Template Config** | Menyimpan JSON untuk dipakai ulang. | Opsional |
| **Grup Player** | Memilih banyak perangkat sebagai satu kelompok. | Opsional |
| **MQTT Monitor** | Melihat pesan yang dicatat backend dan satu topik uji pilihan. Bukan daftar semua klien broker. | Diagnosis |

### Registry, template, aturan, dan deployment

- **Daftar Parameter** adalah kamus key. Misalnya `is_auto_restart` bertipe `BOOLEAN` dan mempunyai default `false`. Key baru harus didaftarkan sekali sebelum bisa dipakai.
- **Template Config** adalah kumpulan nilai yang dapat digunakan berulang. Membuat atau memublikasikan template belum mengirim MQTT.
- **Simpan sebagai aturan** menyimpan target dan nilai untuk resolusi konfigurasi berikutnya. Tombol ini belum membuat pengiriman baru.
- **Kirim ke Player** membuat revisi/deployment dan menerbitkan JSON melalui MQTT. Inilah tombol untuk mencoba perubahan pada player nyata.

Untuk perubahan sederhana, Anda dapat langsung masuk ke **Kirim Config**. Jika key belum ada, buka **Fitur lainnya → Daftar Parameter** sekali, lalu kembali ke halaman kirim.

## 🚀 Menjalankan mode simulasi

Mode ini membantu mempelajari dashboard tanpa MySQL atau broker. Data berada di memori proses dan kembali ke data contoh setelah backend di-restart.

**Prasyarat:** Rust toolchain/Cargo, Node.js/npm yang dapat menjalankan Vite 6, dan dua terminal. Jalankan dari direktori yang berisi README ini.

Pada instalasi baru, buat konfigurasi backend **hanya jika belum ada**:

```bash
test -e apps/server/.env || cp .env.example apps/server/.env
```

Atur `apps/server/.env`:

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

Buka **http://localhost:5174**. Health API ada di **http://127.0.0.1:1512/api/v1/system/health** dan Swagger UI di **http://127.0.0.1:1512/docs**. Mode simulasi menyediakan akun contoh `superadmin@fleet.local` dengan password `MockAdmin#2026!` dari data seed; akun itu hanya untuk simulasi lokal.

## 🗄️ Menjalankan dengan MySQL dan MQTT nyata

### 1. Siapkan database

Backend memakai URL koneksi MySQL. MySQL 8.x dapat dipakai; pengujian lokal proyek ini juga memakai MariaDB XAMPP 10.4. **phpMyAdmin adalah antarmuka untuk melihat database**, sehingga `http://localhost/phpmyadmin` bukan nilai `DATABASE_URL`.

Untuk **database baru**, contoh SQL berikut dijalankan sebagai administrator database. Ganti password contoh terlebih dahulu:

```sql
CREATE DATABASE remote_config CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
CREATE USER 'nodara_app'@'127.0.0.1' IDENTIFIED BY 'ganti-dengan-password-kuat';
GRANT ALL PRIVILEGES ON remote_config.* TO 'nodara_app'@'127.0.0.1';
```

Jika database `remote_config` sudah ada, gunakan database dan akun yang ada. Backend menjalankan migrasi yang belum diterapkan saat startup; tidak perlu mengimpor ulang data yang sudah tersedia.

### 2. Siapkan broker MQTT

Broker harus dapat dijangkau **backend** dan **Android player**. Akun backend perlu izin publish desired dan subscribe status/ACK. Akun player perlu izin membaca desired miliknya dan menulis status/ACK miliknya. `MQTT_CLIENT_ID` backend harus unik agar koneksi lain tidak memutusnya.

> [!TIP]
> `MQTT_HOST=127.0.0.1` berarti broker berada pada **PC backend**. Host `127.0.0.1` pada Android berarti Android itu sendiri. Jika broker ada di PC lain, isi IP/DNS yang dapat dijangkau oleh masing-masing mesin.

### 3. Isi file yang benar: `apps/server/.env`

Saat `cargo run` dijalankan dari `apps/server`, backend membaca **`apps/server/.env`**. File `.env` di root proyek berbeda; mengubah file root saja tidak mengubah proses itu.

Contoh berikut untuk **development LAN tanpa TLS**. Ganti host, username, dan setiap placeholder rahasia:

```dotenv
APP_ENV=development
MOCK_MODE=false
MOCK_AUTH_ENABLED=false

HTTP_HOST=127.0.0.1
HTTP_PORT=1512
CORS_ORIGIN=http://localhost:5174

DATABASE_DRIVER=mysql
DATABASE_URL=mysql://nodara_app:<password-database>@127.0.0.1:3306/remote_config
DATABASE_MAX_CONNECTIONS=20
INITIAL_ADMIN_PASSWORD=<password-admin-awal>
CONFIG_SECRET_KEY_HEX=<64-karakter-hex>

MQTT_ENABLED=true
MQTT_HOST=192.168.1.10
MQTT_PORT=1883
MQTT_CLIENT_ID=rcp-server-01
MQTT_USERNAME=<username-backend-di-broker>
MQTT_PASSWORD=<password-backend-di-broker>
MQTT_TLS_ENABLED=false
MQTT_ALLOW_INSECURE_DEV_CONFIG=true
```

- Password database dengan karakter khusus seperti `@`, `:`, `/`, atau `#` perlu **URL encoding** pada bagian password di `DATABASE_URL`.
- Buat kunci sekali dengan `openssl rand -hex 32`. Simpan hasilnya sebagai `CONFIG_SECRET_KEY_HEX` dan backup secara privat. Kunci ini dipakai untuk nilai yang ditandai sensitif.
- `INITIAL_ADMIN_PASSWORD` hanya dipakai saat tabel user masih kosong; mengubahnya **tidak mereset** password akun lama. Pada database baru dengan `MOCK_AUTH_ENABLED=false`, akun awalnya `admin@fleet.local`.
- Mode plaintext JSON penuh hanya diterima jika `APP_ENV=development`, `MQTT_TLS_ENABLED=false`, dan `MQTT_HOST` berupa IP privat atau loopback.

### 4. Jalankan dan periksa

**Terminal 1 — backend**, mulai dari root proyek:

```bash
cd apps/server
cargo run
```

**Terminal 2 — dashboard**, mulai dari root proyek:

```bash
cd apps/dashboard
npm ci
npm run dev
```

Setelah backend menyala, cek dari terminal lain:

```bash
curl -fsS http://127.0.0.1:1512/api/v1/system/health
```

Cari `app_mode: connected`, database yang siap, dan `mqtt_status: Connected`. **Connected pada backend hanya membuktikan server tersambung ke broker**; status Android diperiksa pada menu **Player Android**. Restart proses Rust setelah mengubah `apps/server/.env`.

## 📱 Menghubungkan Android player

1. Dapatkan **Device ID** dari diagnostik player.
2. Di dashboard, buka **Player Android → Register Device** dan masukkan Device ID **persis sama**. Registrasi otomatis lewat MQTT belum tersedia.
3. Pada player, buka **System Diagnostics → Atur Nodara MQTT**. Isi host, port, username, dan password akun yang memang ada pada broker.
4. Untuk APK debug yang sedang diuji di LAN port `1883`, matikan **Gunakan TLS** dan aktifkan opsi plaintext development pada backend. Untuk penggunaan nyata, pakai listener TLS dan centang **Gunakan TLS**.
5. Buka kembali player atau sambungkan ulang MQTT. Kolom MQTT Player di dashboard seharusnya berubah menjadi **ONLINE**.

**Device ID** menentukan topik dan baris perangkat di dashboard. **Username MQTT** dipakai untuk login broker; keduanya dapat berbeda jika ACL broker mengizinkannya. Jika player tersambung sebelum Device ID didaftarkan di dashboard, sambungkan ulang player agar pesan `ONLINE` terkirim lagi.

## ✉️ Kirim config pertama

Gunakan nilai uji tanpa token atau password saat broker masih memakai port `1883`.

1. Buka **Player Android** dan pastikan player tujuan berstatus **ONLINE** pada kolom MQTT Player.
2. Buka **Fitur lainnya → Daftar Parameter**. Cari `is_auto_restart`. Jika belum ada, klik **Add Parameter**, buat key `is_auto_restart` bertipe `BOOLEAN`, lalu simpan. Ini dilakukan sekali saja.
3. Buka **Kirim Config**. Pada **Kirim ke**, pilih **Satu player**, lalu centang player tujuan.
4. Biarkan template pada **Tulis JSON sendiri**. Isi:

   ```json
   {
     "is_auto_restart": false
   }
   ```

5. Klik **Periksa tujuan**, lalu **Kirim ke Player**.
6. Buka **Status Pengiriman**. Buka detail deployment dan tunggu ACK **APPLIED**. Di **Player Android**, versi `Desired / Reported` akan sama setelah ACK valid.

Untuk **1 ke banyak**, pilih **Beberapa player** dan centang beberapa Device ID. **Grup player** memakai grup yang sudah dibuat; **Semua player** menargetkan seluruh perangkat aktif. Jika JSON yang sama sering dipakai, simpan melalui **Template Config**, publish templatenya, lalu pilih template itu pada halaman **Kirim Config**.

## 📨 Topik MQTT dan API

| Arah | Topik | Fungsi |
| --- | --- | --- |
| Backend → player | `fleet/v1/devices/{deviceId}/config/desired` | JSON desired; QoS 1, retained. |
| Player → backend | `fleet/v1/devices/{deviceId}/status` | `ONLINE` / `OFFLINE`; player juga memakai Last Will. |
| Player → backend | `fleet/v1/devices/{deviceId}/config/ack` | ACK versi, checksum, correlation ID, serta hasil `APPLIED` / `FAILED`. |

Pesan desired berisi objek `config` lengkap dan `config_json` untuk checksum byte UTF-8. Player memverifikasi Device ID, versi, dan checksum sebelum menyimpan. MQTT Monitor menampilkan data yang disanitasi; ia bukan tempat melihat token mentah atau seluruh klien broker.

API tersedia pada `/api/v1`; Swagger UI ada di `/docs`. Contoh body `POST /api/v1/deployments` setelah login sebagai user yang mempunyai izin publish:

```json
{
  "target_type": "SINGLE_DEVICE",
  "target_ids": ["player-01"],
  "profile_id": null,
  "config_values": {"is_auto_restart": false},
  "change_reason": "Uji remote config pertama"
}
```

Login menggunakan `POST /api/v1/auth/login` dengan body `{"email":"...","password":"..."}`. Endpoint deployment menerima cookie sesi login atau header `Authorization: Bearer <token>` dari respons login. Tanpa autentikasi, responsnya `UNAUTHORIZED`.

## 🔐 Keamanan

**Development LAN:** `MQTT_ALLOW_INSECURE_DEV_CONFIG=true` memungkinkan backend mengirim JSON penuh lewat port `1883` bila seluruh syarat development terpenuhi. Pilihan plaintext Android hanya tersedia pada APK debug. **Username/password MQTT dan JSON dapat terbaca oleh pihak yang mengamati jaringan**; gunakan data uji dan jaringan tertutup.

**Penggunaan nyata:** gunakan listener MQTT TLS, umumnya port `8883`, sertifikat valid untuk hostname broker, `MQTT_TLS_ENABLED=true`, dan `MQTT_ALLOW_INSECURE_DEV_CONFIG=false`. Gunakan akun serta ACL per player. Nilai sensitif dienkripsi di database memakai `CONFIG_SECRET_KEY_HEX`, tetapi konfigurasi desired yang `retained` tetap berada di broker sampai diganti atau dihapus. Batasi akses ke broker dan topiknya.

Jangan commit `.env`, dump database, password broker, atau kunci enkripsi. `.env` sudah termasuk dalam `.gitignore`.

## 📜 Lisensi

Kode dan dokumentasi asli Nodara dalam repositori ini tersedia dengan [Apache License, Version 2.0](LICENSE). Dependensi pihak ketiga tetap memakai lisensinya masing-masing. Lisensi repositori ini tidak mencakup proyek Android player yang terpisah.

## 🧪 Pengujian dan troubleshooting

**Backend**, jalankan dari root proyek:

```bash
cd apps/server
cargo fmt --check
cargo check
cargo test
```

**Dashboard**, jalankan dari root proyek pada terminal lain:

```bash
cd apps/dashboard
npm ci
npm run build
```

Tes Cargo dan build dashboard tidak membuktikan Android fisik sudah menerima JSON; cek status `ONLINE`, deployment, dan ACK secara terpisah.

| Gejala | Pemeriksaan pertama |
| --- | --- |
| Startup gagal dengan pool MySQL timeout | Pastikan database berjalan, host/port/user pada `DATABASE_URL` benar. phpMyAdmin bukan alamat database. |
| Backend `Connected`, player `UNKNOWN` | Periksa Device ID yang terdaftar, host/port dan akun MQTT player, lalu sambungkan ulang. |
| Broker menjawab `not authorised` | Cocokkan username/password dengan akun broker dan periksa ACL topik player. |
| `Unknown configuration key` | Daftarkan nama dan tipe key di **Daftar Parameter**, lalu ulangi pengiriman. |
| Terkirim tetapi belum `APPLIED` | Periksa status player, subscription desired, izin ACK, dan detail deployment. `QUEUED_MQTT` belum berarti player menerima config. |
| `APPLIED` tetapi flag tidak mengubah perilaku | Pastikan kode Android membaca key tersebut. Pada integrasi Android yang diuji, baru `is_auto_restart` yang terhubung ke perilaku. |
| MQTT Monitor kosong | Monitor hanya mengikuti topik uji yang dipilih dan pesan aplikasi yang dicatat, bukan semua topik broker. |
| Host website diblokir Vite | Sesuaikan `server.allowedHosts` di `apps/dashboard/vite.config.ts`, lalu restart Vite. |

## 🗂️ Struktur proyek

```text
remote-config-platform/
├── .env.example             # Contoh; salin ke apps/server/.env
├── apps/
│   ├── server/              # Rust Axum API, repository, MQTT, migrasi SQL
│   │   ├── migrations/mysql/
│   │   └── src/
│   └── dashboard/           # React, Vite, halaman admin
│       └── src/
├── docs/                    # Dokumen teknis lokal
├── LICENSE                  # Apache License 2.0
├── README.md                # English
└── README.id.md             # Bahasa Indonesia
```

Dokumentasi tambahan pada checkout lokal:

- [Panduan pengguna dashboard](docs/06-DASHBOARD-USER-GUIDE.md)
- [Autostart dan koneksi broker](docs/18-AUTOSTART-DASHBOARD-DAN-MQTT.md)
- [Payload MQTT, TLS, dan ACL](docs/19-REAL-MQTT-REMOTE-CONFIG.md)
- [MariaDB XAMPP lokal](docs/20-MARIADB-XAMPP-LOKAL.md)

> [!NOTE]
> Direktori `docs/` saat ini diabaikan oleh `.gitignore`. Tautan di atas bekerja pada checkout lokal, tetapi dokumen itu tidak otomatis ikut ke repository Git yang dipublikasikan. README ini memuat alur utama secara lengkap agar tetap dapat dipakai sendiri.

---

<div align="center">

**📡 Satu dashboard · Satu atau banyak player · JSON melalui MQTT**

</div>
