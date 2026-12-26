# Noktah

Notch interaktif untuk Windows 10/11. Satu kapsul kecil di tepi atas layar
menampilkan jam, musik, lirik, dan status agent. Dekatkan kursor, dan kapsul itu
membuka panel berisi pemutar musik, tugas, timer fokus, info sistem, dan chat AI.
Jauhkan kursor, dan ia mengecil lagi.

![Halaman Beranda Noktah dengan navbar terbuka](docs/home.png)

Noktah ditulis dengan Rust memakai `egui`/`eframe`. Tidak ada WebView dan tidak
ada runtime yang perlu dipasang: aplikasinya satu berkas exe sekitar 12 MB.

[Unduh versi terbaru](https://github.com/AffanShz/noktah/releases/latest) ·
[Riwayat perubahan](CHANGELOG.md)

## Tampilan

**Saat tertutup**

| Memutar musik | Idle |
| --- | --- |
| ![Notch tertutup dengan sampul, lirik, Noki, dan equalizer](docs/pill-playing.png) | ![Notch tertutup dengan Noki, jam, dan equalizer](docs/pill-idle.png) |

**Saat terbuka**

| Musik | Lirik satu halaman |
| --- | --- |
| ![Halaman Musik dengan pemutar dan lirik](docs/music.png) | ![Lirik satu halaman dengan romaji dan terjemahan](docs/music-lyrics.png) |

| Fokus | Tugas |
| --- | --- |
| ![Timer fokus yang tertaut ke sebuah tugas](docs/focus.png) | ![Daftar tugas dengan pengingat](docs/tasks.png) |

| Sistem | Tanya |
| --- | --- |
| ![Cuaca, CPU, dan memori](docs/system.png) | ![Chat AI dengan tombol aksi cepat](docs/ask.png) |

| Agent |
| --- |
| ![Permintaan izin dari agent dengan tombol Allow dan Deny](docs/agent.png) |

**Setelan** dibuka di jendela terpisah, jadi perubahannya langsung terlihat di notch.

![Jendela Setelan, tab Layar](docs/settings.png)

*Gambar dirender dari kode aplikasi memakai data contoh.*

## Halaman

Berpindah halaman lewat navbar, tombol panah, atau `Alt+1` sampai `Alt+7`. Halaman
yang tidak dipakai bisa dimatikan di **Setelan → Layar → Menu Navigasi**.

### Beranda

Pemutar musik ringkas dan agenda terdekat. Sisi kanannya bisa diisi salah satu dari:
kuota token, tugas, timer fokus, CPU & RAM, atau dikosongkan. Kuota token adalah sisa
kuota Antigravity, dibaca dari 9Router yang berjalan di komputer yang sama.

Agenda diambil dari berkas `.ics` lokal, termasuk acara berulang. Rapat yang punya
tautan mendapat tombol **Gabung**, dan pengingatnya bisa diatur.

### Musik

- Mengendalikan pemutar apa pun yang terdaftar di Windows (Spotify, browser, dan
  lainnya) tanpa login.
- Lirik tersinkron dari LRCLIB, KuGou, atau NetEase, atau dari berkas `.lrc` milik
  sendiri. Klik satu baris untuk melompat ke bagian itu.
- Romaji untuk lagu Jepang dan Korea, serta terjemahan lirik.
- Tombol lirik mengganti tampilan pemutar + lirik menjadi lirik satu halaman.
- Geser waktu lirik per lagu, dan sematkan baris favorit.

### Fokus

Timer Pomodoro yang bisa ditautkan ke tugas, dengan target harian dan rekap 7 hari.
Selama sesi berjalan, notifikasi pengingat ditahan dan diringkas setelahnya.

### Tugas

Ketik `@14:30` di akhir tugas untuk memasang pengingat. Pengingat yang muncul bisa
ditunda 5, 10, atau 30 menit, atau langsung ditandai selesai. Ada juga riwayat
pengingat, catatan bebas, dan rak untuk menampung berkas yang diseret ke notch.

### Sistem

Cuaca, CPU, memori, dan lama komputer menyala. Halaman ini juga menampilkan hingga
6 kartu status kustom yang dikirim lewat `noktah-hook`:

```powershell
noktah-hook tile build "Passed" --tone success --progress 100 --pin-mini
```

Kartu bisa diberi masa berlaku (`--ttl`) dan disematkan ke notch kecil (`--pin-mini`).

### Tanya

Chat AI dengan kunci API sendiri: Google Gemini, OpenAI, OpenRouter, Groq, DeepSeek,
atau model lokal lewat Ollama. Ada tombol cepat untuk menerjemahkan, meringkas, atau
menjelaskan teks yang diketik atau yang ada di clipboard.

### Agent

Menampilkan aktivitas Claude Code atau skrip lain yang memanggil `noktah-hook`.
Permintaan izin membuka notch secara otomatis dan bisa dijawab dengan tombol, atau
dengan `Alt+Y` (izinkan) dan `Alt+D` (tolak). Beberapa permintaan dijawab bergiliran.

Statusnya digambarkan oleh **Noki**, maskot yang matanya mengikuti kursor:

| Warna Noki | Arti |
| --- | --- |
| Abu-abu, mata terpejam | Tidak ada agent, atau kursor diam lebih dari 45 detik |
| Putih | Agent siap |
| Ungu | Berpikir |
| Hijau | Menjalankan perintah |
| Kuning | Menunggu izin |
| Toska | Selesai |
| Merah | Gagal |

## Notch kecil

Isi notch saat tertutup diatur di **Setelan → Musik & Lirik → Baris minimal**, satu
per satu atau lewat preset:

| Preset | Isinya saat musik diputar |
| --- | --- |
| **Standar** | Sampul, equalizer, dan progres, tanpa lirik |
| **Mode Lirik** | Sampul, lirik, equalizer, dan progres |
| **Fokus Lirik** | Lirik dan progres |
| **Lengkap** | Semuanya, termasuk judul, kontrol putar, dan jam |

Noki ikut tampil selama ada agent yang aktif, kecuali di **Fokus Lirik**. Indikator
CPU dan RAM punya sakelar sendiri.

- Lirik yang panjang berjalan sampai kata terakhir sebelum barisnya berganti.
- Lagu tanpa lirik kembali ke tampilan idle bila sampul dan equalizer dimatikan.
- Notch menghalangi tab browser? Aktifkan **Setelan → Layar → Izinkan geser notch**,
  lalu tahan dan seret notch ke kiri atau kanan.

## Mengendalikan notch

| Cara | Fungsi |
| --- | --- |
| Dekatkan atau jauhkan kursor | Membuka atau menutup panel |
| `Alt+N` | Membuka atau menutup dari aplikasi apa pun |
| `Alt+1` … `Alt+7` | Pindah halaman saat panel terbuka |
| `Esc` | Menutup panel |
| Ikon di tray | Tampilkan, sembunyikan, mulai bersama Windows, keluar |
| Ikon gerigi di navbar | Membuka Setelan |

Notch juga bisa pindah ke layar tempat kursor berada, bersembunyi saat ada aplikasi
layar penuh, dan mengurangi animasi bila Windows diatur begitu.

Tampilannya bisa diubah di **Setelan → Tampilan**: 5 preset tema (*Obsidian*,
*Liquid Glass*, *Midnight Frost*, *Aurora*, *Emerald Slate*), warna aksen bebas atau
mengikuti sampul album, dan efek kaca. Tema bisa diekspor dan diimpor sebagai JSON.

## Pemasangan

1. Unduh `noktah-<versi>-win64.zip` dari
   [halaman rilis](https://github.com/AffanShz/noktah/releases/latest).
2. Ekstrak ke folder tetap, lalu jalankan `noktah-native.exe`.

| Berkas di dalam zip | Kegunaan |
| --- | --- |
| `noktah-native.exe` | Aplikasi utama (sekitar 12 MB) |
| `noktah-hook.exe` | Penghubung agent dan kartu status (sekitar 200 KB) |
| `BACA-DULU.txt` | Checksum SHA-256 kedua berkas |

Versi berikutnya bisa dipasang dari **Setelan → Tentang**. Unduhannya dicocokkan
dengan checksum SHA-256 sebelum dipasang.

**Muncul peringatan SmartScreen?** Berkas rilis saat ini belum ditandatangani secara
digital. Cocokkan checksum-nya dengan `BACA-DULU.txt`, lalu pilih **More info** →
**Run anyway**.

**Winget:** paket Noktah belum ada di repositori winget. Manifesnya sudah disertakan
di setiap rilis; langkah pengajuannya ada di [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md).

### Menghubungkan Claude Code

1. Buka **Setelan → AI**, lalu nyalakan **Daftarkan noktah-hook ke PATH**.
2. Klik **Salin Prompt**, lalu tempel ke Claude Code.

Tab yang sama menyediakan konfigurasi JSON dan contoh perintah untuk alat lain.

## Privasi

Tidak ada telemetri, akun, atau server milik Noktah. Setelan, tugas, dan cache
disimpan di `%APPDATA%\Noktah`, dan kunci API dienkripsi dengan Windows DPAPI.

Data hanya keluar untuk fitur yang memerlukannya:

| Fitur | Tujuan | Yang dikirim |
| --- | --- | --- |
| Lirik | LRCLIB, KuGou, NetEase | Judul, artis, album, dan durasi lagu |
| Romaji untuk lirik berkanji | Google Translate, lalu penyedia AI pilihanmu bila gagal | Teks lirik |
| Terjemahan lirik | Penyedia AI pilihanmu | Teks lirik, bila sumber lirik tidak punya terjemahan |
| Chat AI | Penyedia AI pilihanmu | Isi percakapan |
| Cuaca | Open-Meteo | Nama kota di Setelan |
| Cek pembaruan | GitHub | Hanya saat tombolnya diklik |

Berkas `.lrc` milik sendiri tidak dikirim ke mana pun kecuali diizinkan per lagu.

## Pengembangan

Membutuhkan Rust stable dengan toolchain MSVC (`x86_64-pc-windows-msvc`).

```bash
cd native
cargo run -p noktah-native --release    # jalankan
cargo test --workspace                  # tes
cargo build --release --target x86_64-pc-windows-msvc
```

Hasil build ada di `native/target/x86_64-pc-windows-msvc/release/`.

Tampilan bisa diperiksa tanpa membuka aplikasi. Perintah berikut merender ulang gambar
di README ini:

```bash
NOKTAH_README_DIR=../../docs cargo test -p noktah-native readme_images_test
```

### Struktur repositori

```
native/
  core/src/              Logika murni, tanpa GUI, Win32, atau jaringan
    lrc.rs lyrics.rs translit.rs lyric_prefs.rs    Lirik dan romaji
    calendar.rs reminders.rs                       Agenda dan pengingat
    model.rs settings.rs theme_preset.rs tile.rs   Data, setelan, tema
    format.rs i18n.rs pill.rs                      Format, bahasa (ID/EN), notch kecil
  app/src/
    application/         Use case dan trait ports
    infrastructure/      SMTC, Win32, DPAPI, lirik, cuaca, AI, IPC, pembaruan
    presentation/        Antarmuka egui
      pages/             home, music, focus, tasks, system, ask, agent, settings
      shell/             Animasi notch, jendela, dan sinkronisasi data
      mini.rs            Isi notch kecil
      mascot.rs          Noki
  hook/src/main.rs       Biner noktah-hook
assets/icons/            Ikon SVG
docs/                    Gambar README, panduan distribusi, dan catatan gerak
packaging/winget/        Pembuat dan pemeriksa manifes winget
```

## Lisensi

[MIT](LICENSE)
