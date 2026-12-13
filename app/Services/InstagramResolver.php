<?php

namespace App\Services;

use Illuminate\Support\Facades\Http;

class InstagramResolver
{
    private const USER_AGENT = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';
    private const IG_APP_ID = '936619743392459';
    private const GRAPHQL_DOC_IDS = ['8845758582119845', '10015901848480474'];

    private const ALLOWED_CDN_SUFFIXES = [
        'cdninstagram.com',
        'fbcdn.net',
        'instagram.com',
        'instagr.am',
        'akamaihd.net',
    ];

    public function isValidInstagramUrl(string $input): bool
    {
        $parts = parse_url($input);
        if (!is_array($parts)) {
            return false;
        }
        $scheme = strtolower($parts['scheme'] ?? '');
        $host = strtolower($parts['host'] ?? '');

        if (!in_array($scheme, ['http', 'https'], true) || $host === '') {
            return false;
        }

        return $host === 'instagram.com'
            || str_ends_with($host, '.instagram.com')
            || $host === 'instagr.am'
            || str_ends_with($host, '.instagr.am');
    }

    public function isAllowedMediaUrl(string $input): bool
    {
        $parts = parse_url($input);
        if (!is_array($parts)) {
            return false;
        }
        $scheme = strtolower($parts['scheme'] ?? '');
        $host = strtolower($parts['host'] ?? '');

        if (!in_array($scheme, ['http', 'https'], true) || $host === '') {
            return false;
        }

        foreach (self::ALLOWED_CDN_SUFFIXES as $suffix) {
            if ($host === $suffix || str_ends_with($host, '.' . $suffix)) {
                return true;
            }
        }

        return false;
    }

    public function extractShortcode(string $url): ?string
    {
        $path = parse_url($url, PHP_URL_PATH) ?? '';
        $segments = array_values(array_filter(explode('/', $path), fn ($s) => $s !== ''));

        for ($i = 0; $i < count($segments); $i++) {
            $seg = strtolower($segments[$i]);
            if (in_array($seg, ['p', 'reel', 'reels', 'tv'], true) && isset($segments[$i + 1])) {
                $code = trim($segments[$i + 1]);
                if ($code !== '' && preg_match('/^[A-Za-z0-9_-]+$/', $code)) {
                    return $code;
                }
            }
        }

        return null;
    }

    public function extractStoryTarget(string $url): ?array
    {
        $path = parse_url($url, PHP_URL_PATH) ?? '';
        $segments = array_values(array_filter(explode('/', $path), fn ($s) => $s !== ''));

        for ($i = 0; $i < count($segments); $i++) {
            if (strtolower($segments[$i]) === 'stories' && isset($segments[$i + 1])) {
                $username = trim($segments[$i + 1]);
                if ($username === '') {
                    return null;
                }
                $storyId = null;
                if (isset($segments[$i + 2])) {
                    $cand = trim($segments[$i + 2]);
                    if ($cand !== '' && ctype_digit($cand)) {
                        $storyId = $cand;
                    }
                }
                return ['username' => $username, 'story_id' => $storyId];
            }
        }

        return null;
    }

    public function resolve(string $targetUrl): array
    {
        $storyTarget = $this->extractStoryTarget($targetUrl);
        if ($storyTarget !== null) {
            return $this->resolveStory($storyTarget['username'], $storyTarget['story_id']);
        }

        $shortcode = $this->extractShortcode($targetUrl);

        if (!$shortcode) {
            try {
                $res = Http::withHeaders(['User-Agent' => self::USER_AGENT])
                    ->timeout(12)
                    ->get($targetUrl);
                $effectiveUrl = (string) ($res->effectiveUri() ?? '');
                $shortcode = $this->extractShortcode($effectiveUrl);
            } catch (\Throwable) {
                // ignore redirect lookup errors
            }
        }

        if (!$shortcode) {
            return [
                'ok' => false,
                'status' => 400,
                'error' => 'Tidak dapat menemukan kode postingan Instagram. Pastikan tautan mengarah ke Post, Reel, atau Foto publik.',
            ];
        }

        $sessionId = trim((string) env('IG_SESSION_ID', ''));
        $isReelUrl = str_contains(strtolower($targetUrl), '/reel/')
            || str_contains(strtolower($targetUrl), '/reels/')
            || str_contains(strtolower($targetUrl), '/tv/');

        $post = $sessionId !== ''
            ? ($this->tryMediaInfoWithSession($shortcode, $sessionId) ?? $this->tryGraphql($shortcode, $sessionId))
            : $this->tryGraphql($shortcode, null);

        $hasVideo = $post !== null && collect($post['items'])->contains(fn ($i) => ($i['type'] ?? '') === 'video');
        $needsVideoFallback = $post === null || (($isReelUrl || ($post['stats']['views'] ?? 0) > 0) && !$hasVideo);

        if ($needsVideoFallback) {
            $fallback = $this->tryEmbed($shortcode) ?? $this->tryOpenGraph($shortcode);
            if ($post !== null && $fallback !== null) {
                $fbHasVideo = collect($fallback['items'])->contains(fn ($i) => ($i['type'] ?? '') === 'video');
                if ($fbHasVideo) {
                    $post['items'] = $fallback['items'];
                    $post['media_type'] = $fallback['media_type'];
                }
            } elseif ($post === null) {
                $post = $fallback;
            }
        }

        if (!$post) {
            return [
                'ok' => false,
                'status' => 404,
                'error' => 'Media tidak ditemukan, akun bersifat privat, atau Instagram sedang membatasi akses sementara. Coba lagi beberapa saat.',
            ];
        }

        return [
            'ok' => true,
            'status' => 200,
            'engine' => 'laravel',
            'data' => $post,
        ];
    }

    private function resolveStory(string $username, ?string $storyId): array
    {
        $sessionId = trim((string) env('IG_SESSION_ID', ''));
        if ($sessionId === '') {
            return [
                'ok' => false,
                'status' => 400,
                'error' => 'Unduh Instagram Story membutuhkan variabel IG_SESSION_ID di .env lokal atau Environment Variables Vercel. Gunakan cookie sessionid dari akun IG cadangan.',
            ];
        }

        $cookie = "sessionid={$sessionId}";
        $isHighlight = strtolower($username) === 'highlights';
        $authorUsername = $username;
        $authorFullName = $username;
        $authorAvatar = '';

        try {
            if ($isHighlight) {
                if (!$storyId) {
                    return ['ok' => false, 'status' => 400, 'error' => 'ID Highlight Instagram tidak ditemukan di tautan.'];
                }
                $reelId = "highlight:{$storyId}";
                $authorUsername = 'instagram';
                $authorFullName = 'Instagram Highlight';
            } else {
                $profResp = Http::timeout(15)
                    ->withHeaders([
                        'User-Agent' => self::USER_AGENT,
                        'Accept' => '*/*',
                        'X-IG-App-ID' => self::IG_APP_ID,
                        'Cookie' => $cookie,
                        'Referer' => "https://www.instagram.com/{$username}/",
                    ])
                    ->get("https://www.instagram.com/api/v1/users/web_profile_info/?username={$username}");

                if (in_array($profResp->status(), [401, 403], true)) {
                    return ['ok' => false, 'status' => 401, 'error' => 'Sesi IG_SESSION_ID tidak valid atau sudah kedaluwarsa. Perbarui cookie sessionid kamu.'];
                }

                $user = $profResp->json('data.user');
                if (!is_array($user) || empty($user['id'])) {
                    return ['ok' => false, 'status' => 404, 'error' => "Akun @{$username} tidak ditemukan atau bersifat privat."];
                }

                $reelId = (string) $user['id'];
                $authorUsername = (string) ($user['username'] ?? $username);
                $authorFullName = trim((string) ($user['full_name'] ?? '')) ?: $authorUsername;
                $authorAvatar = $this->unescape((string) ($user['profile_pic_url'] ?? ''));
            }

            $reelsResp = Http::timeout(15)
                ->withHeaders([
                    'User-Agent' => self::USER_AGENT,
                    'Accept' => '*/*',
                    'X-IG-App-ID' => self::IG_APP_ID,
                    'Cookie' => $cookie,
                    'Referer' => 'https://www.instagram.com/',
                ])
                ->get("https://www.instagram.com/api/v1/feed/reels_media/?reel_ids={$reelId}");

            if (in_array($reelsResp->status(), [401, 403], true)) {
                return ['ok' => false, 'status' => 401, 'error' => 'Sesi IG_SESSION_ID ditolak atau sudah kedaluwarsa. Perbarui cookie sessionid kamu.'];
            }

            $json = $reelsResp->json();
            $reel = $json['reels_media'][0] ?? $json['reels'][$reelId] ?? null;
            if (!is_array($reel) || empty($reel['items'])) {
                return ['ok' => false, 'status' => 404, 'error' => 'Story tidak ditemukan, sudah kedaluwarsa (>24 jam), atau akun bersifat privat.'];
            }

            if ($isHighlight && is_array($reel['user'] ?? null)) {
                $authorUsername = (string) ($reel['user']['username'] ?? $authorUsername);
                $authorFullName = trim((string) ($reel['user']['full_name'] ?? '')) ?: $authorUsername;
                $authorAvatar = $this->unescape((string) ($reel['user']['profile_pic_url'] ?? ''));
            }

            $rawItems = $reel['items'];
            $items = [];

            if (!$isHighlight && $storyId !== null) {
                foreach ($rawItems as $item) {
                    $pk = (string) ($item['pk'] ?? '');
                    $fullId = (string) ($item['id'] ?? '');
                    if ($pk === $storyId || str_starts_with($fullId, "{$storyId}_")) {
                        $parsed = $this->parseStoryItem($item);
                        if ($parsed) {
                            $items[] = $parsed;
                            break;
                        }
                    }
                }
            }

            if (empty($items)) {
                foreach ($rawItems as $item) {
                    $parsed = $this->parseStoryItem($item);
                    if ($parsed) {
                        $items[] = $parsed;
                    }
                }
            }

            if (empty($items)) {
                return ['ok' => false, 'status' => 404, 'error' => 'Media Story tidak ditemukan atau sudah kedaluwarsa.'];
            }

            return [
                'ok' => true,
                'status' => 200,
                'engine' => 'laravel',
                'data' => [
                    'shortcode' => $storyId ?? $authorUsername,
                    'media_type' => count($items) > 1 ? 'carousel' : $items[0]['type'],
                    'caption' => ($isHighlight ? 'Instagram Highlight' : 'Instagram Story') . " (@{$authorUsername})",
                    'thumbnail' => $items[0]['thumbnail'],
                    'author' => [
                        'username' => $authorUsername,
                        'full_name' => $authorFullName,
                        'avatar' => $authorAvatar,
                    ],
                    'stats' => ['likes' => 0, 'comments' => 0, 'views' => 0],
                    'items' => $items,
                ],
            ];
        } catch (\Throwable) {
            return ['ok' => false, 'status' => 502, 'error' => 'Gagal menghubungi server Instagram untuk Story.'];
        }
    }

    private function parseStoryItem(array $item): ?array
    {
        $thumb = $this->unescape((string) ($item['image_versions2']['candidates'][0]['url'] ?? ''));
        $video = $item['video_versions'][0] ?? null;
        if (is_array($video) && !empty($video['url'])) {
            return [
                'type' => 'video',
                'url' => $this->unescape((string) $video['url']),
                'thumbnail' => $thumb,
                'width' => (int) ($video['width'] ?? 0),
                'height' => (int) ($video['height'] ?? 0),
            ];
        }

        if ($thumb !== '') {
            return [
                'type' => 'photo',
                'url' => $thumb,
                'thumbnail' => $thumb,
                'width' => (int) ($item['image_versions2']['candidates'][0]['width'] ?? 0),
                'height' => (int) ($item['image_versions2']['candidates'][0]['height'] ?? 0),
            ];
        }

        return null;
    }

    private function shortcodeToMediaId(string $shortcode): ?string
    {
        $alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
        $id = '0';
        $len = strlen($shortcode);
        for ($i = 0; $i < $len; $i++) {
            $pos = strpos($alphabet, $shortcode[$i]);
            if ($pos === false) {
                return null;
            }
            $carry = $pos;
            $digits = str_split(strrev($id));
            $out = '';
            foreach ($digits as $d) {
                $val = ((int) $d) * 64 + $carry;
                $out .= (string) ($val % 10);
                $carry = intdiv($val, 10);
            }
            while ($carry > 0) {
                $out .= (string) ($carry % 10);
                $carry = intdiv($carry, 10);
            }
            $id = ltrim(strrev($out), '0') ?: '0';
        }
        return $id === '0' ? null : $id;
    }

    private function tryMediaInfoWithSession(string $shortcode, string $sessionId): ?array
    {
        $mediaId = $this->shortcodeToMediaId($shortcode);
        if (!$mediaId) {
            return null;
        }

        try {
            $resp = Http::timeout(15)
                ->withHeaders([
                    'User-Agent' => self::USER_AGENT,
                    'Accept' => '*/*',
                    'X-IG-App-ID' => self::IG_APP_ID,
                    'Cookie' => "sessionid={$sessionId}",
                    'Referer' => "https://www.instagram.com/p/{$shortcode}/",
                ])
                ->get("https://www.instagram.com/api/v1/media/{$mediaId}/info/");

            if (!$resp->successful()) {
                return null;
            }

            $item = $resp->json('items.0');
            if (!is_array($item)) {
                return null;
            }

            $items = [];
            if (is_array($item['carousel_media'] ?? null)) {
                foreach ($item['carousel_media'] as $slide) {
                    $parsed = $this->parseStoryItem($slide);
                    if ($parsed) {
                        $items[] = $parsed;
                    }
                }
            }
            if (empty($items)) {
                $parsed = $this->parseStoryItem($item);
                if ($parsed) {
                    $items[] = $parsed;
                }
            }
            if (empty($items)) {
                return null;
            }

            $username = (string) ($item['user']['username'] ?? 'instagram');
            $fullName = trim((string) ($item['user']['full_name'] ?? '')) ?: $username;

            return [
                'shortcode' => $shortcode,
                'media_type' => count($items) > 1 ? 'carousel' : $items[0]['type'],
                'caption' => trim((string) ($item['caption']['text'] ?? '')),
                'thumbnail' => $items[0]['thumbnail'],
                'author' => [
                    'username' => $username,
                    'full_name' => $fullName,
                    'avatar' => $this->unescape((string) ($item['user']['profile_pic_url'] ?? '')),
                ],
                'stats' => [
                    'likes' => (int) ($item['like_count'] ?? 0),
                    'comments' => (int) ($item['comment_count'] ?? 0),
                    'views' => (int) ($item['play_count'] ?? $item['view_count'] ?? 0),
                ],
                'items' => $items,
            ];
        } catch (\Throwable) {
            return null;
        }
    }

    private function tryGraphql(string $shortcode, ?string $sessionId = null): ?array
    {
        $variables = json_encode([
            'shortcode' => $shortcode,
            'fetch_tagged_user_count' => null,
            'hoisted_comment_id' => null,
            'hoisted_reply_id' => null,
        ]);

        foreach (self::GRAPHQL_DOC_IDS as $docId) {
            try {
                $headers = [
                    'User-Agent' => self::USER_AGENT,
                    'Accept' => '*/*',
                    'Accept-Language' => 'en-US,en;q=0.9',
                    'Origin' => 'https://www.instagram.com',
                    'Referer' => "https://www.instagram.com/p/{$shortcode}/",
                    'Sec-Fetch-Dest' => 'empty',
                    'Sec-Fetch-Mode' => 'cors',
                    'Sec-Fetch-Site' => 'same-origin',
                    'X-IG-App-ID' => self::IG_APP_ID,
                    'X-FB-LSD' => 'AVqbxe3J_YA',
                    'X-ASBD-ID' => '129477',
                ];
                if ($sessionId !== null && $sessionId !== '') {
                    $headers['Cookie'] = "sessionid={$sessionId}";
                }

                $resp = Http::asForm()
                    ->timeout(15)
                    ->withHeaders($headers)
                    ->post('https://www.instagram.com/graphql/query', [
                        'av' => '0',
                        '__d' => 'www',
                        '__user' => '0',
                        '__a' => '1',
                        '__req' => '3',
                        'lsd' => 'AVqbxe3J_YA',
                        'fb_api_caller_class' => 'RelayModern',
                        'fb_api_req_friendly_name' => 'PolarisPostActionLoadPostQueryQuery',
                        'variables' => $variables,
                        'server_timestamps' => 'true',
                        'doc_id' => $docId,
                    ]);

                if (!$resp->successful()) {
                    continue;
                }

                $json = $resp->json();
                $media = $json['data']['xdt_shortcode_media'] ?? $json['data']['shortcode_media'] ?? null;
                if (is_array($media)) {
                    $parsed = $this->parseShortcodeMedia($shortcode, $media);
                    if ($parsed) {
                        return $parsed;
                    }
                }
            } catch (\Throwable) {
                continue;
            }
        }

        return null;
    }

    private function tryEmbed(string $shortcode): ?array
    {
        try {
            $resp = Http::timeout(15)
                ->withHeaders([
                    'User-Agent' => self::USER_AGENT,
                    'Accept' => 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8',
                    'Accept-Language' => 'en-US,en;q=0.9',
                ])
                ->get("https://www.instagram.com/p/{$shortcode}/embed/captioned/");

            if (!$resp->successful()) {
                return null;
            }

            $html = $resp->body();

            foreach (['"shortcode_media":', '\"shortcode_media\":'] as $marker) {
                $pos = strpos($html, $marker);
                if ($pos !== false) {
                    $after = substr($html, $pos + strlen($marker));
                    $candidate = str_starts_with($marker, '\\')
                        ? str_replace(['\"', '\\\\'], ['"', '\\'], $after)
                        : $after;

                    $bracePos = strpos($candidate, '{');
                    if ($bracePos !== false) {
                        $slice = $this->extractBalancedJson($candidate, $bracePos);
                        if ($slice !== null) {
                            $media = json_decode($slice, true);
                            if (is_array($media)) {
                                $parsed = $this->parseShortcodeMedia($shortcode, $media);
                                if ($parsed) {
                                    return $parsed;
                                }
                            }
                        }
                    }
                }
            }

            $username = 'instagram';
            if (preg_match('/class="UsernameText"[^>]*>([^<]+)</', $html, $m)) {
                $username = trim($m[1]);
            }

            $thumb = '';
            if (preg_match('/class="EmbeddedMediaImage"[^>]*src="(https:[^"]+)"/', $html, $m)) {
                $thumb = $this->unescape($m[1]);
            }

            if (preg_match('/\\\\?"(?:video_url|playable_url)\\\\?"\s*:\s*\\\\?"(https:[^"\\\\]*(?:\\\\.[^"\\\\]*)*)\\\\?"/', $html, $m)) {
                $videoUrl = $this->unescape($m[1]);
                return [
                    'shortcode' => $shortcode,
                    'media_type' => 'video',
                    'caption' => '',
                    'thumbnail' => $thumb,
                    'author' => ['username' => $username, 'full_name' => $username, 'avatar' => ''],
                    'stats' => ['likes' => 0, 'comments' => 0, 'views' => 0],
                    'items' => [[
                        'type' => 'video',
                        'url' => $videoUrl,
                        'thumbnail' => $thumb,
                        'width' => 0,
                        'height' => 0,
                    ]],
                ];
            }

            if ($thumb !== '') {
                return [
                    'shortcode' => $shortcode,
                    'media_type' => 'photo',
                    'caption' => '',
                    'thumbnail' => $thumb,
                    'author' => ['username' => $username, 'full_name' => $username, 'avatar' => ''],
                    'stats' => ['likes' => 0, 'comments' => 0, 'views' => 0],
                    'items' => [[
                        'type' => 'photo',
                        'url' => $thumb,
                        'thumbnail' => $thumb,
                        'width' => 0,
                        'height' => 0,
                    ]],
                ];
            }
        } catch (\Throwable) {
            return null;
        }

        return null;
    }

    private function tryOpenGraph(string $shortcode): ?array
    {
        try {
            $resp = Http::timeout(15)
                ->withHeaders([
                    'User-Agent' => self::USER_AGENT,
                    'Accept' => 'text/html,application/xhtml+xml',
                ])
                ->get("https://www.instagram.com/p/{$shortcode}/");

            if (!$resp->successful()) {
                return null;
            }

            $html = $resp->body();
            $ogVideo = preg_match('/<meta[^>]+property="og:video"[^>]+content="([^"]+)"/', $html, $mv) ? $this->unescape($mv[1]) : null;
            $ogImage = preg_match('/<meta[^>]+property="og:image"[^>]+content="([^"]+)"/', $html, $mi) ? $this->unescape($mi[1]) : null;
            $ogDesc = preg_match('/<meta[^>]+property="og:description"[^>]+content="([^"]+)"/', $html, $md) ? $this->unescape($md[1]) : '';

            if ($ogVideo) {
                return [
                    'shortcode' => $shortcode,
                    'media_type' => 'video',
                    'caption' => $ogDesc,
                    'thumbnail' => $ogImage ?? '',
                    'author' => ['username' => 'instagram', 'full_name' => 'Instagram', 'avatar' => ''],
                    'stats' => ['likes' => 0, 'comments' => 0, 'views' => 0],
                    'items' => [[
                        'type' => 'video',
                        'url' => $ogVideo,
                        'thumbnail' => $ogImage ?? '',
                        'width' => 0,
                        'height' => 0,
                    ]],
                ];
            }

            if ($ogImage && !str_contains($ogImage, 'static.cdninstagram.com')) {
                return [
                    'shortcode' => $shortcode,
                    'media_type' => 'photo',
                    'caption' => $ogDesc,
                    'thumbnail' => $ogImage,
                    'author' => ['username' => 'instagram', 'full_name' => 'Instagram', 'avatar' => ''],
                    'stats' => ['likes' => 0, 'comments' => 0, 'views' => 0],
                    'items' => [[
                        'type' => 'photo',
                        'url' => $ogImage,
                        'thumbnail' => $ogImage,
                        'width' => 0,
                        'height' => 0,
                    ]],
                ];
            }
        } catch (\Throwable) {
            return null;
        }

        return null;
    }

    private function parseShortcodeMedia(string $shortcode, array $media): ?array
    {
        $items = [];

        $edges = $media['edge_sidecar_to_children']['edges'] ?? null;
        if (is_array($edges)) {
            foreach ($edges as $edge) {
                $node = $edge['node'] ?? null;
                if (!is_array($node)) {
                    continue;
                }
                $isVideo = (bool) ($node['is_video'] ?? false);
                $displayUrl = $this->unescape((string) ($node['display_url'] ?? ''));
                $videoUrl = $this->unescape((string) (($node['video_url'] ?? '') ?: ($node['video_versions'][0]['url'] ?? '')));
                $width = (int) ($node['dimensions']['width'] ?? 0);
                $height = (int) ($node['dimensions']['height'] ?? 0);

                if ($isVideo && $videoUrl !== '') {
                    $items[] = [
                        'type' => 'video',
                        'url' => $videoUrl,
                        'thumbnail' => $displayUrl,
                        'width' => $width,
                        'height' => $height,
                    ];
                } elseif ($displayUrl !== '') {
                    $items[] = [
                        'type' => 'photo',
                        'url' => $displayUrl,
                        'thumbnail' => $displayUrl,
                        'width' => $width,
                        'height' => $height,
                    ];
                }
            }
        }

        if (empty($items)) {
            $isVideo = (bool) ($media['is_video'] ?? false);
            $displayUrl = $this->unescape((string) ($media['display_url'] ?? $media['thumbnail_src'] ?? ''));
            $videoUrl = $this->unescape((string) (($media['video_url'] ?? '') ?: ($media['video_versions'][0]['url'] ?? '')));
            $width = (int) ($media['dimensions']['width'] ?? 0);
            $height = (int) ($media['dimensions']['height'] ?? 0);

            if ($isVideo && $videoUrl !== '') {
                $items[] = [
                    'type' => 'video',
                    'url' => $videoUrl,
                    'thumbnail' => $displayUrl,
                    'width' => $width,
                    'height' => $height,
                ];
            } elseif ($displayUrl !== '') {
                $items[] = [
                    'type' => 'photo',
                    'url' => $displayUrl,
                    'thumbnail' => $displayUrl,
                    'width' => $width,
                    'height' => $height,
                ];
            }
        }

        if (empty($items)) {
            return null;
        }

        $username = (string) ($media['owner']['username'] ?? 'instagram');
        $fullName = (string) ($media['owner']['full_name'] ?? '');

        return [
            'shortcode' => $shortcode,
            'media_type' => count($items) > 1 ? 'carousel' : $items[0]['type'],
            'caption' => trim((string) ($media['edge_media_to_caption']['edges'][0]['node']['text'] ?? '')),
            'thumbnail' => $this->unescape((string) ($media['display_url'] ?? $media['thumbnail_src'] ?? $items[0]['thumbnail'])),
            'author' => [
                'username' => $username,
                'full_name' => $fullName !== '' ? $fullName : $username,
                'avatar' => $this->unescape((string) ($media['owner']['profile_pic_url'] ?? '')),
            ],
            'stats' => [
                'likes' => (int) ($media['edge_media_preview_like']['count'] ?? $media['edge_liked_by']['count'] ?? 0),
                'comments' => (int) ($media['edge_media_to_parent_comment']['count'] ?? $media['edge_media_to_comment']['count'] ?? $media['edge_media_preview_comment']['count'] ?? 0),
                'views' => (int) ($media['video_play_count'] ?? $media['video_view_count'] ?? 0),
            ],
            'items' => $items,
        ];
    }

    private function extractBalancedJson(string $text, int $startIdx): ?string
    {
        $len = strlen($text);
        if ($startIdx >= $len || $text[$startIdx] !== '{') {
            return null;
        }

        $depth = 0;
        $inString = false;
        $escaped = false;

        for ($i = $startIdx; $i < $len; $i++) {
            $ch = $text[$i];
            if ($inString) {
                if ($escaped) {
                    $escaped = false;
                } elseif ($ch === '\\') {
                    $escaped = true;
                } elseif ($ch === '"') {
                    $inString = false;
                }
                continue;
            }

            if ($ch === '"') {
                $inString = true;
            } elseif ($ch === '{') {
                $depth++;
            } elseif ($ch === '}') {
                $depth--;
                if ($depth === 0) {
                    return substr($text, $startIdx, $i - $startIdx + 1);
                }
            }
        }

        return null;
    }

    private function unescape(string $value): string
    {
        $decoded = html_entity_decode($value, ENT_QUOTES | ENT_HTML5, 'UTF-8');
        for ($i = 0; $i < 3; $i++) {
            $next = str_replace(['\\\\u0026', '\\u0026', '\\\\/', '\\/'], ['&', '&', '/', '/'], $decoded);
            if ($next === $decoded) {
                break;
            }
            $decoded = $next;
        }
        return $decoded;
    }
}
