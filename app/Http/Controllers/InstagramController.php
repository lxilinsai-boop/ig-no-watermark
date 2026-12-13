<?php

namespace App\Http\Controllers;

use App\Services\InstagramResolver;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;

class InstagramController extends Controller
{
    public function __construct(private readonly InstagramResolver $resolver)
    {
    }

    public function index()
    {
        return view('home');
    }

    public function resolve(Request $request)
    {
        $url = trim((string) $request->query('url', ''));

        if ($url === '') {
            return response()->json([
                'ok' => false,
                'error' => 'Masukkan tautan Reels, Video, atau Foto Instagram terlebih dahulu.',
            ], 400);
        }

        if (!$this->resolver->isValidInstagramUrl($url)) {
            return response()->json([
                'ok' => false,
                'error' => 'Tautan tidak valid. Gunakan tautan resmi dari Instagram (instagram.com/p/..., /reel/..., atau instagr.am).',
            ], 400);
        }

        $result = $this->resolver->resolve($url);
        $status = $result['status'] ?? 200;
        unset($result['status']);

        return response()->json($result, $status)
            ->header('Cache-Control', 'no-store');
    }

    public function download(Request $request)
    {
        $mediaUrl = trim((string) $request->query('url', ''));
        for ($i = 0; $i < 3; $i++) {
            $next = str_replace(['\\\\u0026', '\\u0026', '\\\\/', '\\/', '&amp;'], ['&', '&', '/', '/', '&'], $mediaUrl);
            if ($next === $mediaUrl) {
                break;
            }
            $mediaUrl = $next;
        }
        $filename = trim((string) $request->query('filename', ''));
        $kind = strtolower(trim((string) $request->query('type', 'video')));
        $mode = strtolower(trim((string) $request->query('mode', 'download')));

        if ($mediaUrl === '') {
            return response('Parameter url wajib diisi.', 400);
        }

        if (!$this->resolver->isAllowedMediaUrl($mediaUrl)) {
            return response('Domain media tidak diizinkan.', 403);
        }

        $isPhoto = in_array($kind, ['photo', 'image'], true);
        $ext = $isPhoto ? 'jpg' : 'mp4';
        $defaultMime = $isPhoto ? 'image/jpeg' : 'video/mp4';

        $clean = preg_replace('/[^A-Za-z0-9\-_.]/', '_', $filename) ?? '';
        $clean = trim(substr($clean, 0, 80), '_.');
        if ($clean === '') {
            $safeName = "grama-ig.{$ext}";
        } elseif (str_ends_with(strtolower($clean), ".{$ext}")) {
            $safeName = $clean;
        } else {
            $safeName = "{$clean}.{$ext}";
        }

        try {
            $upstream = Http::timeout(25)
                ->withHeaders([
                    'User-Agent' => 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36',
                    'Referer' => 'https://www.instagram.com/',
                ])
                ->get($mediaUrl);

            if (!$upstream->successful()) {
                if ($mode !== 'preview') {
                    return redirect()->away($mediaUrl);
                }
                return response('File media tidak tersedia atau tautan CDN kedaluwarsa.', 502);
            }

            $body = $upstream->body();
            $contentType = $upstream->header('Content-Type') ?: $defaultMime;
            $isPreview = $mode === 'preview';

            return response($body, 200, [
                'Content-Type' => $contentType,
                'Content-Disposition' => ($isPreview ? 'inline' : 'attachment') . '; filename="' . $safeName . '"',
                'Cross-Origin-Resource-Policy' => 'cross-origin',
                'Cache-Control' => $isPreview ? 'public, max-age=1800' : 'private, max-age=300',
            ]);
        } catch (\Throwable) {
            return response('Gagal mengambil file media dari CDN Instagram.', 502);
        }
    }
}
