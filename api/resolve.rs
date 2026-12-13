use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;
use url::{form_urlencoded, Url};
use vercel_runtime::{run, service_fn, Error, Request, Response, ResponseBody};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const IG_APP_ID: &str = "936619743392459";
const GRAPHQL_DOC_IDS: &[&str] = &["8845758582119845", "10015901848480474"];

#[derive(Serialize)]
struct ApiResponse {
    ok: bool,
    engine: &'static str,
    data: ResolvedPost,
}

#[derive(Serialize)]
struct ErrorResponse {
    ok: bool,
    error: String,
}

#[derive(Serialize)]
struct ResolvedPost {
    shortcode: String,
    media_type: String,
    caption: String,
    thumbnail: String,
    author: AuthorOut,
    stats: StatsOut,
    items: Vec<MediaItemOut>,
}

#[derive(Serialize)]
struct AuthorOut {
    username: String,
    full_name: String,
    avatar: String,
}

#[derive(Serialize)]
struct StatsOut {
    likes: u64,
    comments: u64,
    views: u64,
}

#[derive(Serialize)]
struct MediaItemOut {
    #[serde(rename = "type")]
    item_type: String,
    url: String,
    thumbnail: String,
    width: u64,
    height: u64,
}

fn json_response(status: u16, body: String) -> Result<Response<ResponseBody>, Error> {
    Ok(Response::builder()
        .status(status)
        .header("content-type", "application/json; charset=utf-8")
        .header("cache-control", "no-store")
        .body(ResponseBody::from(body))?)
}

fn error_json(status: u16, message: &str) -> Result<Response<ResponseBody>, Error> {
    let payload = serde_json::to_string(&ErrorResponse {
        ok: false,
        error: message.to_string(),
    })?;
    json_response(status, payload)
}

fn is_valid_instagram_url(input: &str) -> bool {
    let Ok(parsed) = Url::parse(input) else {
        return false;
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    lower == "instagram.com"
        || lower.ends_with(".instagram.com")
        || lower == "instagr.am"
        || lower.ends_with(".instagr.am")
}

fn extract_shortcode(input: &str) -> Option<String> {
    let parsed = Url::parse(input).ok()?;
    let segments: Vec<&str> = parsed
        .path_segments()?
        .filter(|s| !s.is_empty())
        .collect();

    for i in 0..segments.len() {
        let seg = segments[i].to_ascii_lowercase();
        if (seg == "p" || seg == "reel" || seg == "reels" || seg == "tv") && i + 1 < segments.len()
        {
            let code = segments[i + 1].trim();
            if !code.is_empty()
                && code
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Some(code.to_string());
            }
        }
    }
    None
}

fn unescape_html(input: &str) -> String {
    let mut out = input
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    for _ in 0..3 {
        let next = out
            .replace("\\\\u0026", "&")
            .replace("\\u0026", "&")
            .replace("\\\\/", "/")
            .replace("\\/", "/");
        if next == out {
            break;
        }
        out = next;
    }
    out
}

fn clean_media_url(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    unescape_html(trimmed)
}

fn parse_shortcode_media(shortcode: &str, media: &Value) -> Option<ResolvedPost> {
    let mut items: Vec<MediaItemOut> = Vec::new();

    // Check carousel / sidecar children first
    if let Some(edges) = media
        .pointer("/edge_sidecar_to_children/edges")
        .and_then(|v| v.as_array())
    {
        for edge in edges {
            if let Some(node) = edge.get("node") {
                let is_video = node
                    .get("is_video")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let display_url = clean_media_url(
                    node.get("display_url")
                        .and_then(|v| v.as_str())
                        .unwrap_or(""),
                );
                let video_url = clean_media_url(
                    node.get("video_url")
                        .and_then(|v| v.as_str())
                        .unwrap_or(""),
                );
                let width = node
                    .pointer("/dimensions/width")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let height = node
                    .pointer("/dimensions/height")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);

                if is_video && !video_url.is_empty() {
                    items.push(MediaItemOut {
                        item_type: "video".to_string(),
                        url: video_url,
                        thumbnail: display_url,
                        width,
                        height,
                    });
                } else if !display_url.is_empty() {
                    items.push(MediaItemOut {
                        item_type: "photo".to_string(),
                        url: display_url.clone(),
                        thumbnail: display_url,
                        width,
                        height,
                    });
                }
            }
        }
    }

    // Single video or photo
    if items.is_empty() {
        let is_video = media
            .get("is_video")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let display_url = clean_media_url(
            media
                .get("display_url")
                .and_then(|v| v.as_str())
                .or_else(|| media.get("thumbnail_src").and_then(|v| v.as_str()))
                .unwrap_or(""),
        );
        let video_url = clean_media_url(
            media
                .get("video_url")
                .and_then(|v| v.as_str())
                .unwrap_or(""),
        );
        let width = media
            .pointer("/dimensions/width")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let height = media
            .pointer("/dimensions/height")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        if is_video && !video_url.is_empty() {
            items.push(MediaItemOut {
                item_type: "video".to_string(),
                url: video_url,
                thumbnail: display_url,
                width,
                height,
            });
        } else if !display_url.is_empty() {
            items.push(MediaItemOut {
                item_type: "photo".to_string(),
                url: display_url.clone(),
                thumbnail: display_url,
                width,
                height,
            });
        }
    }

    if items.is_empty() {
        return None;
    }

    let media_type = if items.len() > 1 {
        "carousel".to_string()
    } else {
        items[0].item_type.clone()
    };

    let thumbnail = media
        .get("display_url")
        .and_then(|v| v.as_str())
        .or_else(|| media.get("thumbnail_src").and_then(|v| v.as_str()))
        .map(clean_media_url)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| items[0].thumbnail.clone());

    let caption = media
        .pointer("/edge_media_to_caption/edges/0/node/text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let username = media
        .pointer("/owner/username")
        .and_then(|v| v.as_str())
        .unwrap_or("instagram")
        .to_string();

    let full_name = media
        .pointer("/owner/full_name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&username)
        .to_string();

    let avatar = clean_media_url(
        media
            .pointer("/owner/profile_pic_url")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );

    let likes = media
        .pointer("/edge_media_preview_like/count")
        .or_else(|| media.pointer("/edge_liked_by/count"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let comments = media
        .pointer("/edge_media_to_parent_comment/count")
        .or_else(|| media.pointer("/edge_media_to_comment/count"))
        .or_else(|| media.pointer("/edge_media_preview_comment/count"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let views = media
        .get("video_play_count")
        .or_else(|| media.get("video_view_count"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    Some(ResolvedPost {
        shortcode: shortcode.to_string(),
        media_type,
        caption,
        thumbnail,
        author: AuthorOut {
            username,
            full_name,
            avatar,
        },
        stats: StatsOut {
            likes,
            comments,
            views,
        },
        items,
    })
}

async fn try_graphql(client: &reqwest::Client, shortcode: &str) -> Option<ResolvedPost> {
    let variables = serde_json::json!({
        "shortcode": shortcode,
        "fetch_tagged_user_count": Value::Null,
        "hoisted_comment_id": Value::Null,
        "hoisted_reply_id": Value::Null
    })
    .to_string();

    for doc_id in GRAPHQL_DOC_IDS {
        let resp = client
            .post("https://www.instagram.com/graphql/query")
            .header("Accept", "*/*")
            .header("Accept-Language", "en-US,en;q=0.9")
            .header("Origin", "https://www.instagram.com")
            .header("Referer", format!("https://www.instagram.com/p/{}/", shortcode))
            .header("Sec-Fetch-Dest", "empty")
            .header("Sec-Fetch-Mode", "cors")
            .header("Sec-Fetch-Site", "same-origin")
            .header("X-IG-App-ID", IG_APP_ID)
            .header("X-FB-LSD", "AVqbxe3J_YA")
            .header("X-ASBD-ID", "129477")
            .form(&[
                ("av", "0"),
                ("__d", "www"),
                ("__user", "0"),
                ("__a", "1"),
                ("__req", "3"),
                ("lsd", "AVqbxe3J_YA"),
                ("fb_api_caller_class", "RelayModern"),
                ("fb_api_req_friendly_name", "PolarisPostActionLoadPostQueryQuery"),
                ("variables", variables.as_str()),
                ("server_timestamps", "true"),
                ("doc_id", *doc_id),
            ])
            .send()
            .await
            .ok()?;

        if !resp.status().is_success() {
            continue;
        }

        if let Ok(json) = resp.json::<Value>().await {
            if let Some(media) = json
                .pointer("/data/xdt_shortcode_media")
                .or_else(|| json.pointer("/data/shortcode_media"))
            {
                if !media.is_null() {
                    if let Some(post) = parse_shortcode_media(shortcode, media) {
                        return Some(post);
                    }
                }
            }
        }
    }

    None
}

fn extract_balanced_json(text: &str, start_idx: usize) -> Option<&str> {
    let bytes = text.as_bytes();
    if start_idx >= bytes.len() || bytes[start_idx] != b'{' {
        return None;
    }

    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;

    for (offset, &b) in bytes[start_idx..].iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }

        match b {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start_idx..=start_idx + offset]);
                }
            }
            _ => {}
        }
    }

    None
}

async fn try_embed(client: &reqwest::Client, shortcode: &str) -> Option<ResolvedPost> {
    let embed_url = format!("https://www.instagram.com/p/{}/embed/captioned/", shortcode);
    let resp = client
        .get(&embed_url)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Sec-Fetch-Dest", "document")
        .header("Sec-Fetch-Mode", "navigate")
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let html = resp.text().await.ok()?;

    // 1. Try parsing "shortcode_media": { ... } from embedded script payloads
    for marker in &["\"shortcode_media\":", "\\\"shortcode_media\\\":"] {
        if let Some(pos) = html.find(marker) {
            let after = &html[pos + marker.len()..];
            let candidate = if marker.starts_with('\\') {
                after.replace("\\\"", "\"").replace("\\\\", "\\")
            } else {
                after.to_string()
            };
            if let Some(brace_pos) = candidate.find('{') {
                if let Some(json_slice) = extract_balanced_json(&candidate, brace_pos) {
                    if let Ok(media) = serde_json::from_str::<Value>(json_slice) {
                        if let Some(post) = parse_shortcode_media(shortcode, &media) {
                            return Some(post);
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback: extract direct video_url or EmbeddedMediaImage from embed HTML
    let video_re = Regex::new(r#""video_url"\s*:\s*"(https:[^"]+)""#).ok()?;
    let img_re = Regex::new(r#"class="EmbeddedMediaImage"[^>]*src="(https:[^"]+)""#).ok()?;
    let user_re = Regex::new(r#"class="UsernameText"[^>]*>([^<]+)<"#).ok()?;

    let username = user_re
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .unwrap_or_else(|| "instagram".to_string());

    let thumb = img_re
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| unescape_html(m.as_str()))
        .unwrap_or_default();

    if let Some(cap) = video_re.captures(&html) {
        let video_url = unescape_html(cap.get(1)?.as_str());
        return Some(ResolvedPost {
            shortcode: shortcode.to_string(),
            media_type: "video".to_string(),
            caption: String::new(),
            thumbnail: thumb.clone(),
            author: AuthorOut {
                username: username.clone(),
                full_name: username,
                avatar: String::new(),
            },
            stats: StatsOut {
                likes: 0,
                comments: 0,
                views: 0,
            },
            items: vec![MediaItemOut {
                item_type: "video".to_string(),
                url: video_url,
                thumbnail: thumb,
                width: 0,
                height: 0,
            }],
        });
    }

    if !thumb.is_empty() {
        return Some(ResolvedPost {
            shortcode: shortcode.to_string(),
            media_type: "photo".to_string(),
            caption: String::new(),
            thumbnail: thumb.clone(),
            author: AuthorOut {
                username: username.clone(),
                full_name: username,
                avatar: String::new(),
            },
            stats: StatsOut {
                likes: 0,
                comments: 0,
                views: 0,
            },
            items: vec![MediaItemOut {
                item_type: "photo".to_string(),
                url: thumb.clone(),
                thumbnail: thumb,
                width: 0,
                height: 0,
            }],
        });
    }

    None
}

async fn try_opengraph(client: &reqwest::Client, shortcode: &str) -> Option<ResolvedPost> {
    let page_url = format!("https://www.instagram.com/p/{}/", shortcode);
    let resp = client
        .get(&page_url)
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let html = resp.text().await.ok()?;

    let og_video = Regex::new(r#"<meta[^>]+property="og:video"[^>]+content="([^"]+)""#)
        .ok()?
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| unescape_html(m.as_str()));

    let og_image = Regex::new(r#"<meta[^>]+property="og:image"[^>]+content="([^"]+)""#)
        .ok()?
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| unescape_html(m.as_str()));

    let og_desc = Regex::new(r#"<meta[^>]+property="og:description"[^>]+content="([^"]+)""#)
        .ok()?
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| unescape_html(m.as_str()))
        .unwrap_or_default();

    if let Some(video_url) = og_video {
        let thumb = og_image.unwrap_or_default();
        return Some(ResolvedPost {
            shortcode: shortcode.to_string(),
            media_type: "video".to_string(),
            caption: og_desc,
            thumbnail: thumb.clone(),
            author: AuthorOut {
                username: "instagram".to_string(),
                full_name: "Instagram".to_string(),
                avatar: String::new(),
            },
            stats: StatsOut {
                likes: 0,
                comments: 0,
                views: 0,
            },
            items: vec![MediaItemOut {
                item_type: "video".to_string(),
                url: video_url,
                thumbnail: thumb,
                width: 0,
                height: 0,
            }],
        });
    }

    if let Some(image_url) = og_image {
        if !image_url.contains("static.cdninstagram.com") {
            return Some(ResolvedPost {
                shortcode: shortcode.to_string(),
                media_type: "photo".to_string(),
                caption: og_desc,
                thumbnail: image_url.clone(),
                author: AuthorOut {
                    username: "instagram".to_string(),
                    full_name: "Instagram".to_string(),
                    avatar: String::new(),
                },
                stats: StatsOut {
                    likes: 0,
                    comments: 0,
                    views: 0,
                },
                items: vec![MediaItemOut {
                    item_type: "photo".to_string(),
                    url: image_url.clone(),
                    thumbnail: image_url,
                    width: 0,
                    height: 0,
                }],
            });
        }
    }

    None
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
    let target_url = form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == "url")
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_default();

    if target_url.is_empty() {
        return error_json(400, "Masukkan tautan Reels, Video, atau Foto Instagram terlebih dahulu.");
    }

    if !is_valid_instagram_url(&target_url) {
        return error_json(
            400,
            "Tautan tidak valid. Gunakan tautan resmi dari Instagram (instagram.com/p/..., /reel/..., atau instagr.am).",
        );
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(18))
        .cookie_store(true)
        .user_agent(USER_AGENT)
        .build()?;

    // Resolve /share/... short links if shortcode is not directly in URL
    let shortcode = match extract_shortcode(&target_url) {
        Some(code) => code,
        None => {
            let redirected = client
                .get(&target_url)
                .send()
                .await
                .ok()
                .map(|r| r.url().to_string())
                .unwrap_or_default();
            match extract_shortcode(&redirected) {
                Some(code) => code,
                None => {
                    return error_json(
                        400,
                        "Tidak dapat menemukan kode postingan Instagram. Pastikan tautan mengarah ke Post, Reel, atau Foto publik.",
                    );
                }
            }
        }
    };

    let resolved = if let Some(post) = try_graphql(&client, &shortcode).await {
        Some(post)
    } else if let Some(post) = try_embed(&client, &shortcode).await {
        Some(post)
    } else {
        try_opengraph(&client, &shortcode).await
    };

    let Some(post) = resolved else {
        return error_json(
            404,
            "Media tidak ditemukan, akun bersifat privat, atau Instagram sedang membatasi akses sementara. Coba lagi beberapa saat.",
        );
    };

    let body = serde_json::to_string(&ApiResponse {
        ok: true,
        engine: "rust",
        data: post,
    })?;

    json_response(200, body)
}
