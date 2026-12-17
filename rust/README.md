# Lanting versi Rust + Slint

Lanting sedang dipindah dari C# + WinUI 3 ke Rust + [Slint](https://slint.dev), tahap demi tahap ([issue #31](https://github.com/HanifAuliya/lanting/issues/31)). Versi C# di `src/` tetap yang dirilis sampai versi Rust menyamai fiturnya.

## Isi

```
crates/
  lanting-core/   # logika tanpa UI: lirik (LRC, LRCLIB, NetEase), jadwal sholat, lokasi, cuaca, cek update
  lanting-app/    # aplikasi Slint: pil di tepi atas layar, lagu + lirik dari Windows (SMTC), dashboard saat di-hover
```

## Menjalankan

Butuh [Rust](https://rustup.rs) dan Visual Studio Build Tools (workload "Desktop development with C++").

```powershell
cd rust
cargo test                     # tes unit
cargo run -p lanting-core --example live   # coba semua layanan internet sungguhan
cargo run --release            # jalankan pil
```

Pil versi Release memakai renderer software Slint: sekitar 19 MB RAM dan CPU 0% saat diam.

`LANTING_SMOKE_EXPANDED=1` membuka dashboard langsung tanpa hover (dipakai CI).
