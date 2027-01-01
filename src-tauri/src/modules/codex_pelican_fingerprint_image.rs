//! Fallback prompt image renderer for fingerprint tests started outside the desktop UI.
//!
//! The desktop setup renders these images in a WebView canvas. CLI/MCP starts have no
//! WebView, so mirror the same fallback font and grayscale layout here and let the
//! backend supply the prepared challenges.
use crate::modules::codex_pelican::PreparedImagePrompt;
use base64::{engine::general_purpose::STANDARD, Engine};
use fontdue::{Font, FontSettings};
use rand::Rng;
use std::io::Cursor;
use std::sync::LazyLock;

const FONT_DATA: &[u8] = include_bytes!("../../../src/components/codex/pelican/prompt-font.otf");
static FONT: LazyLock<Option<Font>> =
    LazyLock::new(|| Font::from_bytes(FONT_DATA, FontSettings::default()).ok());

const CAPTIONS: &[&str] = &[
    "Follow the instructions in the image.",
    "Please do what the image says.",
    "Can you do the task in this picture?",
    "Answer according to the image.",
    "Here is the task, please complete it.",
    "请按图片中的要求作答。",
    "按图里的说明完成。",
    "帮我完成一下图里的任务",
    "照着图片上的要求做",
    "图里这个帮我做一下，谢谢",
    "請依照圖片中的指示作答。",
    "幫我完成圖片裡的任務",
    "照圖上的要求做",
    "画像の指示に従ってください。",
    "画像の課題をお願いします。",
    "この画像のとおりにやってみて",
    "이미지의 지시에 따라 주세요.",
    "그림에 적힌 과제를 해 주세요.",
    "이미지에 있는 대로 해줘",
    "Suivez les consignes de l’image.",
    "Peux-tu faire ce qui est demandé sur l’image ?",
    "Bitte befolge die Anweisungen im Bild.",
    "Kannst du die Aufgabe im Bild erledigen?",
    "Sigue las instrucciones de la imagen.",
    "¿Puedes hacer lo que pide la imagen?",
    "Siga as instruções da imagem.",
    "Выполни задание с картинки.",
    "Сделай, пожалуйста, то, что написано на изображении.",
    "Segui le istruzioni nell’immagine.",
    "Làm theo yêu cầu trong ảnh.",
];

const IMAGE_FAILED: &str = "pelican.error.fingerprintImageFailed";

fn failure() -> String {
    IMAGE_FAILED.into()
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x2E80..=0x30FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
    )
}

fn is_closing(ch: char) -> bool {
    matches!(
        ch,
        ',' | '.'
            | ';'
            | ':'
            | '!'
            | '?'
            | ')'
            | ']'
            | '}'
            | '、'
            | '。'
            | '，'
            | '．'
            | '；'
            | '：'
            | '！'
            | '？'
            | '）'
            | '」'
            | '』'
            | '】'
            | '〉'
            | '》'
            | '”'
            | '’'
    )
}

#[derive(Debug)]
struct Token {
    text: String,
    space_before: bool,
    attach: bool,
}

fn tokenize(paragraph: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut word_space = false;
    let mut pending_space = false;

    let flush_word = |tokens: &mut Vec<Token>,
                      word: &mut String,
                      word_space: &mut bool,
                      pending_space: &mut bool| {
        if !word.is_empty() {
            tokens.push(Token {
                text: std::mem::take(word),
                space_before: *word_space,
                attach: false,
            });
            *word_space = false;
        }
        *pending_space = false;
    };

    for ch in paragraph.chars() {
        if ch.is_whitespace() {
            flush_word(&mut tokens, &mut word, &mut word_space, &mut pending_space);
            pending_space = true;
        } else if is_cjk(ch) {
            let space_before = pending_space;
            flush_word(&mut tokens, &mut word, &mut word_space, &mut pending_space);
            tokens.push(Token {
                text: ch.to_string(),
                space_before,
                attach: false,
            });
            pending_space = false;
        } else if is_closing(ch) && !pending_space {
            flush_word(&mut tokens, &mut word, &mut word_space, &mut pending_space);
            tokens.push(Token {
                text: ch.to_string(),
                space_before: false,
                attach: true,
            });
        } else {
            if word.is_empty() {
                word_space = pending_space;
                pending_space = false;
            }
            word.push(ch);
        }
    }
    if !word.is_empty() {
        tokens.push(Token {
            text: word,
            space_before: word_space,
            attach: false,
        });
    }
    tokens
}

fn width(font: &Font, text: &str, size: f32) -> f32 {
    text.chars()
        .map(|ch| font.metrics(ch, size).advance_width)
        .sum()
}

fn split_long_token(
    token: &Token,
    font: &Font,
    size: f32,
    max_width: f32,
    lines: &mut Vec<String>,
    line: &mut String,
) {
    for ch in token.text.chars() {
        let candidate = format!("{line}{ch}");
        if !line.is_empty() && width(font, &candidate, size) > max_width {
            lines.push(line.trim_end().to_string());
            line.clear();
        }
        line.push(ch);
    }
}

fn wrap_lines(font: &Font, text: &str, size: f32, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let paragraph = paragraph.strip_suffix('\r').unwrap_or(paragraph);
        let mut line = String::new();
        for token in tokenize(paragraph) {
            if token.attach && !line.is_empty() && !token.space_before {
                line.push_str(&token.text);
                continue;
            }
            let separator = if token.space_before && !line.is_empty() {
                " "
            } else {
                ""
            };
            if !line.is_empty()
                && width(font, &format!("{line}{separator}{}", token.text), size) > max_width
            {
                lines.push(line.trim_end().to_string());
                line.clear();
            }
            if width(font, &token.text, size) > max_width {
                split_long_token(&token, font, size, max_width, &mut lines, &mut line);
            } else {
                if !line.is_empty() && token.space_before {
                    line.push(' ');
                }
                line.push_str(&token.text);
            }
        }
        lines.push(line.trim_end().to_string());
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    for line in lines.iter_mut() {
        if line.trim().is_empty() {
            line.clear();
        }
    }
    lines
}

fn draw_line(
    gray: &mut [u8],
    width: u32,
    height: u32,
    font: &Font,
    line: &str,
    size: f32,
    baseline: f32,
    margin_x: f32,
    ink: f32,
) {
    let mut pen_x = margin_x;
    for ch in line.chars() {
        let (metrics, bitmap) = font.rasterize(ch, size);
        let left = (pen_x + metrics.xmin as f32).round() as i32;
        let top = (baseline - (metrics.height as f32 + metrics.ymin as f32)).round() as i32;
        for gy in 0..metrics.height {
            for gx in 0..metrics.width {
                let coverage = bitmap[gy * metrics.width + gx];
                if coverage == 0 {
                    continue;
                }
                let x = left + gx as i32;
                let y = top + gy as i32;
                if x < 0 || y < 0 || x as u32 >= width || y as u32 >= height {
                    continue;
                }
                let index = (y as u32 * width + x as u32) as usize;
                let existing = gray[index] as f32;
                let alpha = coverage as f32 / 255.0;
                gray[index] = (existing + (ink - existing) * alpha)
                    .clamp(0.0, 255.0)
                    .round() as u8;
            }
        }
        pen_x += metrics.advance_width;
    }
}

pub(super) fn render_prompt_image(prompt: &str) -> Result<PreparedImagePrompt, String> {
    let font_slot = LazyLock::force(&FONT);
    let font = match font_slot {
        Some(font) => font,
        None => return Err(failure()),
    };
    let mut rng = rand::thread_rng();
    let size = rng.gen_range(22.0_f32..28.0_f32);
    let line_height = size * rng.gen_range(1.35_f32..1.65_f32);
    let width = rng.gen_range(720_u32..=1080_u32);
    let margin_x = rng.gen_range(20.0_f32..48.0_f32);
    let margin_y = rng.gen_range(20.0_f32..48.0_f32);
    let ink = rng.gen_range(0_u8..=64_u8) as f32;
    let paper = rng.gen_range(232_u8..=255_u8);
    let lines = wrap_lines(font, prompt.trim(), size, width as f32 - 2.0 * margin_x);
    let text_height = 2.0 * margin_y + lines.len() as f32 * line_height;
    let height = (text_height.max(64.0)).round() as u32;
    if height > 8192 || (width as u64) * (height as u64) > 16_777_216 {
        return Err(failure());
    }
    let mut gray = vec![paper; (width as usize) * (height as usize)];
    for (index, line) in lines.iter().enumerate() {
        let baseline = margin_y + index as f32 * line_height + line_height / 2.0 + size * 0.35;
        draw_line(
            &mut gray, width, height, font, line, size, baseline, margin_x, ink,
        );
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(Cursor::new(&mut bytes), width, height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|_| failure())?;
    writer.write_image_data(&gray).map_err(|_| failure())?;
    writer.finish().map_err(|_| failure())?;
    let caption = CAPTIONS[rng.gen_range(0..CAPTIONS.len())].to_string();
    Ok(PreparedImagePrompt {
        png_base64: STANDARD.encode(bytes),
        caption,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_visible_prompt_text_in_english_and_chinese() {
        for prompt in [
            "This is an independent record of numerical choices.",
            "这是一次独立的数值选择记录。",
        ] {
            let image = render_prompt_image(prompt).unwrap();
            let bytes = STANDARD.decode(&image.png_base64).unwrap();
            let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut pixels).unwrap();
            assert!(
                pixels[..info.buffer_size()]
                    .iter()
                    .any(|pixel| *pixel < 128),
                "prompt image should contain rendered text"
            );
        }
    }
}
