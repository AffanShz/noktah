# Changelog

Format mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/),
versi mengikuti [SemVer](https://semver.org/lang/id/).

## [2.5.0] - 2026-12-26

### Ditambahkan
- **Geser Antarhalaman** — berganti menu memakai animasi geser sesuai urutan ikon navbar, dan garis penanda ikut meluncur (PR #68).
- **Lirik Berjalan** — lirik panjang di notch kecil bergeser sampai kata terakhir sebelum barisnya berganti (PR #68).
- **Idle Tanpa Lirik** — lagu tanpa lirik kembali ke tampilan idle bila sampul dan equalizer dimatikan (PR #68).

### Diperbaiki
- Sisa waktu lagu tidak lagi terpotong, dan lirik satu halaman tidak tertimpa tombol (PR #68).
- Kotak input Ask dan kotak perintah Agent tampil utuh (PR #68).
- Izin agent tetap bisa dijawab walau halaman Agent dimatikan di Setelan (PR #68).
- Grafik Sistem tidak lagi menimpa angka; Beranda, Fokus, dan Tugas dirapikan (PR #68).
- Ikon kontrol di notch kecil tampil benar, dan CPU tampil sebelum RAM (PR #68).
- Notifikasi pindah ke atas sehingga tidak menutupi tombol putar (PR #68).
- Setelan: teks tidak bertabrakan, slider mengikuti warna aksen, dan urutan pilihan dibetulkan (PR #68).

### Perubahan Lain
- Tes merender tiap halaman tanpa membuka aplikasi dan gagal bila ada teks terpotong (PR #68).

## [2.4.0] - 2026-12-24

### Ditambahkan
- **Geser Notch** — seret notch tertutup ke kiri/kanan atau atur lewat slider; bawaan mati, posisi mengikuti lebar layar (PR #66).
- **Isi Beranda Bisa Dipilih** — kuota token, tugas, timer fokus, CPU & RAM, atau tidak ada; kuota tidak diambil bila tidak tampil (PR #66).
- **Lirik Satu Halaman** — tombol lirik berganti antara pemutar + lirik dan lirik saja (PR #66).

### Diperbaiki
- Popup lirik, pin, dan tugas fokus tidak lagi terpotong di bawah panel (PR #66).
- Rak berkas menjadi satu baris sehingga daftar tugas tetap terlihat (PR #66).
- Notch dipusatkan ulang saat resolusi, skala, atau monitor berubah (PR #66).
- Notch membuka tepat waktu saat kursor diam, dan klik maskot tepat di gambarnya (PR #66).
- Ganti lagu tanpa lirik menampilkan sampul, judul, dan artis (PR #66).
- Maskot dan judul berjalan mengikuti setelan kurangi gerak Windows (PR #66).
- Halaman Fokus, rak berkas, dan pesan lirik kosong mengikuti bahasa aplikasi (PR #66).

### Perubahan Lain
- Bump `chrono` 0.4.45 → 0.4.46 (PR #65).

## [2.3.0] - 2026-12-20

### Ditambahkan
- **Agenda Berulang `RRULE` & Jendela 48 Jam (`calendar`, `calendar_worker`, `sync`)** — mendukung ekspansi `FREQ=DAILY` / `FREQ=WEEKLY` dengan `INTERVAL`, `COUNT` (menghitung `EXDATE` per RFC 5545 §3.8.5.3), `UNTIL`, `BYDAY` non-ordinal + `WKST`, `EXDATE` baris tunggal/jamak/koma, serta override `RECURRENCE-ID` (termasuk `STATUS:CANCELLED`), aman terhadap DST dengan batas iterasi `MAX_RECURRENCE_STEPS = 50_000` dan flag `recurrence_unsupported` untuk pola yang belum didukung (#46, PR #58).
- **Hitung Mundur Rapat, Pengingat Opsional, & Tombol Gabung HTTPS (`calendar`, `home`, `settings`, `persistence`, `frame`)** — mengekstrak URL rapat dengan prioritas `X-GOOGLE-CONFERENCE` > `CONFERENCE` > `URL` > `LOCATION` > `DESCRIPTION` (mengabaikan `VALARM`), validator ketat HTTPS-only + pratinjau domain, pengingat `calendar_reminder_minutes` (default `5`, `0` = mati) tersimpan di `calendar_reminders.json` dengan penghormatan Fokus DND/reschedule/batal, serta tombol **Gabung/Join** yang hanya membuka browser saat diklik dan terpisah dari hitbox `home_buka_musik` (#50, PR #62).
- **Riwayat Pengingat Tugas, Aksi Tunda/Selesai, & Ringkasan Pasca-DND (`reminders`, `tasks`, `persistence`, `frame`, `render`)** — menambahkan riwayat lokal terbatas (`reminder_history.json`, maks `50`) dengan tombol hapus riwayat tanpa menghapus tugas, aksi **Tunda** (`5m`/`10m`/`30m`) dan **Selesai** per ID tugas (mereset `notified_at` hanya untuk tugas terpilih), ringkasan pasca-DND tanpa banjir banner saat `>= 2` tugas tertunda, label ID/EN lengkap, dan navigasi keyboard (`Up`/`Down`/`J`/`K`/`1`/`2`/`3`/`D`/`H`) dengan penutupan panel non-destruktif (#47, PR #60).
- **Offset Lirik Per Lagu, Pemilih Sumber, Impor `.lrc` Lokal, & Pin Baris (`lyric_prefs`, `lyrics_client`, `music`, `settings`, `sync`, `render`)** — menyatukan highlight, mini pill, dan click-to-seek pada `effective_lyric_offset_ms` dengan reset khusus offset & fallback global (`lyric_prefs.json`), isolasi cache per sumber (`Auto`/`LRCLIB`/`KuGou`/`NetEase`/impor `.lrc` lokal), validasi ketat file `.lrc` tanpa merusak lirik sebelumnya, guard privasi *fail-closed* agar file lokal tidak dikirim ke layanan eksternal tanpa izin eksplisit (dengan jalur opt-in `local_lines`), serta pin baris favorit lintas sumber yang tetap menjaga kontrol `#31` & `CONTENT_BOTTOM = 132.0` (#51, PR #61).
- **Pomodoro Terhubung Tugas, Target Harian, Tawaran Istirahat, & Konfirmasi Pasca-Sleep (`model`, `focus`, `settings`, `platform`, `os`, `frame`)** — migrasi aman `pomodoro.json` (`#[serde(default)]`), tautan opsional ke ID tugas dengan snapshot judul agar riwayat tetap terbaca bila tugas dihapus (timer selesai tidak menandai tugas selesai), target sesi harian (`daily_focus_target`) & rekap durasi fokus murni (pause & break = `0` detik), prompt `OfferBreak` (`LongBreak` tiap sesi ke-4), dan `ConfirmResume` pasca-sleep via `WM_POWERBROADCAST` + fallback selisih jam dinding vs monotonic tanpa hitung ganda (#52, PR #59).

### Diperbaiki
- **Konversi `TZID` & Acara Sepanjang Hari Lokal (`calendar`, `home`, `i18n`)** — menambahkan `chrono-tz = "0.10"`, mem-parse parameter `TZID`/`VALUE=DATE` secara case-insensitive/berkutip, membedakan trailing `Z` vs floating vs `TZID` (menolak `TZID` tak dikenal tanpa fallback ke zona lokal), menyelaraskan acara sepanjang hari ke `00:00` lokal termasuk hari DST 23/25 jam, serta melokalisasi ID/EN status agenda, satuan waktu, judul kosong, dan jumlah tugas di Beranda (#43, #44, #48, PR #53).
- **Akurasi Jeda Frame Panjang Pomodoro (`model`, `frame`)** — mengganti loop `secs.min(3600)` menjadi pengurangan terbatas `PomodoroState::advance(elapsed_secs: u64)` dengan stabilitas penuh saat paused (#45, PR #54).
- **Antrean Pengingat Tugas Bersamaan (`app`, `persistence`, `frame`, `render`)** — memisahkan antrean FIFO `ActiveReminder` + `reminder_queue` dari `banner`, menandai `notified_at` hanya untuk item yang benar-benar tampil, menambahkan DND guard anti-spin `16 ms`, klik-dismiss, dan perlindungan suffix `(+N)` (#42, PR #55).
- **Kontrol Perkecil, Real-Time, & Persistensi Ukuran Lirik (`settings`, `music`, `render`)** — menambahkan tombol stepper `−`/`+`, pembaruan *real-time*, dan penyimpanan persisten untuk `lyric_font_size` dan `mini_font_scale` (#31, PR #38).

### Perubahan Lain
- **Pemisahan Tes Win32 & Job CI Linux (`os.rs`, `hook/src/main.rs`, `native-preview.yml`)** — membatasi tes Win32 dengan `#[cfg(windows)]`, memakai fixture path portabel lintas platform, serta menambahkan job CI Linux `test-linux` (`ubuntu-latest`) untuk `noktah-core` dan `noktah-hook` (#49, PR #56).
- **Pembaruan Dependensi & CI** — bump `ureq` `2.12.1` → `3.5.2` → `3.6.0` (PR #6, #40), `serde` `1.0.229` → `1.0.230` (PR #39), `serde_json` `1.0.154` → `1.0.157` (PR #41), `azure/trusted-signing-action` `0.5.0` → `2.0.0` (PR #30), dan pembatasan helper uji `dismiss_active_calendar_reminder` ke `#[cfg(test)]` agar nol warning MSVC.

## [2.2.1] - 2026-12-06

### Diperbaiki
- **Keamanan, IPC, WASAPI, & Self-Updater (`markdown`, `ipc`, `hook`, `audio`, `updater`, `secret`, `os`)** — menghilangkan eksekusi `cmd /C start` pada tautan Markdown dan Settings, menunggu `GetOverlappedResult` setelah `CancelIoEx` agar bebas UAF stack, mengganti `stop_event` IPC ke `Arc<StopEvent>` dengan loop baca/tulis penuh + `PIPE_REJECT_REMOTE_CLIENTS` + batas klien serentak, memvalidasi format/alignment/CoTaskMemFree & hot-swap perangkat di WASAPI loopback, mencegah path traversal `..` & memakai path absolut System32 + UTF-8 BOM di self-updater, membatasi pembacaan clipboard dengan `GlobalSize`, menambahkan `CRYPTPROTECT_UI_FORBIDDEN` + zeroize pada DPAPI, serta meredaksi `api_key` pada `fmt::Debug`.
- **Logika Inti `noktah-core` (`calendar`, `translit`, `format`, `reminders`, `lrc`, `lyrics`, `model`, `settings`, `tile`, `theme_preset`)** — menambahkan guard UTF-8 dan isolasi `BEGIN:VALARM` serta durasi all-day 24 jam di parser `.ics`, mendukung Compatibility Jamo & liaison Hangul `ㅎ`/coda ganda pada transliterasi, memperbaiki selisih hari kalender lokal pada `due_label`, menggunakan pencocokan batas kata pada pembersihan judul lirik, membatasi `weekly_total` Pomodoro ke jendela 7 hari, meng-clamp `hover_delay_ms` di `Settings::sanitize`, dan menolak tile kedaluwarsa di `TileStore::upsert`.
- **Shell, Frame Loop, Win32, & Background Workers (`frame`, `sync`, `app`, `platform`, `os`, `ai`, `music`, `quota`, `weather`, `calendar_worker`, `tasks`)** — memperbaiki `suppress_hover` agar panel tidak langsung terbuka ulang pasca `Escape`/approval, menjaga tick Pomodoro akurat saat idle, menyinkronkan `lyrics_anim` & `animating`/`next_wake`, menambahkan flush `on_exit`, memverifikasi PID pada `FindWindowW`, mencegah kebocoran GDI `HRGN`, memperbaiki loop `GetMessageW > 0` & `cleanup_tray`, menambahkan `epoch` + timeout baca/tulis pada stream AI, menghentikan repaint sia-sia saat SMTC idle/jeda, memperbaiki fallback kuota 0%, dan menyelaraskan timezone prakiraan cuaca per-jam.
- **Interaksi UI, Komponen, Clippy, & Dokumentasi (`music`, `seek`, `agent`, `ask`, `tasks`, `focus`, `home`, `system`, `mini`, `widgets`, `icons`, `spring`, `mascot`, `page_fit_test`, `README.md`)** — memperbaiki *drag-to-seek* scrubber Musik dan `seek_at` saat klik lirik, membuat tombol `Copy` Ask & `mini_controls` pill benar-benar interaktif, mengganti pintasan Deny Agent ke `Alt+D` + pemotongan UTF-8 aman, membuka seluruh daftar tugas di `ScrollArea`, mereset timer Pomodoro `00:00` saat klik `Start`, memperbaiki render `widgets::toggle` & `spark_tile`, membersihkan seluruh error `cargo clippy --workspace --all-targets`, melengkapi `page_fit_test.rs`, serta menyelaraskan `README.md` (#35).

## [2.2.0] - 2026-12-05

### Ditambahkan
- **Romanisasi Kanji Tanpa API Key (`lyrics_client`, `translit`)** — menambahkan pengayaan romaji online *keyless* via Google Translate (`dt=rm`) dengan *batching* sentinel numerik, *fallback* per-baris, serta normalisasi makron/diakritik (`normalize_romaji`) agar lirik Jepang berkanji tetap tampil dalam romaji bersih tanpa memerlukan API key AI.
- **Pengelolaan API Key di *Settings → AI* (`pages/settings.rs`)** — menambahkan input tersembunyi untuk menyimpan, mengganti, dan menghapus API key secara langsung dari halaman Settings beserta pemulihan otomatis model *default* saat kolom model dikosongkan.

### Diperbaiki
- **Penghapusan Romaji Campuran Kanji/Kana & Sanitasi Cache (`translit`, `lrc`, `lyrics_client`, `music`, `sync`)** — menolak hasil transliterasi lokal setengah jadi yang masih menyisakan Kanji (`is_clean_romaji`), membersihkan entri romaji kotor dari cache disk lama, menormalkan `romalrc` NetEase, memfilter `is_katakana` dari tanda baca, memvalidasi timestamp `NaN`/`inf`, memperbaiki *fallback* parser AI/LRCLIB/KuGou/NetEase, dan melengkapi terjemahan parsial.
- **Sinkronisasi Seek & Tampilan Lirik (`sync`, `music`, `render`, `mini`)** — memperbaiki konfirmasi *backward seek* (`abs_diff <= 1500`), membersihkan `seek_at` saat pergantian lagu/idle, mencegah pembesaran lirik intro sebelum aktif, menghilangkan lag 1-frame saat drag *scrubber*, mencegah *cross-fade* lirik mini usang saat panel diciutkan, serta mencegah *overlap* slot lirik pada pill sempit.
- **Keandalan Setelan & Integrasi OS (`settings`, `theme_preset`, `os`, `frame`, `app`)** — menjaga `opacity` dari nilai `NaN` di `Settings::sanitize`, melengkapi `RECOGNIZED_KEYS` preset tema, memeriksa error `RegDeleteValueW` pada `set_autostart_for`, menyamakan `next_wake` untuk *debounce* simpan setelan/catatan, memicu *fetch* lirik instan saat `lyrics_enabled` dinyalakan, serta menyinkronkan *autostart*, *always-on-top*, `reduce_motion`, dan status lirik saat reset maupun impor setelan (#32).

## [2.1.1] - 2026-11-30

### Diperbaiki
- **Pemilihan Sesi SMTC & Status Lirik (`music`, `lyrics_client`, `sync`)** — memprioritaskan sesi SMTC pemutar musik aktif, membatalkan *fetch* lirik usang, dan mengirim status `NotFound` secara akurat.

## [2.1.0] - 2026-11-29

### Ditambahkan
- **Mode Romaji & Terjemahan Lirik (`noktah-core::translit`, `lyrics_client`, `music`, `settings`)** — transliterasi offline *Revised Romanization* Hangul dan *Hepburn* Hiragana/Katakana dengan deteksi otomatis skrip Latin/non-Latin (`lyrics_need_quick_toggles`), pengayaan lirik terjemahan/romaji via NetEase (`tv=1&rv=1`) dan fallback batch AI (40 baris per batch, `stream: false`, guard bahasa target `looks_like_target_lang`), cache disk multi-bahasa backward-compatible, chip toggle kontekstual `R`/`T` di halaman Music, prioritas tampilan 1 baris pill minimize (*Terjemahan → Romaji → Asli*), serta toggle dan pilihan bahasa target terjemahan (`App`/`Id`/`En`) di *Settings → Music & Lyrics* (#27).
- **Kustomisasi Ukuran Font Mode Minimize & Lirik Expand (`settings`, `mini`, `music`)** — pengaturan ukuran font terpisah untuk baris minimized dan lirik pada tampilan expand beserta kontrolnya di *Settings* dan cakupan unit/layout test (#26).

### Diperbaiki
- **Penghapusan UI-Thread Blocking & Stabilisasi Shutdown (`bg_io`, `blur`, `calendar_worker`, `audio`, `os`, `fonts`)** — memindahkan operasi I/O disk, pembacaan/penulisan Registry Windows, inisialisasi/event COM audio, pemrosesan backdrop blur, parsing kalender `.ics`, pemuatan font, dan alur shutdown keluar dari UI thread ke background worker serta menyempurnakan isolasi test & logger (#25).

## [2.0.0] - 2026-11-27

### Ditambahkan
- **Code Signing Dual-Mode di CI (`.github/workflows/release-native.yml`)** — langkah deteksi `detect_signing` (`GITHUB_OUTPUT` tanpa `secrets.*` di `steps[*].if:`) yang mendukung penandatanganan *Azure Trusted Signing* (`azure/trusted-signing-action@v0.5.0`) atau sertifikat PFX via `signtool.exe` + RFC3161 *timestamp* (beserta pembersihan berkas sementara di blok `finally`), serta mode *fallback* `unsigned` yang menjaga pipeline rilis tetap hijau sebelum secret dikonfigurasi, dengan urutan `SHA256` `BACA-DULU.txt` tetap kompatibel penuh dengan *self-updater*.
- **Paket `winget` Skema `1.6.0` & Validator (`packaging/winget/`)** — generator manifest `generate-manifests.ps1` (`AffanShz.Noktah` dwibahasa `en-US`/`id-ID`, alias portabel ganda `noktah` & `noktah-hook`) dan validator `validate-manifests.ps1` berbasis regex *case-sensitive*, menghasilkan manifest yang lulus `winget validate --manifest` tanpa galat maupun peringatan serta dilampirkan sebagai `noktah-v2.0.0-winget-manifests.zip` di GitHub Release.
- **Metadata `noktah-hook.exe` & Registrasi User `PATH` (`native/hook/build.rs`, `os.rs`, `settings.rs`)** — embedding resource `VERSIONINFO` (`ProductName = "Noktah"`) + manifest `asInvoker`, penambahan/penghapusan `HKCU\Environment\Path` (`REG_EXPAND_SZ` + `WM_SETTINGCHANGE`) yang aman terhadap binary uji via guard ganda `cfg!(test)` + `looks_like_test_binary()`, i18n dwibahasa ID+EN, serta saklar di *Settings → AI*.
- **Panduan Distribusi & Pembaruan Dokumentasi (`docs/DISTRIBUTION.md`, `README.md`)** — panduan lengkap instalasi `winget`, pengajuan PR ke `winget-pkgs`, konfigurasi GitHub Secrets Code Signing, serta dokumentasi fitur terbaru.

### Diperbaiki
- **Penjajaran Kolom *Row* Pengaturan (`widgets::row_desc`)** — pembatasan lebar kolom kiri terhadap kontrol kanan yang direserve/cache agar deskripsi panjang pada jendela *Settings* ukuran minimum `640×460` membungkus rapi tanpa menabrak tombol/saklar kanan (`244` unit test lulus, `0` compiler warning).

## [1.6.1] - 2026-11-27

### Ditambahkan
- **Toast Settings & Input Kustom Baru** — Toast notifikasi mengambang pada viewport *Settings* yang terikat token desain (`style::`) dengan *word-wrap* dan *clamping* viewport, input path kalender `.ics` lokal, dukungan pengingat inline `@HH:MM` pada input tugas (`noktah-core::reminders::extract_inline_due`), serta pembaruan `ThemePreset::from_json_str` yang menolak JSON kosong/tidak relevan.
- **Dukungan Multi-Monitor & CI Preview** — Penempatan ulang ke monitor `Primary` maupun `Index` (`platform.rs`), validasi ketat HEX 6-digit (`#+1+2+3` ditolak), pembacaan setelan `store::load_strict`, serta pemicu `pull_request` pada `.github/workflows/native-preview.yml`.

### Diperbaiki
- **Kualitas Visual Liquid Glass** — Penghapusan *double-alpha* dan *double-premultiplication* pada mesh gradien 3-titik, *screen-space UV mapping* pada backdrop terblur, penyamaan alfa telinga dengan panel, serta pencegahan *self-capture* maupun pengulangan capture setelah *idle trim*.
- **IPC Tile, Wakeup & Header System** — Pemanggilan `poll_ipc()` lebih awal sebelum close guard & kalkulasi lebar pill (`compute_pill_target`), prioritas prompt izin di atas hover-exit di frame yang sama, jadwal `next_wake()` TTL deterministik, fallback `tile.id` bersarang pada `tile-remove`, prioritas `--title` di `noktah-hook`, dan tata letak kiri-ke-kanan tombol header `System | Tiles (N) | Clear`.
- **Lokalisasi, Updater & Isolasi Test** — Lokalisasi dwibahasa ID+EN seluruh tab *Settings*, pesan error updater terstruktur (`UpdateError`) dan status `sha256_verified` jujur di tab *About*, penghapusan event basi saat mengganti path kalender `.ics`, statistik tugas mengecualikan tugas selesai/sudah berbunyi, pembersihan `#![allow(dead_code)]`, serta isolasi penuh `%APPDATA%\Noktah` & Registry Windows via `Noktah::new_for_test()` dan guard `logger` di `cfg!(test)` (240 test lulus, 0 warning).

## [1.6.0] - 2026-11-25

### Ditambahkan
- **Skema `ThemePreset` & 5 Preset Kurasi (`noktah-core::theme_preset`)** — Dukungan penuh 5 preset kurasi bawaan (*Obsidian*, *Liquid Glass*, *Midnight Frost*, *Aurora*, *Emerald Slate*), kustomisasi warna aksen `#RRGGBB` beserta pemeriksaan kontras WCAG (`legible_accent` + `on_color`), serta sanitasi batas parameter visual (`glass_specular`, `glass_blur_radius`, `glass_saturation`).
- **Impor & Ekspor Preset JSON** — Ekspor konfigurasi tampilan ke clipboard sistem dan `theme-preset.json` serta impor satu-klik dari clipboard atau berkas lokal dengan batas ukuran aman 32 KB (berkas preset ikut dibersihkan oleh `store::wipe_in()`).
- **UI Pengaturan Tampilan Lengkap** — Chip pemilihan preset kurasi, input teks warna aksen HEX kustom + tombol reset, tombol Ekspor/Impor preset, dan slider *Specular Rim*, *Blur Radius*, serta *Saturation* pada tab *Appearance*.
- **Unit & Layout Test Baru** — Penambahan 11 test baru (`107 noktah-core` + `5 noktah-hook` + `108 noktah-native`, total 220 test lulus).

### Diperbaiki
- **Stabilitas Backdrop & Specular Liquid Glass (`blur.rs`, `glass.rs`, `frame.rs`)** — Penambalan strip pill (`inpaint_pill_strip`) di 55% tengah atas sebelum box-blur agar ekspansi dari pill tidak meninggalkan bayangan gelap self-capture, penyesuaian saturasi BT.709, rentang alpha dinamis `125..=220` saat blur aktif, gradien tint kaca 3-titik, garis specular rim 1 px + bottom refraction highlight, dan flag `glass_dirty` agar capture ulang selalu sinkron setelah perubahan tema.

## [1.5.0] - 2026-11-25

### Ditambahkan
- **Custom Status Tiles via `noktah-hook`** — Skema payload IPC baru (`noktah-core::tile`) yang mendukung hingga 6 kartu metrik/status kustom (`CustomTile`, `TileTone`, `TileStore`) tanpa mengganggu state agent Claude Code/Antigravity.
- **Perintah CLI Tile di `noktah-hook`** — Dukungan event `tile`, `tile-set`, `tile-remove`, dan `tile-clear` beserta opsi `--id`, `-v`/`--value`, `--subtitle`, `--tone`, `--progress` (normalisasi 0–100% atau 0.0–1.0), `--ttl`, dan `--pin-mini` untuk menyematkan tile ke pill minimal.
- **Switcher Halaman `SYSTEM` & Pill Minimal** — Toggle cepat `System | Tiles (N)` dan tombol `Clear` / hapus per kartu di halaman `System`, penjadwalan kadaluwarsa TTL akurat di `next_wake()`, tampilan ringkas di pill minimal saat idle dengan aura progres 3 px, serta sakelar `custom_tiles_enabled` di *Settings → Display*.
- **Unit & Layout Test Baru** — Penambahan 18 test baru (`102 noktah-core` + `5 noktah-hook` + `102 noktah-native`, total 209 test lulus).

## [1.4.2] - 2026-11-22

### Diperbaiki
- **Autostart Gagal Saat Boot (`C:\Windows\System32`)** — Proses yang dijalankan Windows lewat registry `Run` mewarisi working directory `C:\Windows\System32`, sehingga penulisan file relatif gagal. Directory kerja kini dinormalisasi ke folder executable di awal `main()`.
- **Pencekalan Task Manager Tidak Terhapus** — Menyalakan kembali *Start with Windows* kini ikut menghapus nilai disabled di `HKCU\...\Explorer\StartupApproved\Run`. Sebelumnya Windows tetap menolak menjalankan Noktah saat boot meski entri `Run` sudah ada, karena status disabled dari Task Manager tidak pernah disinkronkan.
- **Status Autostart Salah Baca** — `autostart_enabled()` kini memeriksa byte status `StartupApproved` (hanya untuk nilai bertipe `REG_BINARY`), jadi sakelar di Setelan mencerminkan keadaan sebenarnya.
- **Prefix Verbatim `\\?\` di Path Registry** — Path dari `current_exe()` dibersihkan dari prefix `\\?\` sebelum ditulis sebagai nilai `Run`, karena sebagian shell boot gagal mem-parse-nya.
- **Build Test Mendaftarkan Dirinya Sebagai Autostart** — Konstruktor `Noktah::new` menyinkronkan registry `Run` setiap start, dan harness layout test memanggil konstruktor yang sama. Akibatnya setiap `cargo test` menulis path binary test (`target\debug\deps\noktah_native-<hash>.exe`) ke registry pengguna, lalu Windows menjalankan test suite saat boot. Sinkronisasi dipindah ke `main.rs` lewat `os::sync_autostart` yang dijaga `cfg!(test)` sekaligus deteksi nama binary test; `set_autostart` juga menolak path tersebut.
- **Pembersihan `StartupApproved` Sebelum Penulisan Berhasil** — Nilai disabled kini hanya dihapus setelah penulisan `Run` benar-benar sukses. Dulu penghapusan berjalan walau penulisan gagal, menyisakan entri lama dalam keadaan aktif dengan path basi.
- **Handle Registry Bocor** — Path executable disiapkan sebelum kunci `Run` dibuka, sehingga kegagalan `current_exe()` tidak lagi meninggalkan handle registry terbuka.

### Diubah
- **Test Regresi Autostart** — Dua test baru: deteksi nama binary test dan penegasan bahwa jalur test tidak menulis registry. Total 191 unit test (91 `noktah-core` + 100 `noktah-native`), naik dari 189.

## [1.4.1] - 2026-11-20

### Diperbaiki
- **Deteksi Layar Penuh (Fullscreen) Akurat & Bebas False Positive** — Menyaring dan mengabaikan jendela aplikasi standar yang dimaksimalkan (*maximized*, seperti Chrome, VS Code, File Explorer) melalui pengecekan gaya Win32 `WS_MAXIMIZE` dan `WS_CAPTION`. Supresi auto-hide kini hanya berlaku pada game atau video layar penuh (F11) sejati yang menutupi monitor tanpa titlebar/caption standar.
- **Pencegahan Notch Hilang Saat Minimize** — Memastikan notch Noktah dalam keadaan minimize (`open.target == 0.0`) selalu tampak dan stabil di atas layar tanpa mewajibkan kursor diarahkan (*hover*) terlebih dahulu.
- **Isolasi Monitor Jendela Aktif** — Memastikan deteksi layar penuh hanya memeriksa jendela yang berada pada monitor yang sama dengan jendela Noktah (`fg_mon == notch_mon`), mencegah jendela di monitor sekunder menyembunyikan notch di monitor utama.
- **Pengecualian Kelas Shell & Desktop Windows 11** — Menambahkan filter pencegahan supresi untuk desktop dan shell host Windows 11 (`Shell_SecondaryTrayWnd`, `XamlExplorerHostIslandWindow`, `SysListView32`, dll).
- **Ambang Gestur Peek Lebih Responsif** — Melonggarkan ambang batas *peek intent* menjadi `<= 10.0 px` dari tepi atas monitor agar notch lebih mudah dimunculkan kembali saat pengguna memainkan game layar penuh.
- **Setelan Bawaan Aman (Opt-In)** — Mengubah nilai default `fullscreen_autohide` menjadi `false` agar notch tidak pernah bersembunyi secara tidak terduga pada instalasi awal.

## [1.4.0] - 2026-11-19

### Ditambahkan
- **Kalender `.ics` Lokal (Zero Cloud Dependency)** — Parser RFC 5545 murni Rust (`noktah-core::calendar`) fail-safe tanpa ketergantungan library eksternal; mendukung pembacaan agenda rapat/jadwal lokal dari `%APPDATA%\Noktah\calendar.ics` atau path custom, ekstraksi `VEVENT` (`DTSTART`, `DTEND`, `SUMMARY`, `LOCATION`), serta integrasi agenda terdekat di kartu Home.
- **Fullscreen Auto-Hide & Peek Intent** — Deteksi cerdas jendela aktif (foreground) berukuran layar penuh via Win32 `GetForegroundWindow` & `rcMonitor`; otomatis menyusutkan/menyembunyikan notch ke atas layar saat bermain game atau memutar video layar penuh tanpa mengganggu pengguna, dengan kemampuan peek intent saat kursor diarahkan ke 4 px tepi atas layar.
- **Multi-Monitor & DPI Awareness** — Dukungan penempatan notch pada layar utama (`Primary`) maupun mode dinamis mengikuti kursor (`CursorFollow` via `MonitorFromPoint`), lengkap dengan penanganan scaling DPI dan rekonsiliasi posisi instan saat berpindah monitor.
- **File Drop Shelf (Rak Berkas Sementara)** — Rak penampung berkas sementara di tab Tasks yang menangkap berkas yang di-drag & drop langsung ke area notch (`ctx.input raw.dropped_files`), menampilkan pratinjau berkas (nama, ukuran, ikon), tombol salin path clipboard, buka di File Explorer, dan bersihkan shelf.
- **HUD Notifikasi Audio & Headset** — Deteksi otomatis pergantian default audio render endpoint via Windows Core Audio (`IMMDeviceEnumerator`), memunculkan banner HUD mikro animasi di notch saat headset/speaker beralih dengan proteksi Focus DND.
- **Setelan Baru di Settings → Window** — Penambahan toggle saklar `Fullscreen Auto-Hide`, pemilih `Screen Placement` (`Layar Utama` / `Ikuti Kursor`), `Audio Device HUD`, `File Drop Shelf`, dan `Kalender .ics Lokal`.
- **Test Suite Lanjutan** — Penambahan unit test parser RFC 5545, unfolding baris panjang, penapisan agenda waktu relatif, logika auto-hide fullscreen & peek intent, pembatasan kuota rak berkas, serta isolasi banner audio pada mode Focus DND (total 189 unit test lulus).

## [1.3.0] - 2026-11-18

### Ditambahkan
- **One-Click In-App Self-Updater** — Pengunduhan arsip `-win64.zip` resmi GitHub Releases dari Settings → About, verifikasi otomatis SHA-256 terhadap `BACA-DULU.txt`, ekstraksi staging ke folder lokal, penggantian biner `noktah-native.exe` + `noktah-hook.exe`, dan restart otomatis aplikasi.
- **Multi-Agent FIFO Permission Queue** — Mengganti slot tunggal dengan antrean FIFO `VecDeque<QueuedPermission>`, label antrean `(1/N)` pada pill minimal & modal Agent, serta label sesi/workspace (`session_title`) otomatis dari argumen `--title` atau nama folder kerja (`cwd`) di `noktah-hook`.
- **Halaman Default & Pintasan Keyboard Cepat** — Pengaturan `default_page` di Settings → General (*Last opened*, *Home*, *Music*, *Focus*, *Tasks*, *System*, *Ask*, *Agent*) serta pintasan `Alt+1..7` untuk berpindah tab dock dan `Esc` untuk menutup panel.
- **Quick AI Actions di Halaman Ask** — Tombol aksi kilat satu klik (`ID↔EN`, `Ringkas`, `Jelaskan`, `Bersihkan`) yang mengambil teks dari kolom input atau clipboard Windows melalui kunci DPAPI aktif.
- **Scratchpad / Catatan Cepat di Halaman Tasks** — Toggle `Tugas | Catatan` beserta tombol `Copy` dan autosave ter-debounce 400 ms ke `notes.json` (ikut dibersihkan pada *Reset all data*).
- **Focus Mode DND, Rekap Fokus 7 Hari & Home Day Progress** — Opsi `focus_dnd` di Settings → Pomodoro untuk menahan banner pengingat dan intip lagu saat timer Fokus aktif, indikator `DND` di pill/Fokus, arsip riwayat fokus 7 hari terakhir (`weekly_total()`), serta persentase & hairline *Day Progress* pada kartu Home.
- **Setelan Kembali ke Mode Idle saat Musik Dijeda (`mini_idle_on_pause`) & Single-Instance Handoff** — Pilihan untuk menciutkan pill kembali ke tampilan jam & Noki saat audio dijeda atau tidak aktif (termasuk handoff antar instance aplikasi lewat `Local\NoktahSingleInstance`).

### Diubah & Diperbaiki
- **Penghapusan Tombol Settings Ganda di Halaman `SYSTEM`** — Menghapus tombol chip `Settings` di kanan atas header halaman System karena ikon Settings sudah tersedia permanen di dock navigasi.
- **Unit & Layout Test Tambahan** — Penambahan test untuk `day_progress_pct`, riwayat fokus 7 hari + `Scratchpad`, `DefaultPage` & `focus_dnd`, parser & verifikator SHA-256 self-updater, pembersihan `notes.json`, `mini_idle_on_pause`, serta alur antrean FIFO multi-agent.

## [1.2.2] - 2026-11-18

### Ditambahkan
- **Logger Diagnostik Lokal Berputar (`logs/noktah.log`)** — Pencatatan otomatis event startup, panic, error AI, fallback lirik, error kuota, dan pengecekan pembaruan dengan rotasi maksimal 256 KB ke `noktah.old.log`.
- **Bagian Diagnostik & Log di Settings → About** — Tombol *Buka Folder Data*, *Lihat/Sembunyikan Log* (200 baris terakhir + `crash.log`), *Segarkan*, *Salin Log*, dan *Bersihkan Log*.
- **Konfirmasi Reset Data 2-Klik** — Tombol *Hapus semua data* kini meminta konfirmasi klik kedua dalam jeda 5 detik sebelum menghapus data.
- **Gate Kualitas di CI Release (`release-native.yml`)** — Menambahkan verifikasi konsistensi versi lintas 3 `Cargo.toml` + tag rilis serta menjalankan `cargo test --workspace` sebelum build rilis.
- **Roadmap Multi-Versi (`docs/ROADMAP.md`)** — Pembaruan peta jalan pengembangan terstruktur untuk `v1.3.0`, `v1.4.0`, dan `v2.0.0`.

### Diperbaiki
- **Bug Penulisan Disk Setiap Frame (`tasks.json`)** — `check_reminders()` di `persistence.rs` kini hanya menulis ke disk ketika ada status pengingat yang benar-benar berubah, menghentikan penulisan file berulang setiap frame.
- **Efisiensi Idle CPU & Polling Sistem** — Gating wakeup maskot 30 fps di `next_wake()` dan pembaruan `sysinfo` hanya saat elemen terkait terlihat atau sedang aktif; penambahan unit test `next_wake_hemat_saat_tertutup_tanpa_maskot`.
- **Kelengkapan Pembersihan Data (`store::wipe`)** — Menghapus berkas persisten nyata (`settings.json`, `tasks.json`, `chat.json`, `pomodoro.json`, `settings-export.json`, `secret.bin`) dan folder cache `lyrics/`, serta mengosongkan state `pomodoro`, `api_key`, dan lirik di memori.
- **Lokalisasi Antarmuka & Manifest Dinamis** — Memindahkan label dock, notifikasi selesai Pomodoro, reset harian, serta bagian Pembaruan/Data di About ke `i18n.rs`, dan menyelaraskan versi manifest XML di `build.rs` dengan `CARGO_PKG_VERSION`.

### Dihapus
- **Pembersihan Dead Code & Modul Transisi** — Menghapus berkas `native/app/src/tabs.rs`, alias modul transisi di `main.rs`, metode `NotchPage` yang tak terpakai, wrapper mati `tab_settings`, serta konstanta usang `DOCK_GROUP_W`.

## [1.2.1] - 2026-11-16

### Ditambahkan
- **Integrasi Hook Antigravity (`agy` IDE/CLI)** — Dukungan event `PreInvocation`, `PostInvocation`, dan normalisasi payload `toolCall` pada `noktah-hook`, disertai tombol salin konfigurasi `hooks.json` di tab AI Assistant (Settings).
- **Pembaca Kuota Lokal `agy-quota.json`** — Dukungan membaca snapshot kuota lokal dari direktori aplikasi atau `%APPDATA%\Noktah\agy-quota.json` sebelum fallback ke `9Router`.
- **Toggle Visibilitas Navigasi Dock** — Pengaturan untuk menampilkan/menyembunyikan halaman dock (`nav_home`, `nav_music`, `nav_pomodoro`, `nav_tasks`, `nav_system`, `nav_ask`, `nav_agent`).

### Diubah
- **Label Status Agent Generik** — Judul halaman dan status bar/pill diubah dari `"Claude Code"` menjadi `"Agents status"` / `"Agent sedang memproses..."` / `"Agent Berpikir..."` agar netral lintas agen.
- **Penyederhanaan Halaman Dock** — Menghapus modul `now_playing` dan `water` yang tidak lagi digunakan.

## [1.2.0] - 2026-11-15

### Ditambahkan
- **In-App Update Checker** — Pemeriksa pembaruan otomatis terintegrasi GitHub Releases API di tab Tentang (Settings) dengan deteksi versi, catatan rilis (changelog), dan link download rilis langsung.
- **HUD Banner Notch** — Notifikasi visual notch pill yang berekspansi mikro (340 px) saat sesi Pomodoro selesai atau pengingat hidrasi tiba, serta floating toast di dasar panel terbuka.
- **Aktivasi Modul Water & NowPlaying di Switcher** — Siklus dock lengkap 9 halaman (Home, Music, NowPlaying, Pomodoro, Water, Tasks, System, Ask, Agent) dengan rotasi memutar dan ikon khusus.
- **Background Ticker & Auto-Reset Harian Hidrasi** — Reset otomatis kuota air minum harian dan sesi Pomodoro di tengah malam kalender lokal, disertai pengingat hidrasi berkala.
- **Pengaturan Durasi Pomodoro Dinamis** — Dukungan kustomisasi menit fokus dan istirahat pada slider pengaturan yang langsung tersinkronisasi ke timer aktif.
- **Local Crash & Panic Logger** — Pencatatan panic hook otomatis ke berkas `%APPDATA%\Noktah\logs\crash.log`.

### Diperbaiki
- **Eliminasi Glitch Putih Secondary Viewport** — Pemindahan eksekusi render secondary viewport (Settings) ke akhir frame pass sehingga tidak memotong rendering Glow GL context notch utama.
- **Polesan Gaze Tracking Maskot Noki saat Idle** — Integrasi lerp smoothing pada tatapan mata maskot di miniatur maupun kartu, serta penambahan wandering gaze organik saat kursor diam santai.
- **Pembersihan Dead Fields & Personalisasi To-Do** — Penghapusan field compiler warning yang tak terpakai (`todo_due`, `applied_glass`) dan penyambungan nama pengguna `user_name` ke judul header dan salam tugas.

## [1.1.0] - 2026-11-14

### Ditambahkan
- **Maskot Noki Interaktif & Universal Gaze Tracking** — Avatar superellipse ekspresif dengan pelacakan kursor global lintas aplikasi, respons dinamis terhadap musik/lirik, serta animasi squish, pusing (dizzy), kedip alami, dan tidur otomatis (>45 detik tidak aktif).
- **Redesain Antarmuka Setelan** — Panel pengaturan modern berbasis secondary viewport native (*always-on-top*) dengan sidebar berkategori rapi (General, Display, Appearance, Music & Lyrics, Tasks, Pomodoro, AI Assistant, About).
- **Fallback Multi-Provider Lirik** — Integrasi pencarian lirik tersinkronisasi lintas penyedia (LRCLIB, KuGou, NetEase) sebelum jatuh ke fallback lirik teks polos.

### Diperbaiki
- **Slot Lirik Dinamis Anti-Tabrakan** — Batas slot lirik di baris compact dihitung dinamis di antara komponen kiri dan kanan, dilengkapi pemotongan rapi (ellipsize) dan clipping agar teks lirik panjang tidak pernah menabrak maskot Noki maupun kontrol.
- **Evaluasi Binary Search Lirik Polos** — Memperbaiki penanganan lirik tanpa timestamp (`time < 0.0`) agar tidak terkunci di baris terakhir dan tidak menarik scroll paksa ke dasar.
- **Tampilan Status Claude Code di Compact Notch** — Pembersihan identifier panjang MCP (misal `mcp__terminal__...` disederhanakan) serta penataan layout agar label status agen tidak tumpang-tindih dengan avatar atau equalizer.
- **Auto-Minimize Setelah Approval** — Panel notch otomatis menutup rapi setelah pengguna menekan tombol persetujuan izin pada halaman Agent, dilengkapi pencegahan stuck hover state.

## [1.0.0] - 2026-11-08

Rilis pertama. Aplikasi ini adalah overlay notch untuk Windows 10/11 yang
digambar sendiri dengan `egui`/`eframe` — tanpa WebView, satu exe, tanpa runtime
tambahan. Nomor versi dimulai ulang dari 1: versi 0.x sebelumnya milik aplikasi
Tauri + React yang sudah tidak ada di repo ini.

### Halaman
- **Beranda** — jam besar, tanggal Indonesia, lagu yang sedang diputar, dan sisa
  kuota Antigravity dari 9Router.
- **Musik** — pemutar dari SMTC: sampul, judul/artis/album, progres bisa diklik,
  play/pause, next/prev, dan lirik tersinkron dari LRCLIB.
- **Now Playing** — tampilan mini satu kolom, posisi tombol transport identik
  dengan halaman Musik.
- **Tugas** — tambah/centang/hapus, dengan pengingat berjam yang memunculkan
  pita di bawah notch selama 8 detik. Tugas yang terlewat ditandai.
- **Fokus** — Pomodoro dengan cincin progres dan hitungan sesi harian.
- **Hidrasi** — pencatat minum harian.
- **Sistem** — cuaca, CPU, dan memori sebagai tiga kartu dengan sparkline.
- **Tanya** — chat AI streaming enam penyedia (Gemini, OpenAI, Groq, OpenRouter,
  DeepSeek, Ollama), kunci dienkripsi DPAPI.
- **Agent** — status Claude Code dan persetujuan izin langsung dari notch, lewat
  biner pendamping `noktah-hook.exe`.

### Perilaku notch
- Notch minimal 168×6 px saat tertutup; hover membuka panel penuh.
- Tinggi panel menyesuaikan isi halaman dengan animasi pegas sungguhan
  (solver di `native/app/src/presentation/spring.rs`).
- Hit-test kursor: area transparan di bawah notch tidak menelan klik milik
  aplikasi lain.
- Baris minimized elastis dengan tujuh item yang bisa dinyalakan/dimatikan,
  empat preset, dan lirik yang bergulir saat teks tidak muat.
- Tray icon + menu, hotkey **Alt+N**, autostart, dan satu instance.
- Menghormati setelan "kurangi animasi" Windows.

### Teknis
- Workspace Cargo: `native/core` (logika murni), `native/app` (UI dan adapter
  Windows), `native/hook` (biner pendamping).
- 157 test Rust (`cargo test --workspace`), dijalankan di CI sebelum build.
- Cuaca lewat Open-Meteo tanpa API key; media lewat Windows SMTC, jadi Spotify,
  YouTube Music, dan VLC terbaca tanpa plugin.
- Data pengguna tinggal di `%APPDATA%\Noktah`. Tidak ada telemetri.

### Diketahui belum
- Mode kaca Penuh (tangkap layar + blur) masih eksperimental.
- Belum ada code signing, jadi SmartScreen dan pemindai antivirus bisa
  memperingatkan saat pertama dijalankan. Paket rilis menyertakan SHA-256.

## [0.1.5] — 2026-10-26

- Tab Musik kembali ke layout vertikal: sampul 96px + meta sebaris, progres, kontrol, lalu blok lirik selebar panel di bawahnya.
- Setelan dikelompokkan ulang (Bahasa, Tampilan, Lirik, Pill, Kota, AI, Data, Tentang); pemilih penyedia AI yang dobel dihapus.
- Pengaturan bahasa Indonesia/English untuk seluruh antarmuka, termasuk format tanggal.

## [0.1.4] — 2026-10-26

### Diperbaiki
- **Banyak lirik dilaporkan "tidak tersedia" padahal ada di LRCLIB.** Tiga sebab:
  - `/api/get` menuntut durasi hampir identik — "Runtuh" (Feby Putri) 404 hanya
    karena selisih 8 detik dari entri database.
  - `album_name` ikut dikirim, padahal album dari SMTC sering kosong atau beda
    edisi; parameter itu justru membuat permintaan gagal.
  - Balasan 429/503 (server sibuk) diperlakukan sama dengan 404, sehingga
    gangguan sementara tampil sebagai "lirik tidak ada".
- Pencarian sekarang bertingkat: exact match → fuzzy search → query bebas,
  dengan skor berbasis judul, artis utama, dan selisih durasi, plus retry
  untuk 429/5xx.
- Lirik tanpa timestamp tetap ditampilkan (status `plain`), tidak lagi
  dianggap kosong.

## [0.1.3] — 2026-10-26

### Ditambahkan
- **Lirik di pill.** Saat lagu diputar, notch kecil menampilkan baris lirik yang
  sedang aktif di kanan judul lagu. Lebar pill dihitung dari segmen yang aktif,
  jadi ikut menyusut kalau sebagian dimatikan.
- **Setelan → Pill saat memutar**: saklar terpisah untuk jam, cuaca, judul lagu,
  dan lirik. Matikan semua kecuali lirik kalau mau notch jadi pemutar lirik murni.

### Diubah
- Hook lirik dipindah ke level `App`, bukan di dalam tab Musik. Sebelumnya lirik
  berhenti dihitung begitu kamu pindah tab, dan pill tidak mungkin memakainya.

## [0.1.2] — 2026-10-26

### Diubah
- **Animasi morph notch mencapai 60 fps.** Sebelumnya `p95` 33.3 ms dengan
  7 frame jatuh saat expand (efektif 55 fps). Sesudahnya `p95` 16.8 ms di
  seluruh pengukuran, 58–60 fps, tanpa frame di atas 34 ms.
  - Panel dan pill sekarang berukuran tetap (`--panel-h`, 560 px) sehingga
    isinya tidak di-reflow tiap frame — shell hanya memotong (clip).
  - `backdrop-filter` dimatikan selama morph (`.is-morphing`) dan dipulihkan
    setelah animasi selesai, karena blur harus di-raster ulang di setiap ukuran.
  - `box-shadow` disamakan antara state pill dan panel supaya toggle tidak
    memicu repaint area besar.
  - `contain: layout paint`, `will-change` hanya aktif selama morph,
    durasi 0.46 s.

### Diperbaiki
- **RAM selalu terbaca 0%** di status bar. Struct `Stats` di Rust mengirim
  `mem_used`/`mem_total` (snake_case), sementara frontend membaca `memUsed`/
  `memTotal`. Ditambahkan `#[serde(rename_all = "camelCase")]`.
- **Lirik telat dari audio.** SMTC hanya memperbarui posisi sesekali; sekarang
  posisi dikoreksi dengan selisih `LastUpdatedTime` → sekarang, dan interval
  polling diturunkan 700 ms → 400 ms.

### Ditambahkan
- **Layout now-playing dua kolom**: judul/artis/sampul di kiri, lirik di kanan.
- **Setelan → Lirik**: saklar hidup/mati dan penggeser sinkronisasi ±1000 ms
  untuk mengoreksi kalau lirik masih terasa maju/mundur.
- **Setelan → Tentang**: versi, lisensi, deskripsi singkat, dan tautan
  repositori/rilis/laporan bug (dibuka di browser, bukan di webview).

### Diubah
- Saat musik diputar, pill menyembunyikan jam dan cuaca — hanya equalizer dan
  judul lagu yang tampil, dan lebarnya mengecil 372 → 300 px.

## [0.1.1] — 2026-10-26

### Ditambahkan
- **Lirik tersinkron** di tab Musik, diambil dari [LRCLIB](https://lrclib.net)
  (gratis, tanpa API key) lalu dicocokkan ke posisi lagu. Baris aktif disorot
  putih tebal, blok lirik auto-scroll dan memudar di tepi atas/bawah.
- Cache lirik per lagu di localStorage, jadi lagu yang sama tidak di-fetch ulang.

### Diubah
- **Layout pemutar** jadi horizontal (sampul 96px di kiri, metadata di kanan)
  supaya ada ruang untuk lirik.
- **Animasi notch**: `backdrop-filter` diturunkan 30px→16px dan `saturate`
  165%→120%, transisi `box-shadow` dihapus (memicu repaint area besar tiap
  frame), ditambah `contain: layout paint style`, durasi 0.42s→0.5s.
- **Sudut panel** memakai `corner-shape: squircle` (superellipse) dengan radius
  30px, bukan busur lingkaran biasa.
- `sysinfo` polling 2s → 15s saat panel tertutup.
- `base64` 0.22 → 0.23.

### Direncanakan
- Auto-update lewat `tauri-plugin-updater`
- Modul on/off dan tab default di Setelan

## [0.1.0] — 2026-10-25

Rilis pertama.

### Ditambahkan
- **Notch shell**: jendela transparan selalu di atas, morph pill ↔ panel dengan
  animasi pegas, tinggi panel menyesuaikan isi tab.
- **Hit-test kursor di Rust**: area transparan di bawah notch tidak menelan klik
  milik aplikasi lain (`set_ignore_cursor_events` + polling 70 ms).
- **Beranda**: jam besar, tanggal Indonesia, cuaca sekarang, prakiraan 5 hari,
  strip per jam, tugas berikutnya.
- **Musik via Windows SMTC**: judul, artis, album, sampul (stream → base64),
  posisi, play/pause, next/prev, seek. Jalan dengan Spotify, YouTube Music, VLC,
  dan aplikasi lain yang terdaftar di kontrol media Windows.
- **Tugas**: tambah/centang/hapus, filter Semua/Aktif/Selesai, tersimpan lokal.
- **Fokus**: Pomodoro 25/5/15 dengan ring progres dan hitungan sesi.
- **Sistem**: CPU, RAM, inti, uptime lewat `sysinfo`.
- **AI chat**: penyedia OpenAI-compatible (Gemini, OpenAI, Groq, OpenRouter,
  DeepSeek, Ollama) dengan API key milik pengguna.
- **Setelan**: aksen warna, ketebalan kaca, selalu di atas, kota cuaca, penyedia AI.
- Tray icon + menu, hotkey global **Alt+N**.
- Cuaca memakai Open-Meteo (tanpa API key).
- CI: installer NSIS + GitHub Release otomatis pada tag `v*`.

### Catatan teknis
- Kode Rust diverifikasi dengan `cargo check --target x86_64-pc-windows-msvc`.
- Belum ada code signing, jadi SmartScreen memberi peringatan saat pertama jalan.
- Belum ada test otomatis (unit, widget, maupun golden).
