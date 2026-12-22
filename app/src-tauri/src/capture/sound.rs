//! Son d'un partage : celui de l'appli montrée, ou tout le PC sauf Declined (les voix de l'appel ne repartent pas).

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use windows::core::{implement, Interface, Ref, Result, HRESULT};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
use windows::Win32::System::Com::{CoInitializeEx, BLOB, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

pub const RATE: u32 = 48_000;
/// 20 ms par envoi.
const CHUNK: usize = RATE as usize / 50 * 2;

pub enum Of {
    /// Une appli et ses sous-programmes.
    Program(u32),
    /// Tout, sauf une appli et ses sous-programmes.
    AllBut(u32),
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

fn client(of: Of) -> Result<IAudioClient> {
    let (pid, mode) = match of {
        Of::Program(p) => (p, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE),
        Of::AllBut(p) => (p, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE),
    };
    // Sur le tas : si Windows répond trop tard, on les lui laisse plutôt que de les reprendre sous ses pieds.
    let mut params = Box::new(AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: mode } },
    });
    let blob = BLOB { cbSize: size_of_val(&*params) as u32, pBlobData: (&raw mut *params).cast() };
    // Jamais « vidé » par Windows : le bloc est à nous.
    let prop = Box::new(ManuallyDrop::new(PROPVARIANT { Anonymous: PROPVARIANT_0 { Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 { vt: VT_BLOB, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { blob } }) } }));
    let (tx, rx) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Done(tx).into();
    // SAFETY: `params` et `prop` vivent jusqu'à la fin de l'activation, attendue juste après.
    unsafe {
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&**prop), &handler)?;
        if rx.recv_timeout(Duration::from_secs(5)).is_err() {
            Box::leak(params);
            Box::leak(prop);
            return Err(windows::core::Error::empty());
        }
        let (mut hr, mut unk) = (HRESULT(0), None);
        op.GetActivateResult(&mut hr, &mut unk)?;
        hr.ok()?;
        unk.ok_or_else(windows::core::Error::empty)?.cast()
    }
}

/// Envoie le son par paquets de 20 ms (deux voies entrelacées, nombres à virgule) jusqu'à `stop`.
/// `on_ready` : dit si la capture a pu commencer.
pub fn run(of: Of, stop: &AtomicBool, on_ready: impl FnOnce(bool), mut send: impl FnMut(Vec<u8>) -> bool) -> Result<()> {
    // SAFETY: objets COM utilisés sur ce seul fil ; tampons lus dans la taille rendue par Windows.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let start = || -> Result<_> {
            let c = client(of)?;
            let fmt = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
            c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 200_000, 0, &fmt, None)?;
            let ev = CreateEventW(None, false, false, None)?;
            c.SetEventHandle(ev)?;
            let cap: IAudioCaptureClient = c.GetService()?;
            c.Start()?;
            Ok((c, cap, ev))
        };
        let (c, cap, ev) = match start() {
            Ok(x) => x,
            Err(e) => {
                on_ready(false);
                return Err(e);
            }
        };
        on_ready(true);
        let mut pending: Vec<f32> = Vec::with_capacity(CHUNK * 2);
        let r = (|| -> Result<()> {
            while !stop.load(Ordering::Relaxed) {
                if WaitForSingleObject(ev, 200) != WAIT_OBJECT_0 {
                    continue;
                }
                while cap.GetNextPacketSize()? > 0 {
                    let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                    cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                    let len = n as usize * 2;
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() {
                        pending.resize(pending.len() + len, 0.0);
                    } else {
                        pending.extend_from_slice(std::slice::from_raw_parts(p.cast::<f32>(), len));
                    }
                    cap.ReleaseBuffer(n)?;
                    while pending.len() >= CHUNK {
                        let b = pending.drain(..CHUNK).flat_map(f32::to_le_bytes).collect();
                        if !send(b) {
                            return Ok(());
                        }
                    }
                }
            }
            Ok(())
        })();
        let _ = c.Stop();
        let _ = CloseHandle(ev);
        r
    }
}
