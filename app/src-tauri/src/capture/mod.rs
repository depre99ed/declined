//! Partage d'écran sans le sélecteur d'Edge : notre liste, notre capture (Windows.Graphics.Capture), et des images
//! remises à la page dans une mémoire partagée, sans les recopier par messages.
//!
//! La carte graphique met chaque image à la bonne taille et au format NV12 ; la page n'a plus qu'à l'encoder.

mod sound;
pub mod sources;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Environment12, ICoreWebView2SharedBuffer, ICoreWebView2_17, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_WRITE};
use windows::core::{Interface, Result, HSTRING};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

/// Trois images d'avance : une en écriture, une en lecture, une en route.
const SLOTS: usize = 3;
const HEAD: usize = 64;
const MAX: (u32, u32) = (2560, 1440);
/// NV12 : un octet et demi par point. Un écran vertical garde la même surface.
const SLOT: usize = (MAX.0 * MAX.1 * 3 / 2) as usize;

/// Message envoyé à la page : [place, largeur, hauteur], ou [`END`, 0, 0] quand la source a disparu, ou encore
/// [`END`, 1, code Windows] quand la capture a échoué pour de bon.
type Tick = [u32; 3];
const END: u32 = 999;
/// Écran immobile : une image par seconde suffit.
const STILL: Duration = Duration::from_secs(1);
/// Un jeu qui se lance peut figer la page un bon moment : elle n'est perdue qu'après une minute.
const GONE_AFTER: Duration = Duration::from_secs(60);
/// Lancer un jeu en plein écran change la définition de l'écran et peut faire décrocher la carte graphique : on
/// recommence la capture aussi longtemps avant d'abandonner.
const INSIST: Duration = Duration::from_secs(30);

struct Running {
    /// Numéro donné par la page : arrêter un ancien partage ne touche pas au suivant.
    take: u32,
    stop: Arc<AtomicBool>,
    /// Largeur, hauteur et images par seconde demandées, changeables en route.
    want: Arc<[AtomicU32; 3]>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// Mémoire partagée avec la page. Créée et rendue sur le fil de l'interface, écrite par celui de la capture.
struct Shared {
    com: Option<ICoreWebView2SharedBuffer>,
    at: *mut u8,
    /// Programme qui affiche la page, et qui joue donc tous nos sons.
    engine: u32,
}
// SAFETY: l'objet COM n'est touché que sur le fil de l'interface (création, `release`) ; `at` n'est écrit que par la
// capture, dans des places que la page a rendues.
unsafe impl Send for Shared {}

impl Shared {
    fn create(w: &WebviewWindow, take: u32) -> std::result::Result<Shared, String> {
        let (tx, rx) = mpsc::channel();
        w.with_webview(move |v| {
            let make = || -> Result<Shared> {
                // SAFETY: sur le fil de l'interface, comme WebView2 l'exige.
                unsafe {
                    let env: ICoreWebView2Environment12 = v.environment().cast()?;
                    let page: ICoreWebView2_17 = v.controller().CoreWebView2()?.cast()?;
                    let com = env.CreateSharedBuffer((HEAD + SLOTS * SLOT) as u64)?;
                    let mut at = std::ptr::null_mut();
                    com.Buffer(&mut at)?;
                    std::ptr::write_bytes(at, 0, HEAD);
                    let mut engine = 0;
                    page.BrowserProcessId(&mut engine)?;
                    page.PostSharedBufferToScript(&com, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_WRITE, &HSTRING::from(format!(r#"{{"for":"capture","take":{take}}}"#)))?;
                    Ok(Shared { com: Some(com), at, engine })
                }
            };
            let _ = tx.send(make().map_err(|e| e.message()));
        })
        .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "La page ne répond pas.".to_string())?
    }

    fn release(mut self, w: &WebviewWindow) {
        let com = self.com.take();
        let gone = Shared { com, at: std::ptr::null_mut(), engine: 0 };
        let _ = w.with_webview(move |_| {
            let gone = gone;
            if let Some(c) = &gone.com {
                // SAFETY: fil de l'interface ; plus personne n'écrit.
                let _ = unsafe { c.Close() };
            }
        });
    }

    fn free(&self) -> Option<usize> {
        // SAFETY: les premiers octets de la mémoire sont les drapeaux, 0 : la page a fini de lire.
        (0..SLOTS).find(|i| unsafe { self.at.cast::<u32>().add(*i).read_volatile() } == 0)
    }

    /// Copie une image NV12 ligne par ligne dans une place libre.
    ///
    /// # Safety
    /// `src` doit couvrir `pitch` × (`h` + `h` / 2) octets.
    unsafe fn put(&self, slot: usize, src: *const u8, pitch: usize, w: usize, h: usize) {
        debug_assert!(w * h * 3 / 2 <= SLOT);
        unsafe {
            let to = self.at.add(HEAD + slot * SLOT);
            for y in 0..h + h / 2 {
                std::ptr::copy_nonoverlapping(src.add(y * pitch), to.add(y * w), w);
            }
            std::sync::atomic::fence(Ordering::Release);
            self.at.cast::<u32>().add(slot).write_volatile(1);
        }
    }
}

/// Taille d'envoi : les proportions de la source, dans le cadre demandé, tourné si elle est verticale.
fn fit(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let (mw, mh) = if h > w { (max_h, max_w) } else { (max_w, max_h) };
    let k = (mw as f64 / w as f64).min(mh as f64 / h as f64).min(1.0);
    let even = |v: u32| (((v as f64 * k / 2.0).floor() as u32) * 2).max(16);
    (even(w), even(h))
}

/// Mise à l'échelle et passage en NV12 par la carte graphique, pour une taille d'entrée et de sortie données.
struct Scaler {
    video: ID3D11VideoDevice,
    vctx: ID3D11VideoContext1,
    ctx: ID3D11DeviceContext,
    list: ID3D11VideoProcessorEnumerator,
    proc_: ID3D11VideoProcessor,
    out: ID3D11Texture2D,
    view: ID3D11VideoProcessorOutputView,
    staging: ID3D11Texture2D,
    from: (u32, u32),
    to: (u32, u32),
}

impl Scaler {
    fn new(dev: &ID3D11Device, ctx: &ID3D11DeviceContext, from: (u32, u32), to: (u32, u32), fps: u32) -> Result<Scaler> {
        // SAFETY: appels Direct3D ordinaires, structures complètes.
        unsafe {
            let (video, vctx): (ID3D11VideoDevice, ID3D11VideoContext1) = (dev.cast()?, ctx.cast()?);
            let rate = DXGI_RATIONAL { Numerator: fps, Denominator: 1 };
            let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: rate, InputWidth: from.0, InputHeight: from.1, OutputFrameRate: rate, OutputWidth: to.0, OutputHeight: to.1, Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL };
            let list = video.CreateVideoProcessorEnumerator(&desc)?;
            let proc_ = video.CreateVideoProcessor(&list, 0)?;
            let texture = |usage, bind: u32, cpu: u32| -> Result<ID3D11Texture2D> {
                let d = D3D11_TEXTURE2D_DESC { Width: to.0, Height: to.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_NV12, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: usage, BindFlags: bind, CPUAccessFlags: cpu, MiscFlags: 0 };
                let mut t = None;
                dev.CreateTexture2D(&d, None, Some(&mut t))?;
                t.ok_or_else(windows::core::Error::empty)
            };
            let out = texture(D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 as u32, 0)?;
            let staging = texture(D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32)?;
            let mut view = None;
            video.CreateVideoProcessorOutputView(&out, &list, &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() }, Some(&mut view))?;
            vctx.VideoProcessorSetStreamColorSpace1(&proc_, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            vctx.VideoProcessorSetOutputColorSpace1(&proc_, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            // Sans les « améliorations » du pilote : l'image de l'écran, telle quelle.
            vctx.VideoProcessorSetStreamAutoProcessingMode(&proc_, 0, false);
            Ok(Scaler { video, vctx, ctx: ctx.clone(), list, proc_, out, view: view.ok_or_else(windows::core::Error::empty)?, staging, from, to })
        }
    }

    fn run(&self, src: &ID3D11Texture2D, shared: &Shared, slot: usize) -> Result<()> {
        // SAFETY: mêmes objets, même appareil ; la texture lue est rendue avant de sortir.
        unsafe {
            let mut input = None;
            self.video.CreateVideoProcessorInputView(src, &self.list, &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() }, Some(&mut input))?;
            // La texture peut dépasser le contenu (fenêtre qui vient de rétrécir).
            let seen = RECT { left: 0, top: 0, right: self.from.0 as i32, bottom: self.from.1 as i32 };
            self.vctx.VideoProcessorSetStreamSourceRect(&self.proc_, 0, true, Some(&seen));
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: std::mem::ManuallyDrop::new(input), ..Default::default() };
            let r = self.vctx.VideoProcessorBlt(&self.proc_, &self.view, 0, std::slice::from_ref(&stream));
            std::mem::ManuallyDrop::drop(&mut stream.pInputSurface);
            r?;
            self.ctx.CopyResource(&self.staging, &self.out);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            shared.put(slot, m.pData.cast(), m.RowPitch as usize, self.to.0 as usize, self.to.1 as usize);
            self.ctx.Unmap(&self.staging, 0);
            Ok(())
        }
    }
}

/// Pourquoi une prise s'est terminée sans erreur.
enum After {
    /// Partage arrêté, ou page partie.
    Stopped,
    /// La fenêtre s'est fermée, ou l'écran a été débranché.
    Gone,
    /// L'écran vient de changer (définition, plein écran d'un jeu) : reprendre la capture à neuf.
    Again,
}

/// Filme jusqu'à l'arrêt demandé, en reprenant tout seul après un changement d'écran ou une panne passagère.
fn film(id: &str, target: sources::Target, shared: &Shared, stop: &AtomicBool, want: &[AtomicU32; 3], tick: &Channel<Tick>, on_ready: impl FnOnce()) -> Result<()> {
    let screen = sources::screen_name(&target);
    let mut ready = Some(on_ready);
    let mut target = Some(target);
    let begun = Instant::now();
    let mut good = Instant::now();
    let mut pannes = pannes();
    while !stop.load(Ordering::Relaxed) {
        let r = match &target {
            Some(t) => shoot(t, shared, stop, want, tick, &mut ready, &mut good, begun, &mut pannes),
            None => Ok(After::Again),
        };
        match r {
            Ok(After::Stopped) => return Ok(()),
            Ok(After::Gone) => {
                let _ = tick.send([END, 0, 0]);
                return Ok(());
            }
            Ok(After::Again) if target.is_none() && good.elapsed() > INSIST => {
                let _ = tick.send([END, 0, 0]);
                return Ok(());
            }
            // Refusé d'emblée, ou en panne depuis trop longtemps.
            Err(e) if ready.is_some() || good.elapsed() > INSIST => return Err(e),
            Ok(After::Again) => {}
            Err(e) => {
                tracing::warn!("capture interrompue, on reprend : {}", e.message());
                if cfg!(debug_assertions) {
                    eprintln!("CAPTURE interrompue à {} ms, on reprend", begun.elapsed().as_millis());
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
        // Windows peut renuméroter l'écran quand sa définition change : on le retrouve par son nom.
        target = match &screen {
            Some(name) => sources::screen_named(name),
            None => sources::still_there(id),
        };
        if target.is_none() && screen.is_none() {
            let _ = tick.send([END, 0, 0]);
            return Ok(());
        }
    }
    Ok(())
}

/// Pannes provoquées pour les essais (compilations de développement seulement) : instants en millisecondes.
fn pannes() -> Vec<u64> {
    if !cfg!(debug_assertions) {
        return vec![];
    }
    std::env::var("DECLINED_PANNES").unwrap_or_default().split(',').filter_map(|n| n.parse().ok()).collect()
}

/// Une prise : une session de capture, du début à l'arrêt, au changement d'écran ou à l'erreur.
#[allow(clippy::too_many_arguments)]
fn shoot(target: &sources::Target, shared: &Shared, stop: &AtomicBool, want: &[AtomicU32; 3], tick: &Channel<Tick>, on_ready: &mut Option<impl FnOnce()>, good: &mut Instant, begun: Instant, pannes: &mut Vec<u64>) -> Result<After> {
    // SAFETY: appels Direct3D et WinRT ordinaires, sur ce seul fil.
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let (item, window): (GraphicsCaptureItem, Option<HWND>) = match target {
            sources::Target::Screen(m) => (interop.CreateForMonitor(*m)?, None),
            sources::Target::Window(w) => (interop.CreateForWindow(*w)?, Some(*w)),
        };
        let (mut dev, mut ctx) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
        let (dev, ctx) = (dev.ok_or_else(windows::core::Error::empty)?, ctx.ok_or_else(windows::core::Error::empty)?);
        let _ = dev.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;
        let mut size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 3, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsBorderRequired(false); // pas de cadre jaune, quand Windows le permet
        let _ = session.SetIsCursorCaptureEnabled(true);
        // Sans cela, un écran à 100 Hz ne donne que 50 images par seconde.
        let _ = session.SetMinUpdateInterval(Duration::from_millis(1).into());
        let closed = Arc::new(AtomicBool::new(false));
        let c = closed.clone();
        let _ = item.Closed(&TypedEventHandler::new(move |_, _| {
            c.store(true, Ordering::Relaxed);
            Ok(())
        }));
        session.StartCapture()?;
        if let Some(f) = on_ready.take() {
            f();
        }
        let look = sources::look(target);
        let mut looked = Instant::now();

        let mut scaler: Option<Scaler> = None;
        let mut due = Instant::now();
        // Dernière image, renvoyée de temps en temps quand rien ne bouge : qui arrive en route voit aussitôt l'écran.
        let mut last: Option<Direct3D11CaptureFrame> = None;
        let mut sent = Instant::now();
        let r = (|| -> Result<After> {
            while !stop.load(Ordering::Relaxed) {
                let (mw, mh, fps) = (want[0].load(Ordering::Relaxed), want[1].load(Ordering::Relaxed), want[2].load(Ordering::Relaxed).clamp(1, 60));
                let period = Duration::from_secs_f64(1.0 / fps as f64);
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                if window.is_some_and(|w| !IsWindow(Some(w)).as_bool()) {
                    return Ok(After::Gone);
                }
                if pannes.first().is_some_and(|p| begun.elapsed().as_millis() as u64 > *p) {
                    pannes.remove(0);
                    return Err(windows::Win32::Foundation::E_FAIL.into());
                }
                if closed.load(Ordering::Relaxed) {
                    return Ok(After::Again);
                }
                if looked.elapsed() > Duration::from_millis(500) {
                    looked = Instant::now();
                    if sources::look(target) != look {
                        return Ok(After::Again);
                    }
                }
                // La plus récente seulement.
                let mut fresh = false;
                while let Ok(f) = pool.TryGetNextFrame() {
                    last = Some(f);
                    fresh = true;
                }
                let Some(frame) = last.as_ref() else {
                    due = Instant::now() + Duration::from_millis(5);
                    continue;
                };
                if !fresh && sent.elapsed() < STILL {
                    // L'image attendue arrive d'un instant à l'autre, sauf si plus rien ne bouge.
                    due = Instant::now() + if sent.elapsed() < Duration::from_millis(200) { Duration::from_millis(3) } else { period };
                    continue;
                }
                // Un léger retard se rattrape, un long non.
                due = (due + period).max(Instant::now() - period);
                let now = frame.ContentSize()?;
                if now.Width < 2 || now.Height < 2 {
                    last = None;
                    continue; // fenêtre réduite
                }
                if now != size {
                    size = now;
                    last = None;
                    pool.Recreate(&winrt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 3, size)?;
                    continue;
                }
                let Some(slot) = shared.free() else {
                    // La page est en retard : on saute cette image. Muette trop longtemps (rechargée, fermée) : on arrête.
                    if sent.elapsed() > GONE_AFTER {
                        return Ok(After::Gone);
                    }
                    continue;
                };
                let from = (size.Width as u32, size.Height as u32);
                let to = fit(from.0, from.1, mw, mh);
                if scaler.as_ref().is_none_or(|s| s.from != from || s.to != to) {
                    scaler = Some(Scaler::new(&dev, &ctx, from, to, fps)?);
                }
                let tex: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
                scaler.as_ref().expect("juste créé").run(&tex, shared, slot)?;
                if tick.send([slot as u32, to.0, to.1]).is_err() {
                    return Ok(After::Stopped); // page rechargée
                }
                sent = Instant::now();
                *good = sent;
            }
            Ok(After::Stopped)
        })();
        let _ = session.Close();
        let _ = pool.Close();
        r
    }
}

fn limits(width: u32, height: u32, fps: u32) -> (u32, u32, u32) {
    (width.clamp(320, MAX.0), height.clamp(180, MAX.1), fps.clamp(1, 60))
}

#[tauri::command]
pub async fn capture_sources() -> std::result::Result<Vec<sources::Source>, String> {
    tauri::async_runtime::spawn_blocking(sources::list).await.map_err(|e| e.to_string())
}

/// Commence le partage. Rend `true` si le son a pu être capté aussi (toujours faux sans `audio`).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn capture_start(window: WebviewWindow, take: u32, id: String, width: u32, height: u32, fps: u32, audio: bool, frames: Channel<Tick>, samples: Channel<InvokeResponseBody>) -> std::result::Result<bool, String> {
    halt_running(None);
    let (w, h, f) = limits(width, height, fps);
    let run = Running { take, stop: Arc::default(), want: Arc::new([AtomicU32::new(w), AtomicU32::new(h), AtomicU32::new(f)]) };
    let (stop, want) = (run.stop.clone(), run.want.clone());
    // Connu tout de suite : un arrêt demandé pendant le démarrage doit l'atteindre.
    *RUNNING.lock().unwrap() = Some(run);
    let halt = stop.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        const GONE: &str = "Cette fenêtre n'existe plus. Choisis-en une autre.";
        let target = sources::find(&id).ok_or(GONE)?;
        let shared = Shared::create(&window, take)?;
        let of = match &target {
            sources::Target::Window(w) => sources::voice(*w).map(sound::Of::Program),
            // Écarter Declined ne suffit pas : Windows laissait passer le son de la page, donc la voix des autres.
            sources::Target::Screen(_) => Some(sound::Of::AllBut(shared.engine)),
        };
        drop(target);
        let (tx, rx) = mpsc::channel::<std::result::Result<(), String>>();
        let (s, ok) = (stop.clone(), tx.clone());
        std::thread::spawn(move || {
            let mut code = 0;
            let r = match sources::find(&id) {
                Some(t) => film(&id, t, &shared, &s, &want, &frames, move || drop(ok.send(Ok(())))).map_err(|e| {
                    code = e.code().0 as u32;
                    e.message()
                }),
                None => Err(GONE.into()),
            };
            s.store(true, Ordering::Relaxed);
            if let Err(e) = r {
                tracing::warn!("partage d'écran : {e}");
                let _ = tx.send(Err(e)); // sans effet si le partage avait commencé
                let _ = frames.send([END, 1, code]);
            }
            shared.release(&window);
        });
        rx.recv_timeout(Duration::from_secs(8)).map_err(|_| "Windows ne répond pas.".to_string())?.map_err(|e| format!("Windows a refusé ce partage : {e}"))?;
        let mut heard = false;
        if let Some(of) = of.filter(|_| audio) {
            let (tx, rx) = mpsc::channel();
            let s = stop.clone();
            std::thread::spawn(move || {
                if let Err(e) = sound::run(of, &s, move |ok| _ = tx.send(ok), |b| samples.send(InvokeResponseBody::Raw(b)).is_ok()) {
                    tracing::warn!("son du partage : {}", e.message());
                }
            });
            heard = rx.recv_timeout(Duration::from_secs(6)).unwrap_or(false);
        }
        Ok(heard)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    if r.is_err() {
        halt.store(true, Ordering::Relaxed);
    }
    r
}

#[tauri::command]
pub fn capture_quality(width: u32, height: u32, fps: u32) {
    let (w, h, f) = limits(width, height, fps);
    if let Some(r) = &*RUNNING.lock().unwrap() {
        r.want[0].store(w, Ordering::Relaxed);
        r.want[1].store(h, Ordering::Relaxed);
        r.want[2].store(f, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn capture_stop(take: u32) {
    halt_running(Some(take));
}

/// Arrête le partage en cours : n'importe lequel, ou seulement le numéro donné.
fn halt_running(take: Option<u32>) {
    if let Some(r) = RUNNING.lock().unwrap().take_if(|r| take.is_none_or(|t| t == r.take)) {
        r.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_stay_inside_a_slot() {
        assert_eq!(fit(3840, 2160, 1920, 1080), (1920, 1080));
        assert_eq!(fit(1280, 720, 1920, 1080), (1280, 720));
        assert_eq!(fit(1080, 1920, 1920, 1080), (1080, 1920));
        assert_eq!(fit(1001, 701, 1920, 1080), (1000, 700));
        for (w, h) in [(7680, 4320), (5120, 1440), (1440, 5120), (2560, 1440), (1440, 2560), (3000, 3000), (20, 4000)] {
            let (a, b) = fit(w, h, MAX.0, MAX.1);
            assert!((a * b * 3 / 2) as usize <= SLOT && a % 2 == 0 && b % 2 == 0, "{w}x{h} -> {a}x{b}");
        }
    }
}
