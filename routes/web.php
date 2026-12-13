<?php

use App\Http\Controllers\InstagramController;
use Illuminate\Support\Facades\Route;

Route::get('/', [InstagramController::class, 'index'])->name('home');

// Local fallback routes (di Vercel, /api/resolve & /api/download dijalankan langsung oleh Rust Serverless Functions)
Route::get('/api/resolve', [InstagramController::class, 'resolve']);
Route::get('/api/download', [InstagramController::class, 'download']);
