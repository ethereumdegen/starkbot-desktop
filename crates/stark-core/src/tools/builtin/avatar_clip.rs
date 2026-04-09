use async_trait::async_trait;
use serde_json::{json, Value};

use crate::data::store::DataStore;
use crate::tools::types::{Tool, ToolDefinition, ToolResult};

const FAL_BASE: &str = "https://fal.run";
const MODEL_AURORA: &str = "fal-ai/creatify/aurora";
const OPENAI_TTS_URL: &str = "https://api.openai.com/v1/audio/speech";

pub struct AvatarClipTool {
    store: DataStore,
}

impl AvatarClipTool {
    pub fn new(store: DataStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for AvatarClipTool {
    fn name(&self) -> &str {
        "generate_avatar_clip"
    }

    fn description(&self) -> &str {
        "Generate a talking-head avatar video from a portrait image and text. Uses OpenAI TTS for speech and fal.ai Creatify Aurora for lip-synced video. Saves the result as an MP4 file locally."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "image_path": {
                        "type": "string",
                        "description": "Local file path to the portrait image (png, jpg, or webp)"
                    },
                    "text": {
                        "type": "string",
                        "description": "The text to speak in the avatar video"
                    }
                },
                "required": ["image_path", "text"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let image_path = match params.get("image_path").and_then(|v| v.as_str()) {
            Some(p) => p,
            None => {
                return ToolResult {
                    success: false,
                    output: "Missing required parameter: image_path".to_string(),
                }
            }
        };

        let text = match params.get("text").and_then(|v| v.as_str()) {
            Some(t) => t,
            None => {
                return ToolResult {
                    success: false,
                    output: "Missing required parameter: text".to_string(),
                }
            }
        };

        // Read local image and convert to data URI
        let image_data_uri = match read_image_as_data_uri(image_path).await {
            Ok(uri) => uri,
            Err(e) => {
                return ToolResult {
                    success: false,
                    output: format!("Failed to read image: {e}"),
                }
            }
        };

        // Step 1: Generate speech audio via OpenAI TTS
        let openai_key = match self.store.get_api_key("openai") {
            Some(k) if !k.is_empty() => k,
            _ => {
                return ToolResult {
                    success: false,
                    output: "OpenAI API key not configured. Set it with: starkbot api-keys set openai <KEY>".to_string(),
                }
            }
        };

        eprintln!("[avatar-clip] Generating TTS audio...");
        let audio_data_uri = match generate_tts(&openai_key, text).await {
            Ok(uri) => uri,
            Err(e) => {
                return ToolResult {
                    success: false,
                    output: format!("TTS generation failed: {e}"),
                }
            }
        };

        // Step 2: Generate video via fal.ai Creatify Aurora
        let fal_key = match self.store.get_api_key("fal") {
            Some(k) if !k.is_empty() => k,
            _ => {
                return ToolResult {
                    success: false,
                    output: "fal API key not configured. Set it with: starkbot api-keys set fal <KEY>".to_string(),
                }
            }
        };

        eprintln!("[avatar-clip] Generating avatar video via Aurora...");
        let video_url = match generate_aurora_video(&fal_key, &image_data_uri, &audio_data_uri).await {
            Ok(url) => url,
            Err(e) => {
                return ToolResult {
                    success: false,
                    output: format!("Aurora video generation failed: {e}"),
                }
            }
        };

        // Step 3: Download video and save locally
        eprintln!("[avatar-clip] Downloading video...");
        match download_and_save_video(&video_url).await {
            Ok(path) => ToolResult {
                success: true,
                output: format!("Avatar clip generated successfully!\nSaved to: {path}"),
            },
            Err(e) => ToolResult {
                success: false,
                output: format!("Failed to save video: {e}"),
            },
        }
    }
}

async fn read_image_as_data_uri(path: &str) -> Result<String, String> {
    let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;

    let content_type = if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".webp") {
        "image/webp"
    } else {
        "image/jpeg"
    };

    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{content_type};base64,{b64}"))
}

async fn generate_tts(api_key: &str, text: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .unwrap_or_default();

    let body = json!({
        "model": "tts-1",
        "voice": "alloy",
        "input": text,
    });

    let resp = client
        .post(OPENAI_TTS_URL)
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("OpenAI TTS error ({status}): {text}"));
    }

    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;

    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:audio/mpeg;base64,{b64}"))
}

async fn generate_aurora_video(
    fal_key: &str,
    image_data_uri: &str,
    audio_data_uri: &str,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .unwrap_or_default();

    let body = json!({
        "image_url": image_data_uri,
        "audio_url": audio_data_uri,
        "resolution": "720p",
    });

    let url = format!("{FAL_BASE}/{MODEL_AURORA}");
    eprintln!("[fal] POST {url}");

    let resp = client
        .post(&url)
        .header("Authorization", format!("Key {fal_key}"))
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;

    if !status.is_success() {
        return Err(format!("fal.ai Aurora error ({status}): {text}"));
    }

    let json: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;

    // Extract video URL from response
    if let Some(video_url) = json
        .get("video")
        .and_then(|v| v.get("url"))
        .and_then(|u| u.as_str())
    {
        return Ok(video_url.to_string());
    }

    // Fallback: try top-level url field
    if let Some(url) = json.get("url").and_then(|u| u.as_str()) {
        return Ok(url.to_string());
    }

    Err(format!("Unexpected Aurora response format: {text}"))
}

async fn download_and_save_video(url: &str) -> Result<String, String> {
    let resp = reqwest::get(url).await.map_err(|e| e.to_string())?;
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;

    // Create output directory
    let video_dir = dirs::home_dir()
        .ok_or("Could not determine home directory")?
        .join("Videos")
        .join("stark");

    tokio::fs::create_dir_all(&video_dir)
        .await
        .map_err(|e| e.to_string())?;

    let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let filename = format!("avatar_clip_{timestamp}.mp4");
    let path = video_dir.join(&filename);

    tokio::fs::write(&path, &bytes)
        .await
        .map_err(|e| e.to_string())?;

    Ok(path.to_string_lossy().to_string())
}
