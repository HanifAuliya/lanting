<div align="center">

<img src="docs/brand/lanting.svg" width="112" alt="Logo Lanting" />

# Lanting

**Dynamic Island yang ringan untuk Windows 11.**
Lagu, cuaca, jadwal sholat, pesan masuk, dan baterai, semuanya dari satu pil kecil di atas layar.

[![Build](https://github.com/HanifAuliya/lanting/actions/workflows/build.yml/badge.svg)](https://github.com/HanifAuliya/lanting/actions/workflows/build.yml)
[![Rilis terbaru](https://img.shields.io/github/v/release/HanifAuliya/lanting?label=rilis&color=14b8a6)](https://github.com/HanifAuliya/lanting/releases/latest)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4?logo=windows11&logoColor=white)
![.NET 10](https://img.shields.io/badge/.NET-10-512BD4?logo=dotnet&logoColor=white)
![WinUI 3](https://img.shields.io/badge/WinUI-3-0F6CBD)

<img src="docs/screenshots/dashboard-cuaca.png" width="620" alt="Dashboard Lanting di halaman Cuaca" />

[**Unduh**](https://github.com/HanifAuliya/lanting/releases/latest) · [Fitur](#fitur) · [Pasang](#pasang) · [Build sendiri](#build-sendiri)

</div>

---

## Tentang

Nama **Lanting** diambil dari *rumah lanting*, rumah rakit terapung khas Banjar: kecil, mengapung di atas, dan selalu ada saat dibutuhkan. Begitu juga aplikasinya: pil kecil yang menempel di tepi atas layar, diam saat tidak dipakai, dan terbuka jadi dashboard saat kursor berhenti di atasnya.

Dibuat supaya tetap ringan:

- **CPU 0% saat diam.** Semua berbasis event, tanpa polling.
- **Animasi spring 60 fps** yang dijalankan GPU (Windows Composition).
- **Target RAM idle di bawah 60 MB.**
- **Sembunyi otomatis** saat game, video, atau presentasi layar penuh.

## Fitur

### Wajah yang hidup

Saat tidak ada lagu, island menampilkan sepasang mata bercahaya yang bergantian dengan jam. Matanya bernapas, berkedip, melirik, mengikuti kursor, kadang penasaran atau melompat kecil. Ekspresinya mengikuti keadaan laptop: senang, ngantuk, tidur, cemas saat baterai lemah, merah saat hampir habis, hijau saat penuh.

<p align="center">
  <img src="docs/screenshots/wajah-senang.png" width="300" alt="Wajah senang" />
  &nbsp;
  <img src="docs/screenshots/wajah-biasa.png" width="300" alt="Wajah biasa" />
</p>

### Dashboard

Diamkan kursor sebentar di atas pil, dan dashboard terbuka. Ada menu ikon di atas, dan setiap menu membuka satu halaman.

| | |
| --- | --- |
| <img src="docs/screenshots/dashboard-cuaca.png" alt="Halaman Cuaca" /> | **🌦️ Cuaca**<br>Cuaca sekarang dengan warna sesuai cuacanya, suhu terasa, kelembapan, angin, dan perkiraan beberapa jam ke depan. |
| <img src="docs/screenshots/dashboard-sholat.png" alt="Halaman Sholat" /> | **🕌 Sholat**<br>Jadwal hari ini (Imsak sampai Isya) dihitung langsung di laptop dengan kriteria Kemenag, plus cincin hitung mundur ke waktu berikutnya. |
| <img src="docs/screenshots/dashboard-perangkat.png" alt="Halaman Perangkat" /> | **⌨️ Perangkat**<br>Keyboard, mouse, dan perangkat Bluetooth yang tersambung beserta sisa baterainya, plus pengaturan notifikasi baterai. |
| <img src="docs/screenshots/dashboard-aplikasi.png" alt="Halaman Aplikasi" /> | **🚀 Aplikasi**<br>Pintasan cepat ke File Explorer, Unduhan, Kalkulator, Notepad, Task Manager, dan Setelan. |

Ditambah halaman **🎵 Musik**: gambar album dengan cahaya warnanya, judul, **lirik sinkron**, dan tombol sebelumnya / putar / berikutnya. Bekerja dengan Spotify, YouTube Music, browser, dan Media Player.

### Notifikasi di island

Pesan WhatsApp (aplikasi maupun WhatsApp Web) dan Discord muncul langsung di island; klik untuk membuka aplikasinya. Saat masuk waktu sholat, island ikut mengingatkan.

<p align="center">
  <img src="docs/screenshots/notif-pesan.png" width="420" alt="Notifikasi pesan WhatsApp" />
  <br>
  <img src="docs/screenshots/notif-sholat.png" width="420" alt="Notifikasi waktu sholat" />
</p>

Island juga memberi tahu saat charger dicolok atau dicabut, keyboard/mouse Bluetooth tersambung atau terputus, dan saat baterai mulai lemah.

### Mengikuti Windows

Terang atau gelap mengikuti tema Windows, dengan warna aksen Windows. Latarnya agak transparan, atau bisa diganti ke solid / hitam pekat di Pengaturan.

<p align="center">
  <img src="docs/screenshots/dashboard-sholat-terang.png" width="620" alt="Dashboard dengan tema terang" />
</p>

### Dan lainnya

- **Dua bentuk**: **Notch** yang menempel di tepi atas layar, atau **Dynamic** yang melayang sedikit di bawahnya.
- **Pengaturan** lewat tombol ⚙️ di dashboard, ikon di system tray, atau klik kanan pil.
- **Jalan otomatis** saat Windows menyala (bisa dimatikan).
- **Dua bahasa**: Indonesia dan Inggris, dipilih di Pengaturan (berlaku setelah Lanting dimulai ulang).
- **Update otomatis**: Lanting mengecek rilis baru di GitHub dan bisa memasangnya sendiri (versi installer).

## Pasang

1. Buka halaman [Releases](https://github.com/HanifAuliya/lanting/releases/latest), lalu unduh `Lanting-Setup-x.y.z.exe`.
2. Jalankan installer. Tidak perlu hak admin.
3. Lanting muncul sebagai pil kecil di tengah atas layar, ditambah ikon di system tray.

> [!NOTE]
> Kalau Windows SmartScreen memperingatkan ("Windows protected your PC"), klik **More info** lalu **Run anyway**. Peringatan ini muncul karena installernya belum ditandatangani sertifikat berbayar.

Lebih suka tanpa install? Unduh versi **portable** (`.zip`) dari halaman yang sama, ekstrak, lalu jalankan `Lanting.exe`.

## Dibuat dengan

| | |
| --- | --- |
| Bahasa & runtime | C# di .NET 10 |
| UI | WinUI 3 (Windows App SDK 1.8) + [WinUIEx](https://github.com/dotMorten/WinUIEx) |
| Animasi | Windows Composition (spring, expression animation, DropShadow) |
| Data | [LRCLIB](https://lrclib.net) & NetEase (lirik), [Open-Meteo](https://open-meteo.com) (cuaca), [ipwho.is](https://ipwho.is) (lokasi) |
| Tes & rilis | xUnit, GitHub Actions, Inno Setup |

## Build sendiri

Yang perlu dipasang: [.NET 10 SDK](https://dotnet.microsoft.com/download/dotnet/10.0), [Git](https://git-scm.com/download/win), dan VS Code + extension **C# Dev Kit** (atau Visual Studio dengan workload "WinUI application development").

```powershell
git clone https://github.com/HanifAuliya/lanting.git
cd lanting
dotnet test tests/Lanting.Core.Tests     # tes unit
dotnet run --project src/Lanting.App     # jalankan island
```

Di VS Code, tekan **F5** untuk build + debug.

<details>
<summary><b>Struktur & arsitektur</b></summary>

```
src/
  Lanting.Core/     # logika island tanpa UI: controller prioritas, state machine, modul fitur
  Lanting.App/      # WinUI 3: window pil, animasi Composition, view per fitur
tests/
  Lanting.Core.Tests/
installer/          # skrip Inno Setup
docs/               # logo dan screenshot
```

- Modul fitur hanya bicara ke `IIslandHost` (Show / Withdraw) dan tidak pernah menyentuh UI.
- `IslandController` memilih konten yang tampil: prioritas tertinggi menang, bila sama yang terbaru.
- `IslandStateMachine` mengubah kejadian (konten, hover, fullscreen) menjadi state: Hidden, Compact, Expanded, Notification.
- Fitur baru = modul `IIslandModule` di Core + tampilannya `IIslandView` di App. `IslandWindow` tidak perlu diubah.
- API Windows (misalnya SMTC untuk media) ada di App di balik interface Core, supaya logika modul tetap bisa dites.
- Tidak ada polling: lirik maju dengan satu timer per baris, bukan pengecekan berkala.

</details>

<details>
<summary><b>Membuat rilis baru</b></summary>

1. Naikkan `<Version>` di `Directory.Build.props`, commit, lalu merge ke `main`.
2. Buat tag dan push:

   ```powershell
   git switch main
   git pull
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```

3. Workflow **release** otomatis membuat halaman Release berisi installer dan versi portable.

Build terbaru yang belum dirilis ada di tab **Actions**: pilih run terbaru, lalu unduh artifact **Lanting-Setup** atau **Lanting-win-x64**.

</details>

<details>
<summary><b>Perjalanan</b></summary>

| Versi | Isi |
| --- | --- |
| Milestone 1–6 (v0.1) | Fondasi, media lewat SMTC, animasi spring, lirik sinkron, baterai Bluetooth, installer |
| v0.2.0 | Menempel di atas layar, dashboard per menu, tema Windows, halaman Perangkat |
| v0.3.0 | Jadwal sholat, menu ikon, bentuk Notch/Dynamic, wajah berekspresi |
| v0.4.0 | Wajah lebih hidup, halaman Cuaca/Sholat/Perangkat/Aplikasi dirapikan |
| v0.5.0 | Notifikasi WhatsApp (aplikasi & web) dan Discord |
| v0.6.0 | Baterai laptop di dashboard, celah notch diperbaiki, Pengaturan dengan menu samping |
| v0.7.0 | Update otomatis, bahasa Inggris, progres lagu bisa digeser, pil tipis di atas jendela maksimal, wajah saat lagu dijeda |

</details>

## Privasi

- **Lirik**: judul dan artis lagu yang sedang diputar dikirim ke LRCLIB (atau NetEase bila tidak ketemu).
- **Cuaca & lokasi**: lokasi kira-kira dicari dari alamat internet lewat ipwho.is (paling sering 6 jam sekali), kecuali kota dipilih sendiri di Pengaturan. Cuaca diambil dari Open-Meteo paling sering 30 menit sekali, hanya saat halamannya dibuka.
- **Jadwal sholat** dihitung di laptop, tanpa internet.
- **Update**: Lanting bertanya ke GitHub Releases apakah ada versi baru; installernya diunduh dari GitHub dan dicek sidik jarinya sebelum dipasang.
- **Notifikasi pesan** dibaca dari Windows (izin "akses notifikasi") dan hanya ditampilkan di layar; tidak disimpan dan tidak dikirim ke mana pun.

Tidak ada data lain yang dikirim. Lirik dan cuaca bisa dimatikan di Pengaturan. Pengaturan disimpan di `%LOCALAPPDATA%\Lanting\settings.json`, log di `%LOCALAPPDATA%\Lanting\lanting.log`.

---

<div align="center">
Dibuat dengan ☕ oleh <a href="https://github.com/HanifAuliya">Hanif Auliya</a>
</div>
