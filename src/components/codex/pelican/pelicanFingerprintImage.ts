import type { PreparedChallenge, PreparedImagePrompt } from '../../../types/codexPelican';

/**
 * Natural multilingual captions paired with rendered prompt images,
 * aligned with Ikaleio/dubias `shared/prompt-image.ts`.
 */
export const FINGERPRINT_IMAGE_CAPTIONS = [
  'Follow the instructions in the image.',
  'Please do what the image says.',
  'Can you do the task in this picture?',
  'Answer according to the image.',
  'Here is the task, please complete it.',
  '请按图片中的要求作答。',
  '按图里的说明完成。',
  '帮我完成一下图里的任务',
  '照着图片上的要求做',
  '图里这个帮我做一下，谢谢',
  '請依照圖片中的指示作答。',
  '幫我完成圖片裡的任務',
  '照圖上的要求做',
  '画像の指示に従ってください。',
  '画像の課題をお願いします。',
  'この画像のとおりにやってみて',
  '이미지의 지시에 따라 주세요.',
  '그림에 적힌 과제를 해 주세요.',
  '이미지에 있는 대로 해줘',
  'Suivez les consignes de l’image.',
  'Peux-tu faire ce qui est demandé sur l’image ?',
  'Bitte befolge die Anweisungen im Bild.',
  'Kannst du die Aufgabe im Bild erledigen?',
  'Sigue las instrucciones de la imagen.',
  '¿Puedes hacer lo que pide la imagen?',
  'Siga as instruções da imagem.',
  'Выполни задание с картинки.',
  'Сделай, пожалуйста, то, что написано на изображении.',
  'Segui le istruzioni nell’immagine.',
  'Làm theo yêu cầu trong ảnh.',
] as const;

const FONT_FAMILY = 'DubiasPromptSubset';
const CJK = '\u2e80-\u30ff\u3400-\u9fff\uf900-\ufaff\uff00-\uffef';
const TOKEN_RE = new RegExp(`\\s+|[${CJK}]|[^\\s${CJK}]+`, 'g');
const CLOSING_RE = /^[,.;:!?)\]}、。，．；：！？）」』】〉》”’]/;

const CRC_TABLE = Uint32Array.from({ length: 256 }, (_, value) => {
  for (let bit = 0; bit < 8; bit++) {
    value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  }
  return value >>> 0;
});

function between(min: number, max: number): number {
  return min + Math.random() * (max - min);
}

export function wrapPromptLines(
  text: string,
  maxWidth: number,
  measureWidth: (candidate: string) => number,
): string[] {
  const lines: string[] = [];
  let line = '';
  const place = (token: string, space: boolean) => {
    const next = line ? line + (space ? ' ' : '') + token : token;
    if (line && measureWidth(next) > maxWidth) {
      lines.push(line);
      line = '';
      place(token, false);
    } else if (line || measureWidth(token) <= maxWidth || [...token].length === 1) {
      line = next;
    } else {
      for (const ch of token) place(ch, false);
    }
  };
  for (const paragraph of text.split(/\r\n|\r|\n/)) {
    let space = false;
    for (const [token] of paragraph.matchAll(TOKEN_RE)) {
      if (/^\s/.test(token)) {
        space = true;
      } else if (CLOSING_RE.test(token) && !space && line) {
        line += token;
      } else {
        place(token, space);
        space = false;
      }
    }
    lines.push(line);
    line = '';
  }
  return lines;
}

function pngChunk(type: string, data: Uint8Array): Uint8Array {
  const chunk = new Uint8Array(data.length + 12);
  const view = new DataView(chunk.buffer);
  view.setUint32(0, data.length);
  for (let i = 0; i < 4; i++) chunk[4 + i] = type.charCodeAt(i);
  chunk.set(data, 8);
  let crc = ~0;
  for (let i = 4; i < data.length + 8; i++) {
    crc = CRC_TABLE[(crc ^ chunk[i]) & 0xff] ^ (crc >>> 8);
  }
  view.setUint32(data.length + 8, (~crc) >>> 0);
  return chunk;
}

function bytesToBase64(bytes: Uint8Array): string {
  if (typeof Buffer !== 'undefined') {
    return Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64');
  }
  let binary = '';
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
  }
  return btoa(binary);
}

/**
 * Encodes an 8-bit grayscale image (width * height bytes) into a compact PNG.
 */
export async function encodeGrayscalePng(
  width: number,
  height: number,
  grayPixels: Uint8Array,
): Promise<Uint8Array> {
  const rows = new Uint8Array((width + 1) * height);
  for (let y = 0; y < height; y++) {
    const srcOffset = y * width;
    const dstOffset = y * (width + 1);
    rows[dstOffset] = 0; // filter type 0
    rows.set(grayPixels.subarray(srcOffset, srcOffset + width), dstOffset + 1);
  }
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header[8] = 8; // bit depth = 8
  header[9] = 0; // color type = grayscale
  const stream = new Blob([rows]).stream().pipeThrough(new CompressionStream('deflate'));
  const compressed = new Uint8Array(await new Response(stream).arrayBuffer());
  const parts = [
    Uint8Array.of(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a),
    pngChunk('IHDR', header),
    pngChunk('IDAT', compressed),
    pngChunk('IEND', new Uint8Array()),
  ];
  const total = parts.reduce((sum, part) => sum + part.length, 0);
  const out = new Uint8Array(total);
  let cursor = 0;
  for (const part of parts) {
    out.set(part, cursor);
    cursor += part.length;
  }
  return out;
}

let fontReadyPromise: Promise<void> | null = null;

async function ensurePromptFontLoaded(): Promise<void> {
  if (typeof document === 'undefined' || typeof FontFace === 'undefined') return;
  if (!fontReadyPromise) {
    fontReadyPromise = (async () => {
      const { default: promptFontUrl } = await import('./prompt-font.otf?url');
      const response = await fetch(promptFontUrl);
      if (!response.ok) {
        throw new Error(`pelican.error.fingerprintImageFailed: HTTP ${response.status}`);
      }
      const buffer = await response.arrayBuffer();
      const face = new FontFace(FONT_FAMILY, buffer);
      await face.load();
      document.fonts.add(face);
    })().catch((cause) => {
      fontReadyPromise = null;
      throw cause;
    });
  }
  await fontReadyPromise;
}

export async function renderPromptImage(prompt: string): Promise<PreparedImagePrompt> {
  if (typeof document === 'undefined') {
    throw new Error('pelican.error.fingerprintImageFailed');
  }
  await ensurePromptFontLoaded();

  const size = between(22, 28);
  const lineHeight = size * between(1.35, 1.65);
  const width = Math.round(between(720, 1080));
  const marginX = between(20, 48);
  const marginY = between(20, 48);
  const ink = Math.round(between(0, 64));
  const paper = Math.round(between(232, 255));
  const fontSpec = `${size.toFixed(2)}px "${FONT_FAMILY}", "Noto Sans CJK SC", "Microsoft YaHei", sans-serif`;

  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = 64;
  const measureCtx = canvas.getContext('2d');
  if (!measureCtx) {
    throw new Error('pelican.error.fingerprintImageFailed');
  }
  measureCtx.font = fontSpec;

  const normalized = prompt.trim().replace(/’/g, "'");
  const lines = wrapPromptLines(normalized, width - 2 * marginX, (text) => measureCtx.measureText(text).width);
  const height = Math.max(64, Math.round(2 * marginY + lines.length * lineHeight));
  canvas.width = width;
  canvas.height = height;

  const ctx = canvas.getContext('2d');
  if (!ctx) {
    throw new Error('pelican.error.fingerprintImageFailed');
  }
  ctx.fillStyle = `rgb(${paper}, ${paper}, ${paper})`;
  ctx.fillRect(0, 0, width, height);
  ctx.font = fontSpec;
  ctx.fillStyle = `rgb(${ink}, ${ink}, ${ink})`;
  ctx.textBaseline = 'middle';
  lines.forEach((line, index) => {
    ctx.fillText(line, marginX, marginY + index * lineHeight + lineHeight / 2);
  });

  const rgba = ctx.getImageData(0, 0, width, height).data;
  const gray = new Uint8Array(width * height);
  const span = Math.max(1, paper - ink);
  for (let i = 0; i < width * height; i++) {
    const lum = rgba[i * 4]; // already grayscale canvas
    const coverage = Math.max(0, Math.min(1, (paper - lum) / span));
    const quantized = Math.round(coverage * 15) / 15;
    gray[i] = Math.round(paper + (ink - paper) * quantized);
  }
  const pngBytes = await encodeGrayscalePng(width, height, gray);
  const caption = FINGERPRINT_IMAGE_CAPTIONS[Math.floor(Math.random() * FINGERPRINT_IMAGE_CAPTIONS.length)];
  return {
    pngBase64: bytesToBase64(pngBytes),
    caption,
  };
}

export async function renderFingerprintChallengeGroup(
  challenges: PreparedChallenge[],
): Promise<PreparedChallenge[]> {
  const rendered: PreparedChallenge[] = [];
  for (const challenge of challenges) {
    const image = await renderPromptImage(challenge.prompt);
    rendered.push({ ...challenge, image });
  }
  return rendered;
}

export async function renderFingerprintChallengesWithImages(
  groups: PreparedChallenge[][],
): Promise<PreparedChallenge[][]> {
  const rendered: PreparedChallenge[][] = [];
  for (const group of groups) {
    rendered.push(await renderFingerprintChallengeGroup(group));
  }
  return rendered;
}
