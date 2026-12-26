//! Carga dinámica (`libloading`) de `sherpa-onnx-c-api.dll` (v1.13.8) para ejecutar:
//! - **Silero VAD v5** (detección precisa de segmentos de voz sobre 16 kHz mono).
//! - **SenseVoice-Small INT8** (transcripción japonesa con marcas por token y evento acústico BGM/Speech/Laughter).
//!
//! Las definiciones `#[repr(C)]` coinciden campo a campo con `sherpa-onnx/c-api/c-api.h` de la etiqueta `v1.13.8`.
//! En Windows se precarga `onnxruntime.dll` desde la carpeta del motor con `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR`
//! para evitar colisiones con cualquier `onnxruntime.dll` del sistema (`System32`).

use super::pkg;
use libloading::Library;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::path::Path;
use std::ptr;
use visor_core::audio::{AcousticEvent, AsrToken};

/* ------------------------------------------------------------------ */
/* Estructuras C-API exactas de sherpa-onnx v1.13.8                    */
/* ------------------------------------------------------------------ */

#[repr(C)]
#[derive(Default)]
struct FeatureConfig {
    sample_rate: i32,
    feature_dim: i32,
}

#[repr(C)]
struct HomophoneReplacerConfig {
    dict_dir: *const c_char,
    lexicon: *const c_char,
    rule_fsts: *const c_char,
}

#[repr(C)]
struct OfflineTransducerModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    joiner: *const c_char,
}

#[repr(C)]
struct OfflineParaformerModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineNemoEncDecCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineWhisperModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    task: *const c_char,
    tail_paddings: i32,
    enable_token_timestamps: i32,
    enable_segment_timestamps: i32,
}

#[repr(C)]
struct OfflineTdnnModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineSenseVoiceModelConfig {
    model: *const c_char,
    language: *const c_char,
    use_itn: i32,
}

#[repr(C)]
struct OfflineMoonshineModelConfig {
    preprocessor: *const c_char,
    encoder: *const c_char,
    uncached_decoder: *const c_char,
    cached_decoder: *const c_char,
    merged_decoder: *const c_char,
}

#[repr(C)]
struct OfflineFireRedAsrModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
}

#[repr(C)]
struct OfflineDolphinModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineZipformerCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineCanaryModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    src_lang: *const c_char,
    tgt_lang: *const c_char,
    use_pnc: i32,
}

#[repr(C)]
struct OfflineWenetCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineOmnilingualAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineMedAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineFunASRNanoModelConfig {
    encoder_adaptor: *const c_char,
    llm: *const c_char,
    embedding: *const c_char,
    tokenizer: *const c_char,
    system_prompt: *const c_char,
    user_prompt: *const c_char,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    language: *const c_char,
    itn: i32,
    hotwords: *const c_char,
}

#[repr(C)]
struct OfflineFireRedAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct OfflineQwen3ASRModelConfig {
    conv_frontend: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    tokenizer: *const c_char,
    max_total_len: i32,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    hotwords: *const c_char,
}

#[repr(C)]
struct OfflineCohereTranscribeModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    use_punct: i32,
    use_itn: i32,
}

#[repr(C)]
struct OfflineModelConfig {
    transducer: OfflineTransducerModelConfig,
    paraformer: OfflineParaformerModelConfig,
    nemo_ctc: OfflineNemoEncDecCtcModelConfig,
    whisper: OfflineWhisperModelConfig,
    tdnn: OfflineTdnnModelConfig,
    tokens: *const c_char,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    model_type: *const c_char,
    modeling_unit: *const c_char,
    bpe_vocab: *const c_char,
    telespeech_ctc: *const c_char,
    sense_voice: OfflineSenseVoiceModelConfig,
    moonshine: OfflineMoonshineModelConfig,
    fire_red_asr: OfflineFireRedAsrModelConfig,
    dolphin: OfflineDolphinModelConfig,
    zipformer_ctc: OfflineZipformerCtcModelConfig,
    canary: OfflineCanaryModelConfig,
    wenet_ctc: OfflineWenetCtcModelConfig,
    omnilingual: OfflineOmnilingualAsrCtcModelConfig,
    medasr: OfflineMedAsrCtcModelConfig,
    funasr_nano: OfflineFunASRNanoModelConfig,
    fire_red_asr_ctc: OfflineFireRedAsrCtcModelConfig,
    qwen3_asr: OfflineQwen3ASRModelConfig,
    cohere_transcribe: OfflineCohereTranscribeModelConfig,
}

#[repr(C)]
struct OfflineLMConfig {
    model: *const c_char,
    scale: f32,
}

#[repr(C)]
struct OfflineRecognizerConfig {
    feat_config: FeatureConfig,
    model_config: OfflineModelConfig,
    lm_config: OfflineLMConfig,
    decoding_method: *const c_char,
    max_active_paths: i32,
    hotwords_file: *const c_char,
    hotwords_score: f32,
    rule_fsts: *const c_char,
    rule_fars: *const c_char,
    blank_penalty: f32,
    hr: HomophoneReplacerConfig,
}

#[repr(C)]
struct OfflineRecognizerResult {
    text: *const c_char,
    timestamps: *const f32,
    count: i32,
    tokens: *const c_char,
    tokens_arr: *const *const c_char,
    json: *const c_char,
    lang: *const c_char,
    emotion: *const c_char,
    event: *const c_char,
    durations: *const f32,
    ys_log_probs: *const f32,
    segment_timestamps: *const f32,
    segment_durations: *const f32,
    segment_texts: *const c_char,
    segment_texts_arr: *const *const c_char,
    segment_count: i32,
}

#[repr(C)]
struct SileroVadModelConfig {
    model: *const c_char,
    threshold: f32,
    min_silence_duration: f32,
    min_speech_duration: f32,
    window_size: i32,
    max_speech_duration: f32,
}

#[repr(C)]
struct TenVadModelConfig {
    model: *const c_char,
    threshold: f32,
    min_silence_duration: f32,
    min_speech_duration: f32,
    window_size: i32,
    max_speech_duration: f32,
}

#[repr(C)]
struct VadModelConfig {
    silero_vad: SileroVadModelConfig,
    sample_rate: i32,
    num_threads: i32,
    provider: *const c_char,
    debug: i32,
    ten_vad: TenVadModelConfig,
}

#[repr(C)]
struct SpeechSegment {
    start: i32,
    samples: *const f32,
    n: i32,
}

type FnCreateVad = unsafe extern "C" fn(*const VadModelConfig, f32) -> *const c_void;
type FnDestroyVad = unsafe extern "C" fn(*const c_void);
type FnVadAccept = unsafe extern "C" fn(*const c_void, *const f32, i32);
type FnVadEmpty = unsafe extern "C" fn(*const c_void) -> i32;
type FnVadDetected = unsafe extern "C" fn(*const c_void) -> i32;
type FnVadPop = unsafe extern "C" fn(*const c_void);
type FnVadFront = unsafe extern "C" fn(*const c_void) -> *const SpeechSegment;
type FnDestroySeg = unsafe extern "C" fn(*const SpeechSegment);
type FnVadReset = unsafe extern "C" fn(*const c_void);
type FnVadFlush = unsafe extern "C" fn(*const c_void);

type FnCreateRec = unsafe extern "C" fn(*const OfflineRecognizerConfig) -> *const c_void;
type FnDestroyRec = unsafe extern "C" fn(*const c_void);
type FnCreateStream = unsafe extern "C" fn(*const c_void) -> *const c_void;
type FnDestroyStream = unsafe extern "C" fn(*const c_void);
type FnAcceptOffline = unsafe extern "C" fn(*const c_void, i32, *const f32, i32);
type FnDecodeOffline = unsafe extern "C" fn(*const c_void, *const c_void);
type FnGetResult = unsafe extern "C" fn(*const c_void) -> *const OfflineRecognizerResult;
type FnDestroyResult = unsafe extern "C" fn(*const OfflineRecognizerResult);

struct Api {
    create_vad: FnCreateVad,
    destroy_vad: FnDestroyVad,
    vad_accept: FnVadAccept,
    vad_empty: FnVadEmpty,
    vad_detected: FnVadDetected,
    vad_pop: FnVadPop,
    vad_front: FnVadFront,
    destroy_seg: FnDestroySeg,
    vad_reset: FnVadReset,
    vad_flush: FnVadFlush,
    create_rec: FnCreateRec,
    destroy_rec: FnDestroyRec,
    create_stream: FnCreateStream,
    destroy_stream: FnDestroyStream,
    accept_offline: FnAcceptOffline,
    decode_offline: FnDecodeOffline,
    get_result: FnGetResult,
    destroy_result: FnDestroyResult,
}

/// Resultado de una transcripción SenseVoice-Small sobre un fragmento mono de 16 kHz.
#[derive(Debug, Clone)]
pub struct AsrOutput {
    pub text: String,
    pub tokens: Vec<AsrToken>,
    pub event: AcousticEvent,
    #[allow(dead_code)]
    pub lang: String,
}

/// Motor neural cargado en memoria (Silero VAD v5 + SenseVoice-Small INT8).
/// Al hacer `drop` libera los handles C++ y descarga la DLL.
pub struct SherpaEngine {
    vad: *const c_void,
    rec: *const c_void,
    api: Api,
    // Mantener las bibliotecas vivas hasta despues de destruir `vad` y `rec`.
    _lib_api: Library,
    _lib_ort: Option<Library>,
}

// SAFETY: El motor solo se usa bajo un `Mutex` exclusivo; `sherpa-onnx` permite usar los handles desde otro hilo
// mientras no haya acceso concurrente sobre el mismo handle.
unsafe impl Send for SherpaEngine {}

impl SherpaEngine {
    pub fn load(engine_dir: &Path) -> Result<Self, String> {
        let ort_path = pkg::ort_dll_path(engine_dir);
        let api_path = pkg::dll_path(engine_dir);
        let vad_path = pkg::vad_model_path(engine_dir);
        let asr_path = pkg::asr_model_path(engine_dir);
        let tok_path = pkg::asr_tokens_path(engine_dir);

        for p in [&ort_path, &api_path, &vad_path, &asr_path, &tok_path] {
            if !p.is_file() {
                return Err(format!("Falta el archivo del motor neural: {}", p.display()));
            }
        }

        let lib_ort = load_dll(&ort_path).ok();
        let lib_api = load_dll(&api_path)?;

        let api = unsafe {
            macro_rules! sym {
                ($name:literal, $ty:ty) => {
                    *lib_api
                        .get::<$ty>($name)
                        .map_err(|e| format!("Símbolo {} ausente en sherpa-onnx: {e}", String::from_utf8_lossy($name)))?
                };
            }
            Api {
                create_vad: sym!(b"SherpaOnnxCreateVoiceActivityDetector\0", FnCreateVad),
                destroy_vad: sym!(b"SherpaOnnxDestroyVoiceActivityDetector\0", FnDestroyVad),
                vad_accept: sym!(b"SherpaOnnxVoiceActivityDetectorAcceptWaveform\0", FnVadAccept),
                vad_empty: sym!(b"SherpaOnnxVoiceActivityDetectorEmpty\0", FnVadEmpty),
                vad_detected: sym!(b"SherpaOnnxVoiceActivityDetectorDetected\0", FnVadDetected),
                vad_pop: sym!(b"SherpaOnnxVoiceActivityDetectorPop\0", FnVadPop),
                vad_front: sym!(b"SherpaOnnxVoiceActivityDetectorFront\0", FnVadFront),
                destroy_seg: sym!(b"SherpaOnnxDestroySpeechSegment\0", FnDestroySeg),
                vad_reset: sym!(b"SherpaOnnxVoiceActivityDetectorReset\0", FnVadReset),
                vad_flush: sym!(b"SherpaOnnxVoiceActivityDetectorFlush\0", FnVadFlush),
                create_rec: sym!(b"SherpaOnnxCreateOfflineRecognizer\0", FnCreateRec),
                destroy_rec: sym!(b"SherpaOnnxDestroyOfflineRecognizer\0", FnDestroyRec),
                create_stream: sym!(b"SherpaOnnxCreateOfflineStream\0", FnCreateStream),
                destroy_stream: sym!(b"SherpaOnnxDestroyOfflineStream\0", FnDestroyStream),
                accept_offline: sym!(b"SherpaOnnxAcceptWaveformOffline\0", FnAcceptOffline),
                decode_offline: sym!(b"SherpaOnnxDecodeOfflineStream\0", FnDecodeOffline),
                get_result: sym!(b"SherpaOnnxGetOfflineStreamResult\0", FnGetResult),
                destroy_result: sym!(b"SherpaOnnxDestroyOfflineRecognizerResult\0", FnDestroyResult),
            }
        };

        let c_vad = path_cstr(&vad_path)?;
        let c_asr = path_cstr(&asr_path)?;
        let c_tok = path_cstr(&tok_path)?;
        let c_cpu = CString::new("cpu").unwrap();
        let c_ja = CString::new("ja").unwrap();
        let c_greedy = CString::new("greedy_search").unwrap();
        let threads = std::thread::available_parallelism().map(|n| n.get().clamp(2, 6) as i32).unwrap_or(4);

        // 1. Inicializar Silero VAD v5 (umbral equilibrado para doblaje sobre música de novelas visuales).
        let mut vad_cfg: VadModelConfig = unsafe { std::mem::zeroed() };
        vad_cfg.silero_vad.model = c_vad.as_ptr();
        vad_cfg.silero_vad.threshold = 0.42;
        vad_cfg.silero_vad.min_silence_duration = 0.35;
        vad_cfg.silero_vad.min_speech_duration = 0.12;
        vad_cfg.silero_vad.window_size = 512;
        vad_cfg.silero_vad.max_speech_duration = 25.0;
        vad_cfg.sample_rate = 16_000;
        vad_cfg.num_threads = 2;
        vad_cfg.provider = c_cpu.as_ptr();
        vad_cfg.debug = 0;

        let vad = unsafe { (api.create_vad)(&vad_cfg, 60.0) };
        if vad.is_null() {
            return Err("No se pudo inicializar Silero VAD v5 en sherpa-onnx.".into());
        }

        // 2. Inicializar SenseVoice-Small INT8 para japonés.
        let mut rec_cfg: OfflineRecognizerConfig = unsafe { std::mem::zeroed() };
        rec_cfg.feat_config = FeatureConfig { sample_rate: 16_000, feature_dim: 80 };
        rec_cfg.model_config.sense_voice.model = c_asr.as_ptr();
        rec_cfg.model_config.sense_voice.language = c_ja.as_ptr();
        rec_cfg.model_config.sense_voice.use_itn = 0;
        rec_cfg.model_config.tokens = c_tok.as_ptr();
        rec_cfg.model_config.num_threads = threads;
        rec_cfg.model_config.debug = 0;
        rec_cfg.model_config.provider = c_cpu.as_ptr();
        rec_cfg.decoding_method = c_greedy.as_ptr();

        let rec = unsafe { (api.create_rec)(&rec_cfg) };
        if rec.is_null() {
            unsafe { (api.destroy_vad)(vad) };
            return Err("No se pudo inicializar SenseVoice-Small en sherpa-onnx.".into());
        }

        Ok(Self { vad, rec, api, _lib_api: lib_api, _lib_ort: lib_ort })
    }

    /// Devuelve los segmentos `(inicio_s, fin_s)` con voz humana detectados en `mono_16k` (16 kHz).
    pub fn detect_vad(&mut self, mono_16k: &[f32]) -> Vec<(f32, f32)> {
        if mono_16k.len() < 512 {
            return Vec::new();
        }
        unsafe {
            (self.api.vad_reset)(self.vad);
            let mut idx = 0usize;
            while idx + 512 <= mono_16k.len() {
                (self.api.vad_accept)(self.vad, mono_16k.as_ptr().add(idx), 512);
                idx += 512;
            }
            if idx < mono_16k.len() {
                let mut pad = [0.0f32; 512];
                let rem = mono_16k.len() - idx;
                pad[..rem].copy_from_slice(&mono_16k[idx..]);
                (self.api.vad_accept)(self.vad, pad.as_ptr(), 512);
            }
            (self.api.vad_flush)(self.vad);

            let mut out = Vec::new();
            while (self.api.vad_empty)(self.vad) == 0 {
                let seg = (self.api.vad_front)(self.vad);
                if !seg.is_null() {
                    let s = &*seg;
                    let a = s.start.max(0) as f32 / 16_000.0;
                    let b = (s.start.max(0) + s.n.max(0)) as f32 / 16_000.0;
                    if b > a + 0.05 {
                        out.push((a, b));
                    }
                    (self.api.destroy_seg)(seg);
                }
                (self.api.vad_pop)(self.vad);
            }
            (self.api.vad_reset)(self.vad);
            out
        }
    }

    /// Comprobación rápida (~2 ms) de si el final de `tail_16k` tiene voz activa ahora mismo.
    pub fn is_speech_active_at_end(&mut self, tail_16k: &[f32]) -> bool {
        if tail_16k.len() < 512 {
            return false;
        }
        unsafe {
            (self.api.vad_reset)(self.vad);
            let mut idx = 0usize;
            while idx + 512 <= tail_16k.len() {
                (self.api.vad_accept)(self.vad, tail_16k.as_ptr().add(idx), 512);
                idx += 512;
            }
            let active = (self.api.vad_detected)(self.vad) != 0;
            (self.api.vad_reset)(self.vad);
            active
        }
    }

    /// Transcribe `mono_16k` (16 kHz) con SenseVoice-Small devolviendo texto, tokens con marcas y evento acústico.
    pub fn transcribe(&mut self, mono_16k: &[f32]) -> AsrOutput {
        if mono_16k.is_empty() {
            return AsrOutput { text: String::new(), tokens: Vec::new(), event: AcousticEvent::Speech, lang: String::new() };
        }
        let dur_s = mono_16k.len() as f32 / 16_000.0;
        unsafe {
            let stream = (self.api.create_stream)(self.rec);
            if stream.is_null() {
                return AsrOutput { text: String::new(), tokens: Vec::new(), event: AcousticEvent::Speech, lang: String::new() };
            }
            (self.api.accept_offline)(stream, 16_000, mono_16k.as_ptr(), mono_16k.len() as i32);
            (self.api.decode_offline)(self.rec, stream);
            let res_ptr = (self.api.get_result)(stream);
            let out = if res_ptr.is_null() {
                AsrOutput { text: String::new(), tokens: Vec::new(), event: AcousticEvent::Speech, lang: String::new() }
            } else {
                let r = &*res_ptr;
                let text = cstr_opt(r.text);
                let event = AcousticEvent::parse(&cstr_opt(r.event));
                let lang = cstr_opt(r.lang);
                let mut tokens = Vec::new();
                if r.count > 0 && !r.tokens_arr.is_null() {
                    let count = r.count as usize;
                    for i in 0..count {
                        let tok_ptr = *r.tokens_arr.add(i);
                        let tok_str = cstr_opt(tok_ptr);
                        if tok_str.is_empty() {
                            continue;
                        }
                        let start_s = if !r.timestamps.is_null() {
                            (*r.timestamps.add(i)).clamp(0.0, dur_s)
                        } else {
                            (i as f32 / count as f32) * dur_s
                        };
                        let end_s = if !r.durations.is_null() && *r.durations.add(i) > 0.01 {
                            (start_s + *r.durations.add(i)).min(dur_s)
                        } else if !r.timestamps.is_null() && i + 1 < count {
                            (*r.timestamps.add(i + 1)).max(start_s + 0.04).min(dur_s)
                        } else {
                            (start_s + 0.14).min(dur_s)
                        };
                        tokens.push(AsrToken { text: tok_str, start_s, end_s });
                    }
                }
                (self.api.destroy_result)(res_ptr);
                AsrOutput { text, tokens, event, lang }
            };
            (self.api.destroy_stream)(stream);
            out
        }
    }
}

impl Drop for SherpaEngine {
    fn drop(&mut self) {
        unsafe {
            if !self.rec.is_null() {
                (self.api.destroy_rec)(self.rec);
                self.rec = ptr::null();
            }
            if !self.vad.is_null() {
                (self.api.destroy_vad)(self.vad);
                self.vad = ptr::null();
            }
        }
    }
}

fn cstr_opt(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

fn path_cstr(p: &Path) -> Result<CString, String> {
    CString::new(p.to_string_lossy().as_bytes()).map_err(|_| format!("Ruta con bytes nulos: {}", p.display()))
}

#[cfg(windows)]
fn load_dll(path: &Path) -> Result<Library, String> {
    use libloading::os::windows::Library as WinLib;
    // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR (0x100) | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS (0x1000)
    const FLAGS: u32 = 0x0000_0100 | 0x0000_1000;
    unsafe { WinLib::load_with_flags(path, FLAGS) }
        .map(Library::from)
        .map_err(|e| format!("No se pudo cargar {}: {e}", path.display()))
}

#[cfg(not(windows))]
fn load_dll(path: &Path) -> Result<Library, String> {
    unsafe { Library::new(path) }.map_err(|e| format!("No se pudo cargar {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use visor_core::audio::{
        decide_clip, expand_timed_tokens, extract_and_normalize, morae_from_text, resample_to_mono_f32, strip_asr_tags,
        CandidateSegment, ClipDecision, DecisionInput, UnvoicedReason,
    };
    use visor_core::jp::Tokenizer;

    fn parse_wav_mono(wav: &[u8]) -> (u32, Vec<i16>) {
        let rate = u32::from_le_bytes(wav[24..28].try_into().unwrap());
        let ch = u16::from_le_bytes(wav[22..24].try_into().unwrap()) as usize;
        // Buscar subchunk "data"
        let mut pos = 12usize;
        while pos + 8 <= wav.len() {
            let id = &wav[pos..pos + 4];
            let sz = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap()) as usize;
            if id == b"data" {
                let end = (pos + 8 + sz).min(wav.len());
                let raw = visor_core::audio::bytes_to_i16(&wav[pos + 8..end]);
                return (rate, visor_core::audio::to_mono(&raw, ch));
            }
            pos += 8 + sz + (sz & 1);
        }
        (rate, Vec::new())
    }

    fn mix_bgm_and_voice(secs: f32, rate: u32, voice_at_s: Option<(f32, &[i16], u32)>) -> Vec<i16> {
        let frames = (secs * rate as f32) as usize;
        let pi2 = 2.0 * std::f32::consts::PI;
        let mut stereo = vec![0i16; frames * 2];
        // Musica de fondo estereo (acorde de piano suave)
        for i in 0..frames {
            let t = i as f32 / rate as f32;
            let env = (-(t % 1.0) * 2.5).exp();
            let l = 1800.0 * env * ((pi2 * 261.63 * t).sin() + 0.6 * (pi2 * 329.63 * t).sin());
            let r = 1800.0 * env * ((pi2 * 392.00 * t).sin() + 0.6 * (pi2 * 523.25 * t).sin());
            stereo[i * 2] = l as i16;
            stereo[i * 2 + 1] = r as i16;
        }
        if let Some((offset_s, v_mono, v_rate)) = voice_at_s {
            let start = (offset_s * rate as f32) as usize;
            let ratio = v_rate as f64 / rate as f64;
            let v_out_len = ((v_mono.len() as f64) / ratio) as usize;
            for j in 0..v_out_len {
                let dst = start + j;
                if dst >= frames {
                    break;
                }
                let src = ((j as f64 * ratio) as usize).min(v_mono.len().saturating_sub(1));
                let s = v_mono[src] as i32;
                stereo[dst * 2] = (stereo[dst * 2] as i32 + s).clamp(-32767, 32767) as i16;
                stereo[dst * 2 + 1] = (stereo[dst * 2 + 1] as i32 + s).clamp(-32767, 32767) as i16;
            }
        }
        stereo
    }

    fn run_pipeline(
        eng: &mut SherpaEngine,
        tok: &Tokenizer,
        stereo: &[i16],
        rate: u32,
        line_start_s: f32,
        line_end_s: f32,
        target: &str,
        prev: Option<&str>,
    ) -> ClipDecision {
        let mono16 = resample_to_mono_f32(stereo, 2, rate, 16_000);
        let spans = eng.detect_vad(&mono16);
        eprintln!("  VAD spans: {spans:?}");
        let mut segs = Vec::new();
        for (sa, sb) in spans {
            let a = ((sa * 16_000.0) as usize).min(mono16.len());
            let b = ((sb * 16_000.0) as usize).min(mono16.len());
            if b <= a + 400 {
                continue;
            }
            let asr = eng.transcribe(&mono16[a..b]);
            eprintln!("  ASR [{sa:.2}-{sb:.2}]: text='{}' event={:?} tokens={}", asr.text, asr.event, asr.tokens.len());
            let shifted: Vec<_> = asr.tokens.into_iter().map(|mut t| { t.start_s += sa; t.end_s += sa; t }).collect();
            let morae = expand_timed_tokens(Some(tok), &shifted);
            segs.push(CandidateSegment {
                start_s: sa,
                end_s: sb,
                transcript: strip_asr_tags(&asr.text).trim().to_string(),
                morae,
                event: asr.event,
            });
        }
        decide_clip(&DecisionInput {
            line_start_s,
            line_end_s,
            target_morae: morae_from_text(Some(tok), target),
            prev_morae: prev.map(|p| morae_from_text(Some(tok), p)),
            next_morae: None,
            has_speaker: true,
            segments: segs,
        })
    }

    /// Prueba real end-to-end: descarga sherpa-onnx v1.13.8 + Silero VAD v5 + SenseVoice-Small INT8
    /// en la carpeta real de la app y verifica doblaje sobre BGM, pensamiento sin voz y cola heredada de N-1.
    #[test]
    #[ignore]
    fn real_engine_end_to_end() {
        let cfg_dir = std::env::var_os("APPDATA")
            .map(|p| PathBuf::from(p).join("app.visorcapturas.desktop"))
            .unwrap_or_else(|| PathBuf::from("."));
        if !pkg::is_ready(&cfg_dir) {
            eprintln!("Instalando motor neural en {}...", cfg_dir.display());
            pkg::install_blocking(&cfg_dir, |pct, stage| {
                if pct % 20 == 0 || pct == 100 {
                    eprintln!("  [{pct}%] {stage}");
                }
            })
            .expect("instalacion del motor");
        }
        assert!(pkg::is_ready(&cfg_dir), "el motor debe quedar listo");

        let t0 = std::time::Instant::now();
        let mut eng = SherpaEngine::load(&pkg::engine_dir(&cfg_dir)).expect("cargar sherpa-onnx");
        eprintln!("Motor cargado en {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);

        let tok = Tokenizer::new().expect("tokenizer ipadic");
        let rate = 44_100u32;

        // 1. Solo BGM sin voz (pensamiento sin doblar)
        eprintln!("--- Caso 1: Pensamiento sin doblar con BGM ---");
        let bgm_only = mix_bgm_and_voice(5.0, rate, None);
        let d_bgm = run_pipeline(&mut eng, &tok, &bgm_only, rate, 1.5, 4.5, "なんだか今日は胸騒ぎがするな", None);
        eprintln!("  Decision caso 1: {d_bgm:?}");
        assert!(matches!(d_bgm, ClipDecision::Unvoiced { .. }), "BGM solo nunca debe dar Voiced: {d_bgm:?}");

        // Si Windows tiene voz japonesa instalada, probamos tambien con habla japonesa real sobre BGM!
        if let Ok(wav1) = crate::voice::synthesize("今日は本当にいい天気だね") {
            let (vr, v1) = parse_wav_mono(&wav1);
            eprintln!("--- Caso 2: Frase doblada japonesa sobre BGM ({:.2}s @ {vr}Hz) ---", v1.len() as f32 / vr as f32);
            let voiced = mix_bgm_and_voice(6.5, rate, Some((1.75, &v1, vr)));
            let t1 = std::time::Instant::now();
            let d_v = run_pipeline(&mut eng, &tok, &voiced, rate, 1.5, 6.0, "今日は本当にいい天気だね", Some("昨日は雨だったのに"));
            eprintln!("  Decision caso 2 ({:.0} ms): {d_v:?}", t1.elapsed().as_secs_f64() * 1000.0);
            match d_v {
                ClipDecision::Voiced { start_s, end_s, score, .. } => {
                    assert!(score >= 0.45, "score demasiado bajo: {score}");
                    let pcm = extract_and_normalize(&voiced, 2, rate, start_s, end_s, 90, 200).expect("recorte");
                    let mp3 = crate::audio::mp3::encode_mono_mp3(&pcm, rate).expect("mp3");
                    eprintln!("  MP3 generado: {} bytes ({:.2} s)", mp3.len(), pcm.len() as f32 / rate as f32);
                    assert!(mp3.len() > 4000);
                }
                other => panic!("esperaba Voiced en frase japonesa doblada, salio {other:?}"),
            }

            // 3. Cola de frase anterior N-1 metiendose en pensamiento sin doblar N!
            eprintln!("--- Caso 3: Pensamiento sin doblar N mientras sigue sonando N-1 ---");
            let bleed = mix_bgm_and_voice(6.0, rate, Some((0.40, &v1, vr)));
            let d_bleed = run_pipeline(
                &mut eng,
                &tok,
                &bleed,
                rate,
                1.5,
                5.5,
                "そういえば約束していたな",
                Some("今日は本当にいい天気だね"),
            );
            eprintln!("  Decision caso 3: {d_bleed:?}");
            assert!(
                matches!(d_bleed, ClipDecision::Unvoiced { reason: UnvoicedReason::BleedFromPrev | UnvoicedReason::MismatchOrBgm, .. }),
                "NO debe robar la voz de N-1 para un pensamiento sin doblar: {d_bleed:?}"
            );
        } else {
            eprintln!("(Sin voz SAPI japonesa en este Windows: solo se probo el caso BGM)");
        }
    }

    /// Benchmark de solo lectura sobre las grabaciones reales de novelas visuales en `%APPDATA%`,
    /// verificando el pipeline completo (`Silero VAD v5 -> SenseVoice -> Lindera -> decide_clip`).
    #[test]
    #[ignore]
    fn real_vn_samples_benchmark() {
        let cfg_dir = std::env::var_os("APPDATA")
            .map(|p| PathBuf::from(p).join("app.visorcapturas.desktop"))
            .unwrap();
        let mut eng = SherpaEngine::load(&pkg::engine_dir(&cfg_dir)).expect("cargar motor");
        let tok = Tokenizer::new().expect("tokenizer");
        let phrases_dir = cfg_dir.join("phrases");
        let cases: Vec<(PathBuf, &str, bool, bool)> = vec![
            (phrases_dir.join("ultima-grabacion.wav"), "「えー、もうちょっと具体的な感想がほしいよー」", true, true),
            (phrases_dir.join("media/audio-0ada05ebd82cfc9d.wav"), "「えー、もうちょっと具体的な感想がほしいよー」", true, true),
            (phrases_dir.join("media/audio-207e2492df1b653c.wav"), "「まあ、被害者は飛鳥さんなんだから」", true, true),
            (phrases_dir.join("media/audio-93cf053a60476e1e.wav"), "「うーん……どうしましょう？」", true, true),
            (
                phrases_dir.join("media/audio-ff9abb4dfb39d1f4.wav"),
                "「ボク、あんまり締め付けられるのが好きじゃなくてさ。だぼっとしてるほうが好きなんだよね」",
                true,
                true,
            ),
            // Narracion sin doblar (16.4 s de BGM con cola final de otra frase) -> DEBE salir Unvoiced!
            (phrases_dir.join("media/audio-87fd7f9311c165b5.wav"), "覚悟を決めているこの人を、恨む気にはなれなかった。", false, false),
        ];

        for (path, text, has_speaker, expect_voiced) in cases {
            if !path.is_file() {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
            let ch = u16::from_le_bytes(bytes[22..24].try_into().unwrap()) as usize;
            let (_, mono) = parse_wav_mono(&bytes);
            let dur = mono.len() as f32 / rate.max(1) as f32;
            let stereo: Vec<i16> = mono.iter().flat_map(|&s| [s, s]).collect();
            let t0 = std::time::Instant::now();
            let dec = run_pipeline(&mut eng, &tok, &stereo, rate, 0.0, dur, text, None);
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let _ = (ch, has_speaker);
            eprintln!(
                "=== {} ({dur:.2}s) -> {ms:.0}ms | expected={} | got={dec:?}",
                path.file_name().unwrap().to_string_lossy(),
                if expect_voiced { "VOICED" } else { "UNVOICED" }
            );
            if expect_voiced {
                assert!(matches!(dec, ClipDecision::Voiced { .. }), "debia detectar voz en {}: {dec:?}", path.display());
            } else {
                assert!(matches!(dec, ClipDecision::Unvoiced { .. }), "debia rechazar narracion sin voz en {}: {dec:?}", path.display());
            }
        }
    }
}
