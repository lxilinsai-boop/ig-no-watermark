<!DOCTYPE html>
<html lang="id">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>Grama — Unduh Video &amp; Foto Instagram Tanpa Watermark</title>
  <meta
    name="description"
    content="Unduh Reels, video, foto, dan carousel Instagram tanpa watermark dalam kualitas asli. Minimalis, cepat, ditenagai Laravel & Rust di Vercel."
  />
  <meta name="theme-color" content="#09090b" />
  <link rel="preconnect" href="https://fonts.googleapis.com" />
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
  <link
    href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500&family=Plus+Jakarta+Sans:wght@400;500;600;700&display=swap"
    rel="stylesheet"
  />
  <link rel="stylesheet" href="/assets/styles.css" />
</head>
<body>
  <div class="ambient-glow" aria-hidden="true"></div>

  <div class="page">
    <header class="topbar">
      <a href="/" class="brand" aria-label="Grama Beranda">
        <span class="brand-mark" aria-hidden="true"></span>
        <span class="brand-name">Grama<span class="brand-dot">.</span></span>
      </a>
      <div class="tech-pill" title="Laravel UI + Rust Serverless di Vercel">
        <span class="status-dot" aria-hidden="true"></span>
        <span>Laravel · Rust · Vercel</span>
      </div>
    </header>

    <main class="main">
      <section class="hero">
        <p class="eyebrow">Tanpa Watermark · Kualitas Asli</p>
        <h1 class="headline">Unduh video &amp; foto IG<br />dengan satu klik.</h1>
        <p class="subhead">
          Tempel tautan Reels, Post video, Foto, Carousel, atau Story Instagram publik untuk menyimpan media jernih tanpa tanda air.
        </p>

        <form id="resolve-form" class="input-shell" novalidate>
          <div class="input-icon" aria-hidden="true">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
              <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
              <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
            </svg>
          </div>

          <input
            id="ig-url"
            type="url"
            inputmode="url"
            autocomplete="off"
            spellcheck="false"
            placeholder="Tempel tautan Instagram (/reel/..., /p/..., atau /stories/...)..."
            aria-label="Tautan video atau foto Instagram"
            required
          />

          <button
            type="button"
            id="clear-btn"
            class="icon-btn hidden"
            title="Hapus tautan"
            aria-label="Hapus tautan"
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
              <path d="M18 6 6 18M6 6l12 12" />
            </svg>
          </button>

          <button type="button" id="paste-btn" class="ghost-btn" title="Tempel dari clipboard">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
              <rect x="9" y="2" width="6" height="4" rx="1" />
              <path d="M8 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2" />
            </svg>
            <span>Tempel</span>
          </button>

          <button type="submit" id="submit-btn" class="primary-btn">
            <span class="btn-label">Proses</span>
            <span class="spinner hidden" aria-hidden="true"></span>
          </button>
        </form>

        <p id="error-box" class="error-box hidden" role="alert"></p>
      </section>

      <!-- Result Card -->
      <section id="result-section" class="result-card hidden" aria-live="polite">
        <div class="result-grid">
          <div class="media-preview">
            <img id="result-cover" src="" alt="Pratinjau media Instagram" class="cover-img" />
            <video id="result-video" class="preview-video hidden" controls playsinline></video>
            <span id="result-badge" class="type-badge">VIDEO</span>
            <button type="button" id="preview-toggle" class="play-overlay hidden" title="Putar pratinjau video" aria-label="Putar pratinjau video">
              <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor">
                <path d="M8 5.14v14l11-7-11-7z" />
              </svg>
            </button>
          </div>

          <div class="result-info">
            <div class="author-row">
              <img id="author-avatar" src="" alt="" class="avatar hidden" />
              <div id="author-fallback" class="avatar avatar-fallback">IG</div>
              <div class="author-meta">
                <div id="author-name" class="author-name">Instagram</div>
                <div id="author-handle" class="author-handle">@username</div>
              </div>
              <span id="engine-tag" class="engine-tag">rust</span>
            </div>

            <p id="result-caption" class="caption-text"></p>

            <div id="stats-row" class="stats-row hidden" aria-label="Statistik postingan">
              <span id="stat-likes-wrap" class="stat"><strong id="stat-likes">0</strong> suka</span>
              <span id="stat-comments-wrap" class="stat">· <strong id="stat-comments">0</strong> komentar</span>
              <span id="stat-views-wrap" class="stat hidden">· <strong id="stat-views">0</strong> tayangan</span>
            </div>

            <div id="download-actions" class="actions-stack"></div>
          </div>
        </div>

        <!-- Carousel Slides -->
        <div id="carousel-block" class="carousel-block hidden">
          <div class="carousel-header">
            <span id="carousel-count" class="carousel-title">Slide Carousel</span>
            <button type="button" id="download-all-btn" class="mini-btn">Unduh Semua</button>
          </div>
          <div id="carousel-grid" class="carousel-grid"></div>
        </div>
      </section>

      <!-- Local History -->
      <section id="history-section" class="history-section hidden">
        <div class="history-head">
          <h2 class="history-title">Terakhir diproses</h2>
          <button type="button" id="clear-history-btn" class="text-btn">Bersihkan</button>
        </div>
        <div id="history-list" class="history-list"></div>
      </section>
    </main>

    <footer class="footer">
      <span>Grama · Hanya untuk postingan Instagram publik.</span>
      <span class="footer-meta">Laravel + Rust</span>
    </footer>
  </div>

  <div id="toast" class="toast hidden" role="status" aria-live="polite"></div>

  <script src="/assets/app.js" defer></script>
</body>
</html>
