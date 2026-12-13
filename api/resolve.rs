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

fn extract_story_target(input: &str) -> Option<(String, Option<String>)> {
    let parsed = Url::parse(input).ok()?;
    let segments: Vec<&str> = parsed
        .path_segments()?
        .filter(|s| !s.is_empty())
        .collect();

    for i in 0..segments.len() {
        if segments[i].eq_ignore_ascii_case("stories") && i + 1 < segments.len() {
            let username = segments[i + 1].trim();
            if username.is_empty() {
                return None;
            }
            let story_id = segments
                .get(i + 2)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                .map(|s| s.to_string());
            return Some((username.to_string(), story_id));
        }
    }
    None
}

fn parse_story_item(item: &Value) -> Option<MediaItemOut> {
    let thumb = item
        .pointer("/image_versions2/candidates/0/url")
        .and_then(|v| v.as_str())
        .map(clean_media_url)
        .unwrap_or_default();

    if let Some(video) = item.pointer("/video_versions/0") {
        if let Some(video_url) = video.get("url").and_then(|v| v.as_str()).map(clean_media_url) {
            if !video_url.is_empty() {
                let width = video.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
                let height = video.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
                return Some(MediaItemOut {
                    item_type: "video".to_string(),
                    url: video_url,
                    thumbnail: thumb,
                    width,
                    height,
                });
            }
        }
    }

    if !thumb.is_empty() {
        let width = item
            .pointer("/image_versions2/candidates/0/width")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let height = item
            .pointer("/image_versions2/candidates/0/height")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        return Some(MediaItemOut {
            item_type: "photo".to_string(),
            url: thumb.clone(),
            thumbnail: thumb,
            width,
            height,
        });
    }

    None
}

async fn resolve_story(
    client: &reqwest::Client,
    username: &str,
    story_id: Option<&str>,
    session_id: &str,
) -> Result<ResolvedPost, (u16, String)> {
    let cookie_header = format!("sessionid={}", session_id);
    let is_highlight = username.eq_ignore_ascii_case("highlights");

    let (reel_id, mut author_username, mut author_full_name, mut author_avatar) = if is_highlight {
        let Some(hid) = story_id else {
            return Err((400, "ID Highlight Instagram tidak ditemukan di tautan.".to_string()));
        };
        (
            format!("highlight:{}", hid),
            "instagram".to_string(),
            "Instagram Highlight".to_string(),
            String::new(),
        )
    } else {
        let profile_url = format!(
            "https://www.instagram.com/api/v1/users/web_profile_info/?username={}",
            username
        );
        let prof_resp = client
            .get(&profile_url)
            .header("Accept", "*/*")
            .header("X-IG-App-ID", IG_APP_ID)
            .header("Cookie", &cookie_header)
            .header("Referer", format!("https://www.instagram.com/{}/", username))
            .send()
            .await
            .map_err(|_| (502, "Gagal menghubungi server Instagram untuk profil Story.".to_string()))?;

        if prof_resp.status().as_u16() == 401 || prof_resp.status().as_u16() == 403 {
            return Err((
                401,
                "Sesi IG_SESSION_ID tidak valid atau sudah kedaluwarsa. Perbarui cookie sessionid di Environment Variables.".to_string(),
            ));
        }

        let prof_json: Value = prof_resp
            .json()
            .await
            .map_err(|_| (502, "Respon profil Instagram tidak valid. Pastikan IG_SESSION_ID masih aktif.".to_string()))?;

        let Some(user) = prof_json.pointer("/data/user") else {
            return Err((404, format!("Akun @{} tidak ditemukan atau bersifat privat.", username)));
        };

        let uid = user
            .get("id")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_default();
        if uid.is_empty() {
            return Err((404, format!("ID akun @{} tidak ditemukan.", username)));
        }

        let uname = user
            .get("username")
            .and_then(|v| v.as_str())
            .unwrap_or(username)
            .to_string();
        let fname = user
            .get("full_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&uname)
            .to_string();
        let avatar = clean_media_url(
            user.get("profile_pic_url")
                .and_then(|v| v.as_str())
                .unwrap_or(""),
        );

        (uid, uname, fname, avatar)
    };

    let reels_url = format!(
        "https://www.instagram.com/api/v1/feed/reels_media/?reel_ids={}",
        reel_id
    );
    let reels_resp = client
        .get(&reels_url)
        .header("Accept", "*/*")
        .header("X-IG-App-ID", IG_APP_ID)
        .header("Cookie", &cookie_header)
        .header("Referer", "https://www.instagram.com/")
        .send()
        .await
        .map_err(|_| (502, "Gagal mengambil data Story dari Instagram.".to_string()))?;

    if reels_resp.status().as_u16() == 401 || reels_resp.status().as_u16() == 403 {
        return Err((
            401,
            "Sesi IG_SESSION_ID ditolak atau sudah kedaluwarsa. Perbarui cookie sessionid kamu.".to_string(),
        ));
    }

    let reels_json: Value = reels_resp
        .json()
        .await
        .map_err(|_| (502, "Data Story Instagram tidak dapat dibaca.".to_string()))?;

    let reel = reels_json
        .pointer("/reels_media/0")
        .or_else(|| reels_json.get("reels").and_then(|r| r.get(&reel_id)));

    let Some(reel_obj) = reel else {
        return Err((
            404,
            "Story tidak ditemukan, sudah kedaluwarsa (>24 jam), atau akun bersifat privat.".to_string(),
        ));
    };

    if is_highlight {
        if let Some(u) = reel_obj.get("user") {
            if let Some(un) = u.get("username").and_then(|v| v.as_str()) {
                author_username = un.to_string();
            }
            if let Some(fnm) = u.get("full_name").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                author_full_name = fnm.to_string();
            }
            if let Some(av) = u.get("profile_pic_url").and_then(|v| v.as_str()) {
                author_avatar = clean_media_url(av);
            }
        }
    }

    let raw_items = reel_obj
        .get("items")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    if raw_items.is_empty() {
        return Err((404, "Tidak ada Story aktif yang tersedia untuk akun ini.".to_string()));
    }

    let mut matched_items: Vec<MediaItemOut> = Vec::new();
    if !is_highlight {
        if let Some(target_id) = story_id {
            for item in &raw_items {
                let pk = item
                    .get("pk")
                    .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_u64().map(|n| n.to_string())))
                    .unwrap_or_default();
                let full_id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
                if pk == target_id || full_id.starts_with(&format!("{}_", target_id)) {
                    if let Some(parsed_item) = parse_story_item(item) {
                        matched_items.push(parsed_item);
                        break;
                    }
                }
            }
        }
    }

    if matched_items.is_empty() {
        for item in &raw_items {
            if let Some(parsed_item) = parse_story_item(item) {
                matched_items.push(parsed_item);
            }
        }
    }

    if matched_items.is_empty() {
        return Err((404, "Media Story tidak ditemukan atau sudah kedaluwarsa.".to_string()));
    }

    let media_type = if matched_items.len() > 1 {
        "carousel".to_string()
    } else {
        matched_items[0].item_type.clone()
    };

    let thumbnail = matched_items[0].thumbnail.clone();
    let label = if is_highlight {
        format!("Instagram Highlight (@{})", author_username)
    } else {
        format!("Instagram Story (@{})", author_username)
    };

    Ok(ResolvedPost {
        shortcode: story_id.unwrap_or(&author_username).to_string(),
        media_type,
        caption: label,
        thumbnail,
        author: AuthorOut {
            username: author_username,
            full_name: author_full_name,
            avatar: author_avatar,
        },
        stats: StatsOut {
            likes: 0,
            comments: 0,
            views: 0,
        },
        items: matched_items,
    })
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
                        .filter(|s| !s.is_empty())
                        .or_else(|| node.pointer("/video_versions/0/url").and_then(|v| v.as_str()))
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
                .filter(|s| !s.is_empty())
                .or_else(|| media.pointer("/video_versions/0/url").and_then(|v| v.as_str()))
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

fn shortcode_to_media_id(shortcode: &str) -> Option<String> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut id: u128 = 0;
    for b in shortcode.bytes() {
        let pos = ALPHABET.iter().position(|&c| c == b)? as u128;
        id = id.checked_mul(64)?.checked_add(pos)?;
    }
    if id == 0 {
        None
    } else {
        Some(id.to_string())
    }
}

async fn try_media_info_with_session(
    client: &reqwest::Client,
    shortcode: &str,
    session_id: &str,
) -> Option<ResolvedPost> {
    let media_id = shortcode_to_media_id(shortcode)?;
    let url = format!("https://www.instagram.com/api/v1/media/{}/info/", media_id);
    let resp = client
        .get(&url)
        .header("Accept", "*/*")
        .header("X-IG-App-ID", IG_APP_ID)
        .header("Cookie", format!("sessionid={}", session_id))
        .header("Referer", format!("https://www.instagram.com/p/{}/", shortcode))
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let json: Value = resp.json().await.ok()?;
    let item = json.pointer("/items/0")?;

    let mut items: Vec<MediaItemOut> = Vec::new();
    if let Some(carousel) = item.get("carousel_media").and_then(|v| v.as_array()) {
        for slide in carousel {
            if let Some(parsed) = parse_story_item(slide) {
                items.push(parsed);
            }
        }
    }
    if items.is_empty() {
        if let Some(parsed) = parse_story_item(item) {
            items.push(parsed);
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

    let username = item
        .pointer("/user/username")
        .and_then(|v| v.as_str())
        .unwrap_or("instagram")
        .to_string();
    let full_name = item
        .pointer("/user/full_name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&username)
        .to_string();
    let avatar = clean_media_url(
        item.pointer("/user/profile_pic_url")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let caption = item
        .pointer("/caption/text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let likes = item.get("like_count").and_then(|v| v.as_u64()).unwrap_or(0);
    let comments = item.get("comment_count").and_then(|v| v.as_u64()).unwrap_or(0);
    let views = item
        .get("play_count")
        .or_else(|| item.get("view_count"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    Some(ResolvedPost {
        shortcode: shortcode.to_string(),
        media_type,
        caption,
        thumbnail: items[0].thumbnail.clone(),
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

async fn try_graphql(
    client: &reqwest::Client,
    shortcode: &str,
    session_id: Option<&str>,
) -> Option<ResolvedPost> {
    let variables = serde_json::json!({
        "shortcode": shortcode,
        "fetch_tagged_user_count": Value::Null,
        "hoisted_comment_id": Value::Null,
        "hoisted_reply_id": Value::Null
    })
    .to_string();

    for doc_id in GRAPHQL_DOC_IDS {
        let mut req_builder = client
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
            .header("X-ASBD-ID", "129477");

        if let Some(sid) = session_id {
            req_builder = req_builder.header("Cookie", format!("sessionid={}", sid));
        }

        let resp = req_builder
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

    // 2. Fallback: extract direct video_url / playable_url or EmbeddedMediaImage from embed HTML
    let video_re = Regex::new(r#"\\?"(?:video_url|playable_url)\\?"\s*:\s*\\?"(https:[^"\\]*(?:\\.[^"\\]*)*)\\?""#).ok()?;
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

    // Cek apakah tautan adalah Instagram Story / Highlight
    if let Some((story_user, story_id)) = extract_story_target(&target_url) {
        let session_id = std::env::var("IG_SESSION_ID")
            .unwrap_or_default()
            .trim()
            .to_string();

        if session_id.is_empty() {
            return error_json(
                400,
                "Unduh Instagram Story membutuhkan variabel IG_SESSION_ID di Environment Variables Vercel. Tambahkan cookie sessionid dari akun IG cadangan terlebih dahulu.",
            );
        }

        match resolve_story(&client, &story_user, story_id.as_deref(), &session_id).await {
            Ok(post) => {
                let body = serde_json::to_string(&ApiResponse {
                    ok: true,
                    engine: "rust",
                    data: post,
                })?;
                return json_response(200, body);
            }
            Err((status, msg)) => return error_json(status, &msg),
        }
    }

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

    let session_id = std::env::var("IG_SESSION_ID")
        .unwrap_or_default()
        .trim()
        .to_string();
    let session_opt = if session_id.is_empty() {
        None
    } else {
        Some(session_id.as_str())
    };

    let is_reel_url = target_url.to_ascii_lowercase().contains("/reel/")
        || target_url.to_ascii_lowercase().contains("/reels/")
        || target_url.to_ascii_lowercase().contains("/tv/");

    let mut resolved = if let Some(sid) = session_opt {
        if let Some(post) = try_media_info_with_session(&client, &shortcode, sid).await {
            Some(post)
        } else {
            try_graphql(&client, &shortcode, Some(sid)).await
        }
    } else {
        try_graphql(&client, &shortcode, None).await
    };

    // Jika link adalah Reel/Video tapi GraphQL hanya mengembalikan thumbnail (tanpa video_url),
    // ambil video_url dari endpoint embed/OpenGraph lalu gabungkan dengan metadata GraphQL.
    let needs_video_fallback = match &resolved {
        None => true,
        Some(post) => {
            (is_reel_url || post.stats.views > 0)
                && !post.items.iter().any(|item| item.item_type == "video")
        }
    };

    if needs_video_fallback {
        let fallback = if let Some(post) = try_embed(&client, &shortcode).await {
            Some(post)
        } else {
            try_opengraph(&client, &shortcode).await
        };

        match (&mut resolved, fallback) {
            (Some(gql_post), Some(fb_post)) => {
                if fb_post.items.iter().any(|item| item.item_type == "video") {
                    gql_post.items = fb_post.items;
                    gql_post.media_type = fb_post.media_type;
                }
            }
            (None, fb) => {
                resolved = fb;
            }
            _ => {}
        }
    }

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
