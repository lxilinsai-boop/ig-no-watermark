use std::time::Duration;
use url::{form_urlencoded, Url};
use vercel_runtime::{run, service_fn, Error, Request, Response, ResponseBody};

const MAX_PROXY_BYTES: usize = 4_200_000;

const ALLOWED_HOST_SUFFIXES: &[&str] = &[
    "cdninstagram.com",
    "fbcdn.net",
    "instagram.com",
    "instagr.am",
    "akamaihd.net",
];

fn is_allowed_media_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    ALLOWED_HOST_SUFFIXES
        .iter()
        .any(|suffix| lower == *suffix || lower.ends_with(&format!(".{}", suffix)))
}

fn sanitize_filename(raw: &str, default_ext: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();

    let trimmed = cleaned.trim_matches(|c| c == '_' || c == '.');
    if trimmed.is_empty() {
        format!("grama-ig.{}", default_ext)
    } else if trimmed.ends_with(&format!(".{}", default_ext)) {
        trimmed.to_string()
    } else {
        format!("{}.{}", trimmed, default_ext)
    }
}

fn text_error(status: u16, msg: &str) -> Result<Response<ResponseBody>, Error> {
    Ok(Response::builder()
        .status(status)
        .header("content-type", "text/plain; charset=utf-8")
        .body(ResponseBody::from(msg.to_string()))?)
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    run(service_fn(handler)).await
}

async fn handler(req: Request) -> Result<Response<ResponseBody>, Error> {
    if req.method().as_str() == "OPTIONS" {
        return Ok(Response::builder()
            .status(204)
            .body(ResponseBody::from(""))?);
    }

    let query = req.uri().query().unwrap_or("");
    let mut media_url = String::new();
    let mut filename = String::new();
    let mut kind = String::from("video");
    let mut mode = String::from("download");

    for (k, v) in form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "url" => {
                let mut u = v.trim().to_string();
                for _ in 0..3 {
                    let next = u
                        .replace("\\\\u0026", "&")
                        .replace("\\u0026", "&")
                        .replace("\\\\/", "/")
                        .replace("\\/", "/")
                        .replace("&amp;", "&");
                    if next == u {
                        break;
                    }
                    u = next;
                }
                media_url = u;
            }
            "filename" => filename = v.trim().to_string(),
            "type" => kind = v.trim().to_ascii_lowercase(),
            "mode" => mode = v.trim().to_ascii_lowercase(),
            _ => {}
        }
    }

    if media_url.is_empty() {
        return text_error(400, "Parameter url wajib diisi.");
    }

    if !is_allowed_media_url(&media_url) {
        return text_error(403, "Domain media tidak diizinkan.");
    }

    let (default_ext, default_mime) = match kind.as_str() {
        "photo" | "image" => ("jpg", "image/jpeg"),
        _ => ("mp4", "video/mp4"),
    };
    let safe_name = sanitize_filename(&filename, default_ext);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .build()?;

    let upstream = match client
        .get(&media_url)
        .header("Referer", "https://www.instagram.com/")
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return text_error(502, "Gagal mengambil file media dari CDN Instagram."),
    };

    if !upstream.status().is_success() {
        if mode != "preview" {
            return Ok(Response::builder()
                .status(302)
                .header("location", media_url)
                .header("cache-control", "no-store")
                .body(ResponseBody::from(""))?);
        }
        return text_error(502, "File media tidak tersedia atau tautan CDN kedaluwarsa.");
    }

    // Jika file melebihi batas payload fungsi serverless Vercel (~4.5 MB),
    // arahkan langsung ke CDN agar video HD tetap bisa diunduh.
    if let Some(len) = upstream.content_length() {
        if len as usize > MAX_PROXY_BYTES {
            return Ok(Response::builder()
                .status(302)
                .header("location", media_url)
                .header("cache-control", "no-store")
                .body(ResponseBody::from(""))?);
        }
    }

    let content_type = upstream
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or(default_mime)
        .to_string();

    let bytes = match upstream.bytes().await {
        Ok(b) => b,
        Err(_) => return text_error(502, "Gagal membaca stream media."),
    };

    if bytes.len() > MAX_PROXY_BYTES {
        return Ok(Response::builder()
            .status(302)
            .header("location", media_url)
            .header("cache-control", "no-store")
            .body(ResponseBody::from(""))?);
    }

    let is_preview = mode == "preview";
    let disposition = if is_preview {
        format!("inline; filename=\"{}\"", safe_name)
    } else {
        format!("attachment; filename=\"{}\"", safe_name)
    };
    let cache_control = if is_preview {
        "public, max-age=1800"
    } else {
        "private, max-age=300"
    };

    Ok(Response::builder()
        .status(200)
        .header("content-type", content_type)
        .header("content-disposition", disposition)
        .header("access-control-allow-origin", "*")
        .header("access-control-expose-headers", "content-disposition")
        .header("cross-origin-resource-policy", "cross-origin")
        .header("cache-control", cache_control)
        .body(ResponseBody::from(bytes.to_vec()))?)
}
