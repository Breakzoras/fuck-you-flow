//! Local engine: whisper.cpp `whisper-server.exe` run as a managed child process.
//!
//! Why a sidecar and not a compiled binding: the official release zip ships a
//! CUDA build with its runtime DLLs, so nothing needs the CUDA toolkit on the
//! user's PC and the app installer stays small. The process is bound to a
//! Windows job object so it dies with the app, and the model stays loaded
//! between dictations (warm).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;

use super::{AsrError, EngineInfo, EngineStatus, TranscriptionProvider, TranscriptionRequest, TranscriptionResult};

#[derive(Debug, Clone)]
pub struct WhisperServerConfig {
    pub exe: PathBuf,
    pub model_path: PathBuf,
    pub model_id: String,
    pub vad_model: Option<PathBuf>,
    pub use_gpu: bool,
    pub threads: u32,
    pub port: u16,
    /// Which build this is, for the interface: "vulkan", "cuda" or "cpu".
    pub backend: String,
}

struct Inner {
    child: Option<tokio::process::Child>,
    status: EngineStatus,
    message: Option<String>,
    warm_ms: Option<u64>,
    gpu_active: bool,
    /// The engine's last lines on stderr, kept for the problem report: when
    /// it dies at start, they are the only words it leaves behind.
    stderr_tail: std::collections::VecDeque<String>,
}

/// How many stderr lines of the engine a report carries.
const STDERR_TAIL: usize = 40;

pub struct WhisperServer {
    cfg: WhisperServerConfig,
    inner: Arc<Mutex<Inner>>,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct Segment {
    text: String,
    #[serde(default)]
    no_speech_prob: Option<f32>,
}

#[derive(Deserialize)]
struct VerboseJson {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    detected_language: Option<String>,
    #[serde(default)]
    detected_language_probability: Option<f32>,
    #[serde(default)]
    segments: Vec<Segment>,
}

impl WhisperServer {
    pub fn new(cfg: WhisperServerConfig) -> Self {
        // no_proxy: a system proxy (VPN clients, corporate settings) must never sit
        // between the app and its own local engine.
        let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(65)).build().expect("http client");
        Self {
            cfg,
            inner: Arc::new(Mutex::new(Inner { child: None, status: EngineStatus::Missing, message: None, warm_ms: None, gpu_active: false, stderr_tail: Default::default() })),
            http,
        }
    }

    pub fn config(&self) -> &WhisperServerConfig {
        &self.cfg
    }

    fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.cfg.port)
    }

    /// Spawn the process and wait until the model answers a tiny request.
    pub async fn start(&self) -> Result<(), AsrError> {
        if !self.cfg.exe.exists() {
            self.set(EngineStatus::Missing, Some("whisper-server.exe missing".into()));
            return Err(AsrError::NotReady("runtime missing".into()));
        }
        if !self.cfg.model_path.exists() {
            self.set(EngineStatus::Missing, Some(format!("model file missing: {}", self.cfg.model_path.display())));
            return Err(AsrError::NotReady("model missing".into()));
        }
        self.stop().await;
        self.set(EngineStatus::Starting, None);
        let started = Instant::now();

        // On the processor, run a copy of the engine that has no graphics
        // part in its folder. `--no-gpu` alone is not enough: the engine loads
        // every backend it finds next to it before it reads that switch, and
        // the Vulkan one asks the graphics driver about its cards on the way
        // in. An old driver that falls over there takes the engine with it,
        // before it prints a single line. Report of 2 December 2026: a laptop
        // with a Radeon R5 M430 got exit 0xc0000409 on the card and on the
        // processor alike, from 11 November on, and 29 dictations wrote nothing.
        let exe = if self.cfg.use_gpu { self.cfg.exe.clone() } else { cpu_only_exe(&self.cfg.exe) };
        let mut child = match self.spawn(&exe) {
            Ok(c) => c,
            // Some security software refuses programs that live under the
            // user's AppData. The full engine in the install folder ran there
            // before this copy existed, so it gets the next try.
            Err(e) if exe != self.cfg.exe => {
                tracing::warn!("processor engine copy did not start ({e}), using the full engine");
                self.spawn(&self.cfg.exe).map_err(|e| {
                    self.set(EngineStatus::Failed, Some(format!("cannot start whisper-server: {e}")));
                    AsrError::NotReady(e.to_string())
                })?
            }
            Err(e) => {
                self.set(EngineStatus::Failed, Some(format!("cannot start whisper-server: {e}")));
                return Err(AsrError::NotReady(e.to_string()));
            }
        };

        #[cfg(windows)]
        if let Some(pid) = child.id() {
            crate::jobobject::assign_to_app_job(pid);
        }
        self.drain_and_keep(&mut child);
        self.inner.lock().child = Some(child);
        self.wait_until_ready(started).await
    }

    fn spawn(&self, exe: &Path) -> std::io::Result<tokio::process::Child> {
        let mut cmd = tokio::process::Command::new(exe);
        cmd.arg("-m")
            .arg(&self.cfg.model_path)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(self.cfg.port.to_string())
            .arg("-t")
            .arg(self.cfg.threads.to_string())
            .arg("-l")
            .arg("auto")
            .arg("--no-timestamps")
            .arg("--suppress-nst")
            .arg("--flash-attn")
            .arg("--inference-path")
            .arg("/inference");
        if !self.cfg.use_gpu {
            cmd.arg("--no-gpu");
        }
        if let Some(vad) = &self.cfg.vad_model {
            if vad.exists() {
                cmd.arg("--vad").arg("--vad-model").arg(vad).arg("--vad-threshold").arg("0.5");
            }
        }
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.kill_on_drop(true);
        // Linux has no job object: the kernel kills the engine when this
        // program dies, so no whisper-server is left holding the card.
        #[cfg(target_os = "linux")]
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }

        cmd.spawn()
    }

    /// Drain the engine's stderr into the log and the report tail, and its
    /// stdout into the log; also detect graphics card use.
    fn drain_and_keep(&self, child: &mut tokio::process::Child) {
        let inner = self.inner.clone();
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                use tokio::io::AsyncBufReadExt;
                let mut lines = tokio::io::BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    // Only the start-up lines are kept. Once the engine is
                    // ready it may print what it heard, and a report never
                    // carries dictated text.
                    {
                        let mut g = inner.lock();
                        if g.status != EngineStatus::Ready {
                            if g.stderr_tail.len() >= STDERR_TAIL {
                                g.stderr_tail.pop_front();
                            }
                            g.stderr_tail.push_back(line.clone());
                        }
                    }
                    if (line.contains("CUDA") || line.contains("Vulkan")) && (line.contains("found") || line.contains("Device") || line.contains("device")) {
                        inner.lock().gpu_active = true;
                    }
                    if line.contains("error") || line.contains("failed") {
                        tracing::warn!(target: "whisper-server", "{line}");
                    } else if line.contains("listening") || line.contains("CUDA") || line.contains("Vulkan") || line.contains("model size") || line.contains("backend") {
                        tracing::info!(target: "whisper-server", "{line}");
                    } else {
                        tracing::debug!(target: "whisper-server", "{line}");
                    }
                }
            });
        }
        if let Some(stdout) = child.stdout.take() {
            tokio::spawn(async move {
                use tokio::io::AsyncBufReadExt;
                let mut lines = tokio::io::BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if !line.trim().is_empty() {
                        tracing::info!(target: "whisper-server", "{line}");
                    }
                }
            });
        }
    }

    /// Wait for the port, then warm the model with 0.5 s of silence.
    async fn wait_until_ready(&self, started: Instant) -> Result<(), AsrError> {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            if Instant::now() > deadline {
                self.set(EngineStatus::Failed, Some("whisper-server did not become ready in 120 s".into()));
                self.stop().await;
                return Err(AsrError::NotReady("timeout".into()));
            }
            let exited: Option<String> = {
                let mut g = self.inner.lock();
                match g.child.as_mut() {
                    Some(child) => match child.try_wait() {
                        Ok(Some(status)) => Some(status.to_string()),
                        _ => None,
                    },
                    None => None,
                }
            };
            if let Some(status) = exited {
                self.set(EngineStatus::Failed, Some(format!("whisper-server exited early ({status})")));
                // The code goes into the error too: the log line "engine start
                // failed" is what a report shows, and on 14 November 2026 it
                // read "process exited" with the reason left out.
                return Err(AsrError::NotReady(format!("process exited ({status})")));
            }
            if tokio::net::TcpStream::connect(("127.0.0.1", self.cfg.port)).await.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        let silence = crate::audio::encode_wav(&vec![0.0f32; 8000]);
        let warm = self
            .transcribe(TranscriptionRequest { wav: silence, language: "en".into(), prompt: None, beam_size: 1, vad: false })
            .await;
        match warm {
            Ok(_) => {
                let ms = started.elapsed().as_millis() as u64;
                {
                    let mut g = self.inner.lock();
                    g.status = EngineStatus::Ready;
                    g.message = None;
                    g.warm_ms = Some(ms);
                }
                tracing::info!("whisper-server ready in {ms} ms (model {})", self.cfg.model_id);
                crate::journal::info(
                    "engine.ready",
                    serde_json::json!({ "backend": self.cfg.backend, "model": self.cfg.model_id, "warm_ms": ms }),
                );
                Ok(())
            }
            Err(e) => {
                self.set(EngineStatus::Failed, Some(format!("warm-up failed: {e}")));
                Err(e)
            }
        }
    }

    /// Half a second of silence with the speech check off: with it on, the
    /// silence never reaches the model and brings nothing back (measured on
    /// 23 December 2026: 1 -> 4 MB against 1 -> 63 MB, for 270 ms). Only on a
    /// graphics card: on the processor the same silence takes seconds and
    /// would stand in front of the user's own words.
    pub async fn wake_if_asleep(&self) {
        let ram = self.pid().and_then(crate::resident::ram_now_mb);
        if !self.cfg.use_gpu || !self.is_ready() || !crate::resident::engine_is_asleep(ram) {
            return;
        }
        let t = Instant::now();
        let silence = crate::audio::encode_wav(&vec![0.0f32; 8000]);
        let woke = self
            .transcribe(TranscriptionRequest { wav: silence, language: "en".into(), prompt: None, beam_size: 1, vad: false })
            .await;
        let now = self.pid().and_then(crate::resident::ram_now_mb);
        match woke {
            Ok(_) => tracing::info!("speech engine awake in {} ms ({} -> {} MB)", t.elapsed().as_millis(), ram.unwrap_or(0), now.unwrap_or(0)),
            Err(e) => tracing::warn!("speech engine could not be woken early: {e}"),
        }
    }

    pub async fn stop(&self) {
        let child = self.inner.lock().child.take();
        if let Some(mut c) = child {
            let _ = c.kill().await;
            let _ = c.wait().await;
        }
        let mut g = self.inner.lock();
        if g.status != EngineStatus::Missing {
            g.status = EngineStatus::Stopped;
        }
    }

    pub fn is_ready(&self) -> bool {
        self.inner.lock().status == EngineStatus::Ready
    }

    /// The child's process id, so its graphics memory can be read. The model
    /// lives in this process, not in ours, so "is the model still on the card"
    /// is a question about this number.
    pub fn pid(&self) -> Option<u32> {
        self.inner.lock().child.as_ref().and_then(|c| c.id())
    }

    /// True when the child process is still alive.
    pub fn is_alive(&self) -> bool {
        let mut g = self.inner.lock();
        match g.child.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }

    /// The engine's last stderr lines, oldest first.
    pub fn stderr_tail(&self) -> Vec<String> {
        self.inner.lock().stderr_tail.iter().cloned().collect()
    }

    fn set(&self, status: EngineStatus, message: Option<String>) {
        let mut g = self.inner.lock();
        g.status = status;
        g.message = message;
    }
}

/// How the engine's voice filter treats the pauses inside a piece. By default
/// it cuts out every pause over 100 ms and leaves 30 ms around each stretch of
/// speech, and it took up to 62% out of a piece. The words then ran into each
/// other, and where somebody says a phrase twice the engine skipped from the
/// first time to the second. With these it removes only a pause of a second or
/// more. Measured on 24 December 2026 (docs/QUESTION-RULES.md has no part in
/// this; the numbers are in the commit).
const VAD_PAUSES: [(&str, &str); 2] = [("vad_min_silence_duration_ms", "1000"), ("vad_speech_pad_ms", "300")];

#[async_trait::async_trait]
impl TranscriptionProvider for WhisperServer {
    fn name(&self) -> &'static str {
        "whisper_local"
    }

    async fn transcribe(&self, req: TranscriptionRequest) -> Result<TranscriptionResult, AsrError> {
        let started = Instant::now();
        let wav_len = req.wav.len();
        let file = reqwest::multipart::Part::bytes(req.wav)
            .file_name("audio.wav")
            .mime_str("audio/wav")
            .map_err(|e| AsrError::Request(e.to_string()))?;
        let mut form = reqwest::multipart::Form::new()
            .part("file", file)
            // "verbose_json" carries the language the engine decided it heard,
            // which the language lock needs and plain "json" leaves out. The
            // language probabilities stay off: they are an extra detection pass,
            // and on audio that VAD emptied that pass looks up language id -2 and
            // kills the server. Without them the reply costs the same as "json"
            // and silence comes back as empty text labelled English (both
            // measured on 17 September 2026 against a second server).
            .text("response_format", "verbose_json")
            .text("no_language_probabilities", "true")
            .text("temperature", "0.0")
            .text("temperature_inc", "0.2")
            .text("no_timestamps", "true")
            .text("suppress_non_speech", "true")
            .text("language", req.language.clone())
            .text("vad", if req.vad { "true" } else { "false" })
            .text("beam_size", req.beam_size.max(1).to_string());
        if req.vad {
            for (name, value) in VAD_PAUSES {
                form = form.text(name, value);
            }
        }
        if let Some(p) = req.prompt.filter(|p| !p.trim().is_empty()) {
            form = form.text("prompt", p);
        }
        // Inference time grows with the recording, and how fast depends entirely
        // on the machine. Measured on an RTX 3070 with large-v3-q5_0: about
        // 0.09 s per second of audio. A machine with no usable graphics card
        // runs the same model at 1 to 3 s per audio second, thirty times slower,
        // and the old half-a-second budget killed every dictation over about
        // forty seconds there and threw the words away with it.
        //
        // Four seconds per audio second covers the slow case with room to spare.
        // A fast machine never reaches it, so nobody waits longer than before
        // for anything that was going to work.
        let audio_secs = wav_len as u64 / 32_000;
        let timeout = Duration::from_secs((30 + audio_secs * 4).max(120));
        let resp = self
            .http
            .post(format!("{}/inference", self.base_url()))
            .timeout(timeout)
            .multipart(form)
            .send()
            .await
            .map_err(|e| AsrError::Request(format!("{e} (cause: {:?})", std::error::Error::source(&e).map(|s| s.to_string()))))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| AsrError::Request(e.to_string()))?;
        if !status.is_success() {
            return Err(AsrError::Request(format!("HTTP {status}: {}", body.chars().take(200).collect::<String>())));
        }
        let parsed: VerboseJson = serde_json::from_str(&body).map_err(|e| AsrError::BadResponse(format!("{e}: {}", body.chars().take(200).collect::<String>())))?;
        let text = if parsed.text.trim().is_empty() {
            parsed.segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("")
        } else {
            parsed.text
        };
        let no_speech = parsed.segments.iter().filter_map(|s| s.no_speech_prob).fold(None, |m: Option<f32>, v| Some(m.map_or(v, |x| x.max(v))));
        let lang = parsed.detected_language.or(parsed.language);
        Ok(TranscriptionResult {
            text: text.trim().to_string(),
            detected_language: lang.map(normalize_lang),
            language_probability: parsed.detected_language_probability,
            no_speech_prob: no_speech,
            engine: "whisper_local".into(),
            model: self.cfg.model_id.clone(),
            inference_ms: started.elapsed().as_millis() as u64,
        })
    }

    fn info(&self) -> EngineInfo {
        let g = self.inner.lock();
        EngineInfo {
            status: g.status.clone(),
            provider: "whisper_local".into(),
            model_id: self.cfg.model_id.clone(),
            gpu: self.cfg.use_gpu && g.gpu_active,
            message: g.message.clone(),
            warm_ms: g.warm_ms,
            backend: if self.cfg.use_gpu { self.cfg.backend.clone() } else { "cpu".into() },
        }
    }
}

/// whisper.cpp reports full names ("greek", "english"); the app uses ISO codes.
fn normalize_lang(s: String) -> String {
    crate::languages::code_from_name(&s)
}

/// Locate whisper-server.exe: the app runtime dir first, then a dev checkout.
/// Any engine at all, for "is the runtime installed" checks.
pub fn find_runtime_exe() -> Option<PathBuf> {
    find_runtime_exe_for("vulkan").or_else(|| find_runtime_exe_for("cuda"))
}

/// The engine build for a backend: "vulkan" (works on AMD, Intel and NVIDIA,
/// 54 MB), "cuda" (NVIDIA only, 1.1 GB) or "cpu" (either build with the GPU
/// switched off). Installer copies first, then the developer checkout.
pub fn find_runtime_exe_for(backend: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let bundled = crate::paths::bundled_dir().cloned();
    let vendor = dev_vendor_dir();
    let vulkan_dirs = |c: &mut Vec<PathBuf>| {
        if let Some(b) = &bundled {
            c.push(b.join("engine-vulkan"));
        }
        c.push(vendor.parent().map(|p| p.join("whisper-vulkan")).unwrap_or_default());
    };
    let cuda_dirs = |c: &mut Vec<PathBuf>| {
        c.push(crate::paths::whisper_runtime_dir());
        if let Some(b) = &bundled {
            c.push(b.join("engine-cuda"));
            c.push(b.join("engine"));
        }
        c.push(vendor.join("Release"));
    };
    match backend {
        "cuda" => cuda_dirs(&mut candidates),
        "vulkan" => vulkan_dirs(&mut candidates),
        _ => {
            vulkan_dirs(&mut candidates);
            cuda_dirs(&mut candidates);
        }
    }
    candidates.into_iter().map(|d| d.join(SERVER_EXE)).find(|p| p.exists())
}

/// The graphics backends the engine would load from its own folder. Left out
/// of the processor copy so that nothing talks to a graphics driver there.
fn is_gpu_backend(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    // Linux names its libraries libggml-vulkan.so.
    let n = n.strip_prefix("lib").unwrap_or(&n);
    ["ggml-vulkan", "ggml-cuda", "ggml-hip", "ggml-opencl", "ggml-sycl", "ggml-metal", "ggml-musa"].iter().any(|p| n.starts_with(p))
}

/// The engine to start for a run on the processor: a copy of its folder
/// without the graphics backends, kept under the app's own runtime folder.
/// When the folder has no graphics backend in it, or the copy cannot be made,
/// the original is used, which is what every version before 0.9.24 did.
pub fn cpu_only_exe(exe: &Path) -> PathBuf {
    let Some(src) = exe.parent() else { return exe.to_path_buf() };
    let Some(name) = exe.file_name() else { return exe.to_path_buf() };
    let has_gpu_part = std::fs::read_dir(src)
        .map(|it| it.flatten().any(|e| is_gpu_backend(&e.file_name().to_string_lossy())))
        .unwrap_or(false);
    if !has_gpu_part {
        return exe.to_path_buf();
    }
    let dest = crate::paths::runtime_dir().join("engine-cpu");
    match mirror_without_gpu(src, &dest) {
        Ok(copied) => {
            if copied > 0 {
                tracing::info!("processor engine: copied {copied} file(s) to {}", dest.display());
            }
            dest.join(name)
        }
        Err(e) => {
            tracing::warn!("processor engine copy failed, using the full engine: {e}");
            exe.to_path_buf()
        }
    }
}

/// Copy every file of `src` except the graphics backends into `dest`, skipping
/// files already there with the same size and time, and removing any graphics
/// backend left in `dest`. Returns how many files were copied.
fn mirror_without_gpu(src: &Path, dest: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(dest)?;
    let mut copied = 0;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        let fname = entry.file_name();
        if !meta.is_file() || is_gpu_backend(&fname.to_string_lossy()) {
            continue;
        }
        let target = dest.join(&fname);
        let same = std::fs::metadata(&target)
            .map(|t| t.len() == meta.len() && t.modified().ok() == meta.modified().ok())
            .unwrap_or(false);
        if !same {
            std::fs::copy(entry.path(), &target)?;
            // Windows keeps the time on a copy; elsewhere it is set here, so
            // the next start sees the same file and copies nothing.
            if let Ok(m) = meta.modified() {
                let _ = std::fs::File::options().write(true).open(&target).and_then(|f| f.set_modified(m));
            }
            copied += 1;
        }
    }
    // Anything the source no longer has goes, graphics backends included. A
    // processor variant an update dropped would otherwise still be picked by
    // the loader and run against the new ggml.dll.
    for entry in std::fs::read_dir(dest)?.flatten() {
        let fname = entry.file_name();
        if is_gpu_backend(&fname.to_string_lossy()) || !src.join(&fname).is_file() {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(copied)
}

/// The engine file name: whisper-server.exe on Windows, whisper-server elsewhere.
pub const SERVER_EXE: &str = if cfg!(windows) { "whisper-server.exe" } else { "whisper-server" };

pub fn dev_vendor_dir() -> PathBuf {
    // <repo>/src-tauri -> <repo>/vendor/whisper
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().map(|p| p.join("vendor").join("whisper")).unwrap_or_else(|| PathBuf::from("vendor/whisper"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_verbose_json() {
        let body = r#"{"text":" Γεια σου κόσμε.","language":"greek","segments":[{"text":" Γεια σου κόσμε.","no_speech_prob":0.02}]}"#;
        let p: VerboseJson = serde_json::from_str(body).unwrap();
        assert_eq!(p.segments.len(), 1);
        assert_eq!(normalize_lang(p.language.unwrap()), "el");
    }

    #[test]
    fn processor_copy_leaves_the_graphics_backends_out() {
        let base = std::env::temp_dir().join(format!("fyf-cpu-mirror-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("engine-vulkan");
        let dest = base.join("engine-cpu");
        std::fs::create_dir_all(&src).unwrap();
        for f in ["whisper-server.exe", "whisper.dll", "ggml.dll", "ggml-base.dll", "ggml-cpu-haswell.dll", "ggml-vulkan.dll", "GGML-CUDA.dll"] {
            std::fs::write(src.join(f), f.as_bytes()).unwrap();
        }
        // A graphics backend left in the copy by anything earlier goes too.
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("ggml-vulkan.dll"), b"old").unwrap();

        assert_eq!(mirror_without_gpu(&src, &dest).unwrap(), 5);
        let mut names: Vec<String> = std::fs::read_dir(&dest).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["ggml-base.dll", "ggml-cpu-haswell.dll", "ggml.dll", "whisper-server.exe", "whisper.dll"]);
        assert!(is_gpu_backend("libggml-vulkan.so") && !is_gpu_backend("libggml-cpu-haswell.so"));
        // An update that stops shipping a processor variant: the copy drops it.
        std::fs::remove_file(src.join("ggml-cpu-haswell.dll")).unwrap();
        assert_eq!(mirror_without_gpu(&src, &dest).unwrap(), 0);
        assert!(!dest.join("ggml-cpu-haswell.dll").exists());
        // Nothing changed: the second start copies nothing.
        assert_eq!(mirror_without_gpu(&src, &dest).unwrap(), 0);
        // An update replaced a file: only that one is copied again.
        std::fs::write(src.join("whisper.dll"), b"a newer and longer whisper").unwrap();
        assert_eq!(mirror_without_gpu(&src, &dest).unwrap(), 1);
        assert_eq!(std::fs::read(dest.join("whisper.dll")).unwrap(), b"a newer and longer whisper");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn engine_without_graphics_backend_is_used_as_it_is() {
        let base = std::env::temp_dir().join(format!("fyf-cpu-plain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let exe = base.join(SERVER_EXE);
        std::fs::write(&exe, b"x").unwrap();
        std::fs::write(base.join("ggml-cpu-x64.dll"), b"x").unwrap();
        assert_eq!(cpu_only_exe(&exe), exe);
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    /// Manual check against a whisper-server started by hand on port 47555.
    /// Run: cargo test live_inference -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_inference() {
        let cfg = WhisperServerConfig {
            exe: PathBuf::from("x"),
            model_path: PathBuf::from("x"),
            model_id: "manual".into(),
            vad_model: None,
            backend: "cuda".into(),
            use_gpu: true,
            threads: 8,
            port: 47555,
        };
        let s = WhisperServer::new(cfg);
        let silence = crate::audio::encode_wav(&vec![0.0f32; 8000]);
        let r = s.transcribe(TranscriptionRequest { wav: silence.clone(), language: "en".into(), prompt: None, beam_size: 1, vad: false }).await;
        println!("silence -> {r:?}");
        // Silence that VAD empties, in auto: the request that used to kill the
        // server when the reply carried language probabilities.
        let r = s.transcribe(TranscriptionRequest { wav: silence, language: "auto".into(), prompt: None, beam_size: 5, vad: true }).await;
        println!("silence, vad, auto -> {r:?}");
        assert!(r.is_ok(), "the server must survive audio that VAD empties");
        let wav = std::fs::read("C:/Claude Projects/lalia/eval/corpus/el-01.wav").unwrap();
        let r = s.transcribe(TranscriptionRequest { wav, language: "el".into(), prompt: None, beam_size: 5, vad: true }).await;
        println!("el-01 -> {r:?}");
        assert!(r.is_ok());
    }
}
