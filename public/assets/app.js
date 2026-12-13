(() => {
  const HISTORY_KEY = "grama_ig_history_v1";
  const MAX_HISTORY = 6;

  const form = document.getElementById("resolve-form");
  const urlInput = document.getElementById("ig-url");
  const clearBtn = document.getElementById("clear-btn");
  const pasteBtn = document.getElementById("paste-btn");
  const submitBtn = document.getElementById("submit-btn");
  const btnLabel = submitBtn.querySelector(".btn-label");
  const spinner = submitBtn.querySelector(".spinner");
  const errorBox = document.getElementById("error-box");

  const resultSection = document.getElementById("result-section");
  const resultCover = document.getElementById("result-cover");
  const resultVideo = document.getElementById("result-video");
  const resultBadge = document.getElementById("result-badge");
  const previewToggle = document.getElementById("preview-toggle");

  const authorAvatar = document.getElementById("author-avatar");
  const authorFallback = document.getElementById("author-fallback");
  const authorName = document.getElementById("author-name");
  const authorHandle = document.getElementById("author-handle");
  const engineTag = document.getElementById("engine-tag");
  const resultCaption = document.getElementById("result-caption");

  const statsRow = document.getElementById("stats-row");
  const statLikes = document.getElementById("stat-likes");
  const statComments = document.getElementById("stat-comments");
  const statViewsWrap = document.getElementById("stat-views-wrap");
  const statViews = document.getElementById("stat-views");

  const downloadActions = document.getElementById("download-actions");
  const carouselBlock = document.getElementById("carousel-block");
  const carouselCount = document.getElementById("carousel-count");
  const carouselGrid = document.getElementById("carousel-grid");
  const downloadAllBtn = document.getElementById("download-all-btn");

  const historySection = document.getElementById("history-section");
  const historyList = document.getElementById("history-list");
  const clearHistoryBtn = document.getElementById("clear-history-btn");
  const toastEl = document.getElementById("toast");

  let currentPost = null;
  let toastTimer = null;

  function showToast(msg) {
    toastEl.textContent = msg;
    toastEl.classList.remove("hidden");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.add("hidden"), 2600);
  }

  function showError(msg) {
    errorBox.textContent = msg;
    errorBox.classList.remove("hidden");
  }

  function hideError() {
    errorBox.textContent = "";
    errorBox.classList.add("hidden");
  }

  function setLoading(loading) {
    submitBtn.disabled = loading;
    btnLabel.textContent = loading ? "Memproses" : "Proses";
    spinner.classList.toggle("hidden", !loading);
  }

  function formatNumber(n) {
    if (!n || n <= 0) return "0";
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
    if (n >= 1_000) return `${(n / 1_000).toFixed(1).replace(/\.0$/, "")}K`;
    return String(n);
  }

  function buildProxyUrl(mediaUrl, { filename = "grama-ig", type = "video", mode = "download" } = {}) {
    const params = new URLSearchParams({
      url: mediaUrl,
      filename,
      type,
      mode,
    });
    return `/api/download?${params.toString()}`;
  }

  function resetPreview() {
    resultVideo.pause();
    resultVideo.removeAttribute("src");
    resultVideo.load();
    resultVideo.classList.add("hidden");
    resultCover.classList.remove("hidden");
  }

  function renderPost(post, engine = "rust") {
    currentPost = post;
    resetPreview();

    const firstItem = post.items[0];
    const thumbSrc = post.thumbnail || firstItem?.thumbnail || "";

    resultCover.src = thumbSrc
      ? buildProxyUrl(thumbSrc, { filename: `${post.shortcode}-cover`, type: "photo", mode: "preview" })
      : "";

    const badgeText =
      post.media_type === "carousel"
        ? `CAROUSEL · ${post.items.length}`
        : post.media_type === "video"
          ? "VIDEO HD"
          : "FOTO HD";
    resultBadge.textContent = badgeText;

    const firstVideo = post.items.find((item) => item.type === "video");
    if (firstVideo) {
      previewToggle.classList.remove("hidden");
      previewToggle.onclick = () => {
        resultCover.classList.add("hidden");
        previewToggle.classList.add("hidden");
        resultVideo.src = buildProxyUrl(firstVideo.url, {
          filename: `${post.shortcode}-preview`,
          type: "video",
          mode: "preview",
        });
        resultVideo.classList.remove("hidden");
        resultVideo.play().catch(() => {});
      };
    } else {
      previewToggle.classList.add("hidden");
      previewToggle.onclick = null;
    }

    const uname = post.author?.username || "instagram";
    authorName.textContent = post.author?.full_name || uname;
    authorHandle.textContent = `@${uname}`;
    engineTag.textContent = engine;

    if (post.author?.avatar) {
      authorAvatar.src = buildProxyUrl(post.author.avatar, {
        filename: `${uname}-avatar`,
        type: "photo",
        mode: "preview",
      });
      authorAvatar.classList.remove("hidden");
      authorFallback.classList.add("hidden");
    } else {
      authorAvatar.classList.add("hidden");
      authorFallback.textContent = uname.slice(0, 2).toUpperCase();
      authorFallback.classList.remove("hidden");
    }

    resultCaption.textContent = post.caption || "Tanpa keterangan.";

    const likes = post.stats?.likes || 0;
    const comments = post.stats?.comments || 0;
    const views = post.stats?.views || 0;
    if (likes > 0 || comments > 0 || views > 0) {
      statLikes.textContent = formatNumber(likes);
      statComments.textContent = formatNumber(comments);
      if (views > 0) {
        statViews.textContent = formatNumber(views);
        statViewsWrap.classList.remove("hidden");
      } else {
        statViewsWrap.classList.add("hidden");
      }
      statsRow.classList.remove("hidden");
    } else {
      statsRow.classList.add("hidden");
    }

    // Download actions
    downloadActions.innerHTML = "";
    if (post.items.length === 1) {
      const item = post.items[0];
      const isVideo = item.type === "video";
      const fileBase = `grama_${uname}_${post.shortcode}`;
      const dlHref = buildProxyUrl(item.url, {
        filename: fileBase,
        type: isVideo ? "video" : "photo",
        mode: "download",
      });

      const primaryLink = document.createElement("a");
      primaryLink.href = dlHref;
      primaryLink.className = "dl-btn primary";
      primaryLink.innerHTML = `
        <span>${isVideo ? "Unduh Video Tanpa Watermark" : "Unduh Foto Kualitas Asli"}</span>
        <span class="dl-meta">${isVideo ? "MP4" : "JPG"}</span>
      `;
      downloadActions.appendChild(primaryLink);

      if (isVideo && item.thumbnail) {
        const coverLink = document.createElement("a");
        coverLink.href = buildProxyUrl(item.thumbnail, {
          filename: `${fileBase}_cover`,
          type: "photo",
          mode: "download",
        });
        coverLink.className = "dl-btn";
        coverLink.innerHTML = `
          <span>Unduh Thumbnail Cover</span>
          <span class="dl-meta">JPG</span>
        `;
        downloadActions.appendChild(coverLink);
      }

      carouselBlock.classList.add("hidden");
    } else {
      const summaryBtn = document.createElement("button");
      summaryBtn.type = "button";
      summaryBtn.className = "dl-btn primary";
      summaryBtn.innerHTML = `
        <span>Unduh Semua Slide (${post.items.length} media)</span>
        <span class="dl-meta">BATCH</span>
      `;
      summaryBtn.addEventListener("click", () => downloadAllSlides(post));
      downloadActions.appendChild(summaryBtn);

      carouselCount.textContent = `Slide Carousel (${post.items.length} media)`;
      carouselGrid.innerHTML = "";
      post.items.forEach((item, idx) => {
        const isVideo = item.type === "video";
        const fileBase = `grama_${uname}_${post.shortcode}_${idx + 1}`;
        const thumbUrl = buildProxyUrl(item.thumbnail || item.url, {
          filename: `${fileBase}_thumb`,
          type: "photo",
          mode: "preview",
        });
        const dlUrl = buildProxyUrl(item.url, {
          filename: fileBase,
          type: isVideo ? "video" : "photo",
          mode: "download",
        });

        const card = document.createElement("div");
        card.className = "slide-card";
        card.innerHTML = `
          <img src="${thumbUrl}" alt="Slide ${idx + 1}" loading="lazy" />
          <span class="slide-kind">${isVideo ? "MP4" : "JPG"} #${idx + 1}</span>
          <a href="${dlUrl}" class="slide-dl">Unduh</a>
        `;
        carouselGrid.appendChild(card);
      });

      downloadAllBtn.onclick = () => downloadAllSlides(post);
      carouselBlock.classList.remove("hidden");
    }

    resultSection.classList.remove("hidden");
  }

  function downloadAllSlides(post) {
    const uname = post.author?.username || "instagram";
    showToast(`Memulai unduhan ${post.items.length} media...`);
    post.items.forEach((item, idx) => {
      setTimeout(() => {
        const a = document.createElement("a");
        a.href = buildProxyUrl(item.url, {
          filename: `grama_${uname}_${post.shortcode}_${idx + 1}`,
          type: item.type === "video" ? "video" : "photo",
          mode: "download",
        });
        a.style.display = "none";
        document.body.appendChild(a);
        a.click();
        a.remove();
      }, idx * 550);
    });
  }

  function loadHistory() {
    try {
      const raw = localStorage.getItem(HISTORY_KEY);
      return raw ? JSON.parse(raw) : [];
    } catch {
      return [];
    }
  }

  function saveHistory(url, post) {
    const list = loadHistory().filter((item) => item.shortcode !== post.shortcode);
    list.unshift({
      url,
      shortcode: post.shortcode,
      username: post.author?.username || "instagram",
      media_type: post.media_type,
      count: post.items.length,
      thumbnail: post.thumbnail || post.items[0]?.thumbnail || "",
    });
    localStorage.setItem(HISTORY_KEY, JSON.stringify(list.slice(0, MAX_HISTORY)));
    renderHistory();
  }

  function renderHistory() {
    const list = loadHistory();
    if (!list.length) {
      historySection.classList.add("hidden");
      return;
    }

    historyList.innerHTML = "";
    list.forEach((entry) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "history-item";
      const thumb = entry.thumbnail
        ? buildProxyUrl(entry.thumbnail, {
            filename: `${entry.shortcode}_hist`,
            type: "photo",
            mode: "preview",
          })
        : "";

      btn.innerHTML = `
        <img class="history-thumb" src="${thumb}" alt="" loading="lazy" />
        <div class="history-meta">
          <div class="history-user">@${entry.username}</div>
          <div class="history-sub">${entry.media_type.toUpperCase()} · ${entry.shortcode}</div>
        </div>
      `;
      btn.addEventListener("click", () => {
        urlInput.value = entry.url;
        clearBtn.classList.remove("hidden");
        resolveUrl(entry.url);
      });
      historyList.appendChild(btn);
    });

    historySection.classList.remove("hidden");
  }

  async function resolveUrl(rawUrl) {
    const trimmed = rawUrl.trim();
    hideError();

    if (!trimmed) {
      showError("Masukkan tautan Reels, Video, atau Foto Instagram terlebih dahulu.");
      return;
    }

    setLoading(true);
    try {
      const res = await fetch(`/api/resolve?url=${encodeURIComponent(trimmed)}`);
      const payload = await res.json().catch(() => null);

      if (!res.ok || !payload?.ok) {
        showError(payload?.error || "Gagal memproses tautan Instagram. Coba lagi.");
        return;
      }

      renderPost(payload.data, payload.engine || "rust");
      saveHistory(trimmed, payload.data);
    } catch {
      showError("Tidak dapat terhubung ke server. Periksa koneksi internet kamu.");
    } finally {
      setLoading(false);
    }
  }

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    resolveUrl(urlInput.value);
  });

  urlInput.addEventListener("input", () => {
    clearBtn.classList.toggle("hidden", !urlInput.value.trim());
    hideError();
  });

  clearBtn.addEventListener("click", () => {
    urlInput.value = "";
    clearBtn.classList.add("hidden");
    hideError();
    urlInput.focus();
  });

  pasteBtn.addEventListener("click", async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text && text.trim()) {
        urlInput.value = text.trim();
        clearBtn.classList.remove("hidden");
        hideError();
        showToast("Tautan ditempel dari clipboard");
      } else {
        showToast("Clipboard kosong");
      }
    } catch {
      showToast("Izinkan akses clipboard atau tekan Ctrl+V");
      urlInput.focus();
    }
  });

  clearHistoryBtn.addEventListener("click", () => {
    localStorage.removeItem(HISTORY_KEY);
    renderHistory();
    showToast("Riwayat dibersihkan");
  });

  renderHistory();
})();
