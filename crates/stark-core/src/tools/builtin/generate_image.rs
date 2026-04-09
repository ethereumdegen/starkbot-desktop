use async_trait::async_trait;
use serde_json::{json, Value};

use crate::data::store::DataStore;
use crate::tools::types::{Tool, ToolDefinition, ToolResult};

const FAL_BASE: &str = "https://fal.run";
const MODEL_TEXT_TO_VECTOR: &str = "fal-ai/recraft/v4/pro/text-to-vector";
const MODEL_KONTEXT: &str = "fal-ai/flux-pro/kontext";

fn get_fal_key(store: &DataStore) -> Result<String, ToolResult> {
    match store.get_api_key("fal") {
        Some(k) if !k.is_empty() => Ok(k),
        _ => Err(ToolResult {
            success: false,
            output: "fal API key not configured. Set it with: starkbot api-keys set fal <KEY>".to_string(),
        }),
    }
}

fn fal_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .unwrap_or_default()
}

async fn parse_fal_response(resp: reqwest::Response) -> ToolResult {
    let status = resp.status();
    let text = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            return ToolResult {
                success: false,
                output: format!("Failed to read response: {e}"),
            }
        }
    };

    if !status.is_success() {
        return ToolResult {
            success: false,
            output: format!("fal.ai API error ({status}): {text}"),
        };
    }

    if let Ok(json) = serde_json::from_str::<Value>(&text) {
        if let Some(images) = json.get("images").and_then(|v| v.as_array()) {
            if let Some(first) = images.first() {
                let url = first.get("url").and_then(|u| u.as_str()).unwrap_or("");
                let content_type = first
                    .get("content_type")
                    .and_then(|c| c.as_str())
                    .unwrap_or("unknown");
                return ToolResult {
                    success: true,
                    output: format!(
                        "Image generated successfully!\nURL: {url}\nFormat: {content_type}"
                    ),
                };
            }
        }
    }

    ToolResult {
        success: true,
        output: format!("Response: {text}"),
    }
}

// ---------------------------------------------------------------------------
// generate_logo — Recraft V4 Pro text-to-vector
// ---------------------------------------------------------------------------

pub struct GenerateImageTool {
    store: DataStore,
}

impl GenerateImageTool {
    pub fn new(store: DataStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for GenerateImageTool {
    fn name(&self) -> &str {
        "generate_logo"
    }

    fn description(&self) -> &str {
        "Generate a vector logo from a text prompt using Recraft V4 Pro. Returns an SVG image URL. Supports style options: flat (default), line_art, cartoon, linocut, doodle, engraving."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "prompt": {
                        "type": "string",
                        "description": "Detailed description of the logo to generate. Be specific about shapes, colors, typography, and composition."
                    },
                    "style": {
                        "type": "string",
                        "description": "Vector illustration style",
                        "enum": ["flat", "line_art", "cartoon", "linocut", "doodle", "engraving"],
                        "default": "flat"
                    }
                },
                "required": ["prompt"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let prompt = match params.get("prompt").and_then(|v| v.as_str()) {
            Some(p) => p,
            None => {
                return ToolResult {
                    success: false,
                    output: "Missing required parameter: prompt".to_string(),
                }
            }
        };

        let api_key = match get_fal_key(&self.store) {
            Ok(k) => k,
            Err(e) => return e,
        };

        let style_short = params
            .get("style")
            .and_then(|v| v.as_str())
            .unwrap_or("flat");

        let style = match style_short {
            "line_art" => "vector_illustration/line_art",
            "cartoon" => "vector_illustration/cartoon",
            "linocut" => "vector_illustration/linocut",
            "doodle" => "vector_illustration/doodle_line_art",
            "engraving" => "vector_illustration/engraving",
            _ => "vector_illustration/flat_2",
        };

        let body = json!({
            "prompt": prompt,
            "image_size": "square_hd",
            "style": style,
        });

        let url = format!("{FAL_BASE}/{MODEL_TEXT_TO_VECTOR}");
        eprintln!("[fal] POST {url} style={style}");

        let resp = fal_client()
            .post(&url)
            .header("Authorization", format!("Key {api_key}"))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await;

        match resp {
            Ok(r) => parse_fal_response(r).await,
            Err(e) => ToolResult {
                success: false,
                output: format!("Request to fal.ai failed: {e}"),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// evolve_logo — FLUX Pro Kontext (refine an existing image)
// ---------------------------------------------------------------------------

pub struct EvolveLogoTool {
    store: DataStore,
}

impl EvolveLogoTool {
    pub fn new(store: DataStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for EvolveLogoTool {
    fn name(&self) -> &str {
        "evolve_logo"
    }

    fn description(&self) -> &str {
        "Refine or evolve an existing logo image. Takes the image URL from a previous generate_logo call and a text prompt describing the desired changes. Returns a new PNG image URL."
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "prompt": {
                        "type": "string",
                        "description": "Description of the changes to make to the logo (e.g. 'Make it gold, add more detail, change the font to serif')"
                    },
                    "image_url": {
                        "type": "string",
                        "description": "URL of the existing logo image to refine (from a previous generate_logo result)"
                    }
                },
                "required": ["prompt", "image_url"]
            }),
        }
    }

    async fn execute(&self, params: Value) -> ToolResult {
        let prompt = match params.get("prompt").and_then(|v| v.as_str()) {
            Some(p) => p,
            None => {
                return ToolResult {
                    success: false,
                    output: "Missing required parameter: prompt".to_string(),
                }
            }
        };

        let image_url = match params.get("image_url").and_then(|v| v.as_str()) {
            Some(u) => u,
            None => {
                return ToolResult {
                    success: false,
                    output: "Missing required parameter: image_url".to_string(),
                }
            }
        };

        let api_key = match get_fal_key(&self.store) {
            Ok(k) => k,
            Err(e) => return e,
        };

        // Download the source image and convert to data URI for Kontext
        let image_data_uri = match download_as_data_uri(image_url).await {
            Ok(uri) => uri,
            Err(e) => {
                return ToolResult {
                    success: false,
                    output: format!("Failed to download source image: {e}"),
                }
            }
        };

        let body = json!({
            "prompt": prompt,
            "image_url": image_data_uri,
            "output_format": "png",
            "aspect_ratio": "1:1",
        });

        let url = format!("{FAL_BASE}/{MODEL_KONTEXT}");
        eprintln!("[fal] POST {url} (evolve)");

        let resp = fal_client()
            .post(&url)
            .header("Authorization", format!("Key {api_key}"))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await;

        match resp {
            Ok(r) => parse_fal_response(r).await,
            Err(e) => ToolResult {
                success: false,
                output: format!("Request to fal.ai failed: {e}"),
            },
        }
    }
}

async fn download_as_data_uri(url: &str) -> Result<String, String> {
    // If already a data URI, pass through
    if url.starts_with("data:") {
        return Ok(url.to_string());
    }

    let resp = reqwest::get(url).await.map_err(|e| e.to_string())?;
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/png")
        .to_string();
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;

    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{content_type};base64,{b64}"))
}
