# Grama — Instagram No-Watermark Downloader (Laravel + Rust + Vercel)

Website minimalis untuk mengunduh **Reels, Video, Foto HD, dan Carousel Instagram** tanpa watermark. Dibangun dengan kombinasi **Laravel** (antarmuka Blade & routing web) dan **Rust Serverless Functions** (`vercel_runtime` v2) untuk pemrosesan & proxy media berkecepatan tinggi di **Vercel**.

## Struktur Proyek

```text
.
├── api/
│   ├── index.php        # Entrypoint Laravel untuk Vercel (vercel-php)
│   ├── resolve.rs       # GET /api/resolve?url=<link_ig> (Rust Serverless)
│   └── download.rs      # GET /api/download?url=<cdn_url>&filename=<nama>&type=video|photo
├── app/
│   ├── Http/Controllers/InstagramController.php
│   └── Services/InstagramResolver.php   # Fallback lokal untuk `php artisan serve`
├── resources/views/
│   └── home.blade.php   # Halaman utama minimalis
├── public/assets/
│   ├── styles.css       # Desain dark-minimalist responsif
│   └── app.js           # Paste 1-klik, pratinjau video/foto/carousel, unduh & riwayat lokal
├── routes/web.php
├── Cargo.toml           # Dependensi & binary target Rust (vercel_runtime v2)
└── vercel.json          # Routing gabungan Laravel (PHP) + Rust di Vercel
```

## Fitur

- **Video, Reels, Foto HD & Carousel**: mendeteksi otomatis postingan tunggal maupun multi-slide (termasuk tombol **Unduh Semua**).
- **Arsitektur Hybrid Laravel + Rust**:
  - Di **Vercel**: halaman web disajikan oleh **Laravel** (`api/index.php`), sedangkan endpoint `/api/resolve` dan `/api/download` dijalankan oleh **Rust native** (`api/resolve.rs` & `api/download.rs`).
  - Di **Lokal**: cukup jalankan `php artisan serve` — Laravel sudah dilengkapi `InstagramResolver` agar bisa diuji langsung tanpa perlu menginstal Rust di komputer lokal.
- **Smart Download & Preview Proxy**:
  - Thumbnail & foto diproksi dengan header `Cross-Origin-Resource-Policy: cross-origin` agar pratinjau tidak terblokir browser.
  - File besar (> 4.2 MB) otomatis diarahkan ke CDN agar tidak terkena batas payload serverless Vercel.
  - Validasi domain CDN resmi Instagram/Meta (`cdninstagram.com`, `fbcdn.net`, `instagram.com`).

## Cara Menjalankan di Lokal

```bash
php artisan serve
```

Lalu buka `http://127.0.0.1:8000` di browser.

## Cara Deploy ke Vercel

1. Push folder proyek ini ke repository **GitHub** kamu.
2. Buka [vercel.com/new](https://vercel.com/new) dan pilih repository tersebut.
3. Di menu **Environment Variables** pada dashboard Vercel, tambahkan satu variabel:
   - `APP_KEY`: salin nilai `APP_KEY=base64:...` dari file `.env` lokal kamu (atau buat baru dengan `php artisan key:generate --show`).
4. Klik **Deploy** — Vercel otomatis menjalankan runtime **PHP (Laravel)** untuk `api/index.php` dan mengompilasi **Rust** untuk `api/resolve.rs` serta `api/download.rs`.
