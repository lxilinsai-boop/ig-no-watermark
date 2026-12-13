<?php

// Pastikan direktori sementara (/tmp) tersedia di filesystem read-only Vercel
$tmpDirs = [
    '/tmp/views',
    '/tmp/cache',
    '/tmp/sessions',
    '/tmp/logs',
];

foreach ($tmpDirs as $dir) {
    if (!is_dir($dir)) {
        @mkdir($dir, 0755, true);
    }
}

// Teruskan request ke entrypoint publik Laravel
require __DIR__ . '/../public/index.php';
