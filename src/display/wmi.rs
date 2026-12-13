//! A built-in screen's brightness, which Windows keeps in WMI. WMI can hang, so it is asked from a
//! thread of its own, for a few seconds at most.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Duration;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, EOAC_NONE,
    RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::*;
use windows::core::{BSTR, PCWSTR, w};

/// What is asked of the WMI thread. It answers false when the connection seems lost.
type Job = Box<dyn FnOnce(Option<&IWbemServices>) -> bool + Send>;

static THREAD: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);
/// The longest wait for an answer from WMI, in seconds. The caller holds the DDC/CI bus, so a wait
/// that never ended would freeze every screen.
static WAIT: AtomicU64 = AtomicU64::new(5);
/// A job didn't answer in time and hasn't returned yet: calls fail at once, instead of each waiting
/// out the delay.
static STUCK: AtomicBool = AtomicBool::new(false);
/// Jobs the thread has finished, so a caller that gave up can tell whether its job ended since.
static FINISHED: AtomicU64 = AtomicU64::new(0);

fn wait() -> Duration {
    Duration::from_secs(WAIT.load(Ordering::Relaxed))
}

/// The answer of a job given to another thread, waited for at most `wait`. With no answer `stuck`
/// is raised, and the thread lowers it when the job gives control back. `finished` counts the jobs
/// the thread has ended and `seen` is its count when this one was given: a job that ended while the
/// caller was giving up leaves no flag raised.
fn answer<T>(
    rx: &mpsc::Receiver<Option<T>>,
    wait: Duration,
    stuck: &AtomicBool,
    (finished, seen): (&AtomicU64, u64),
) -> Result<Option<T>, mpsc::RecvTimeoutError> {
    let got = rx.recv_timeout(wait);
    // A thread that died with the job has nothing left to lower the flag, so it isn't raised.
    if matches!(got, Err(mpsc::RecvTimeoutError::Timeout)) {
        stuck.store(true, Ordering::SeqCst);
        if finished.load(Ordering::SeqCst) != seen {
            stuck.store(false, Ordering::SeqCst);
        }
    }
    got
}

/// Start the thread that keeps the connection.
fn spawn() -> mpsc::Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut svc: Option<IWbemServices> = None;
        for job in rx {
            if svc.is_none() {
                svc = connect();
            }
            // A failure: the connection is opened again at the next call.
            // A job always answers, with nothing when there is no connection, so a thread that
            // ends without answering is one that died.
            if !job(svc.as_ref()) {
                svc = None;
            }
            FINISHED.fetch_add(1, Ordering::SeqCst);
            STUCK.store(false, Ordering::SeqCst);
        }
    });
    tx
}

/// The WMI instance name a built-in screen's device path starts:
/// `\\?\DISPLAY#BOE0812#4&1a2b&0&UID265988#{guid}` is `DISPLAY\BOE0812\4&1A2B&0&UID265988_`.
/// Some drivers (AMD) list the external screens in WMI too, with a wrong value.
pub fn instance(device_path: &str) -> String {
    let p = device_path.trim_start_matches(r"\\?\");
    let p = p.rsplit_once('#').map_or(p, |(a, _)| a);
    format!("{}_", p.replace('#', "\\")).to_uppercase()
}

/// A connection to `ROOT\WMI`, where a built-in screen's brightness is.
fn connect() -> Option<IWbemServices> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let none = BSTR::new();
        let svc = loc.ConnectServer(&BSTR::from(r"ROOT\WMI"), &none, &none, &none, 0, &none, None).ok()?;
        // 10, 0: RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE
        CoSetProxyBlanket(
            &svc,
            10,
            0,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .ok()?;
        Some(svc)
    }
}

/// Run `f` on the one COM thread that keeps the connection: opening it again for every step of a
/// slider cost a thread, COM's set-up and a connection each time. `None` when WMI doesn't answer.
fn ask<T: Send + 'static>(f: impl FnOnce(&IWbemServices) -> Option<T> + Send + 'static) -> Option<T> {
    let (reply, answered) = mpsc::channel();
    let job: Job = Box::new(move |svc| {
        let r = svc.and_then(f);
        let ok = r.is_some();
        let _ = reply.send(r);
        ok
    });
    if STUCK.load(Ordering::SeqCst) {
        return None;
    }
    let seen = FINISHED.load(Ordering::SeqCst);
    {
        let mut thread = THREAD.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = thread.get_or_insert_with(spawn);
        // A thread that died is started again, once.
        if let Err(mpsc::SendError(job)) = tx.send(job) {
            let tx = spawn();
            tx.send(job).ok()?;
            *thread = Some(tx);
        }
    }
    match answer(&answered, wait(), &STUCK, (&FINISHED, seen)) {
        Ok(answer) => answer,
        Err(mpsc::RecvTimeoutError::Timeout) => None,
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            // The thread died inside the job: the next call starts a new one.
            *THREAD.lock().unwrap_or_else(PoisonError::into_inner) = None;
            None
        }
    }
}

/// The WMI object of the screen whose instance name starts with `id`.
fn find(svc: &IWbemServices, class: &str, id: &str) -> Option<IWbemClassObject> {
    let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
    let q = format!("SELECT * FROM {class} WHERE Active=TRUE");
    let rows = unsafe { svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(q.as_str()), flags, None) }.ok()?;
    loop {
        let (mut row, mut n) = ([None], 0);
        // The delay is in ms: past it the call returns with no row, and the search fails.
        let ms = i32::try_from(wait().as_millis()).unwrap_or(i32::MAX);
        unsafe { rows.Next(ms, &mut row, &mut n) }.ok().ok()?;
        let o = row[0].take()?;
        let mut v = VARIANT::default();
        unsafe { o.Get(w!("InstanceName"), 0, &mut v, None, None) }.ok()?;
        if BSTR::try_from(&v).is_ok_and(|s| s.display().to_string().to_uppercase().starts_with(id)) {
            return Some(o);
        }
    }
}

/// The brightness (%) of the built-in screen whose WMI instance starts with `id`.
pub fn brightness(id: String) -> Option<u32> {
    ask(move |svc| {
        let o = find(svc, "WmiMonitorBrightness", &id)?;
        let mut v = VARIANT::default();
        unsafe { o.Get(w!("CurrentBrightness"), 0, &mut v, None, None) }.ok()?;
        u32::try_from(&v).ok()
    })
}

/// Set the brightness (%) of the built-in screen, with WMI's `WmiSetBrightness`.
pub fn set_brightness(id: String, pct: u32) -> Result<(), String> {
    ask(move |svc| unsafe {
        let o = find(svc, "WmiMonitorBrightnessMethods", &id)?;
        let mut path = VARIANT::default();
        o.Get(w!("__PATH"), 0, &mut path, None, None).ok()?;
        let mut class = None;
        svc.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_FLAG_RETURN_WBEM_COMPLETE,
            None,
            Some(&mut class),
            None,
        )
        .ok()?;
        let mut sig = None;
        class?.GetMethod(w!("WmiSetBrightness"), 0, &mut sig, std::ptr::null_mut()).ok()?;
        let args = sig?.SpawnInstance(0).ok()?;
        // WMI turns the strings into the parameter's own type.
        args.Put(w!("Timeout"), 0, &VARIANT::from("0"), CIM_UINT32.0).ok()?;
        args.Put(w!("Brightness"), 0, &VARIANT::from(pct.to_string().as_str()), CIM_UINT8.0).ok()?;
        let path = BSTR::try_from(&path).ok()?;
        svc.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, &args, None, None)
            .ok()
    })
    .ok_or_else(|| "Windows refused the brightness setting".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_wmi_job_gives_up_and_marks_the_thread_stuck() {
        let stuck = AtomicBool::new(false);
        let wait = Duration::from_millis(50);
        let (tx, rx) = mpsc::channel();
        tx.send(Some(7)).unwrap();
        let finished = AtomicU64::new(0);
        assert!(matches!(answer(&rx, wait, &stuck, (&finished, 0)), Ok(Some(7))));
        assert!(!stuck.load(Ordering::SeqCst));
        // No answer in time: nothing, and the thread is marked stuck.
        let started = std::time::Instant::now();
        assert!(answer::<u32>(&rx, wait, &stuck, (&finished, 0)).is_err());
        assert!(stuck.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(1));
        // A job that ended while the caller gave up leaves the flag down.
        stuck.store(false, Ordering::SeqCst);
        finished.store(1, Ordering::SeqCst);
        assert!(answer::<u32>(&rx, wait, &stuck, (&finished, 0)).is_err());
        assert!(!stuck.load(Ordering::SeqCst));
        // A thread that died with the job doesn't leave the flag raised.
        let (tx, rx) = mpsc::channel::<Option<u32>>();
        drop(tx);
        assert!(matches!(answer(&rx, wait, &stuck, (&finished, 1)), Err(mpsc::RecvTimeoutError::Disconnected)));
        assert!(!stuck.load(Ordering::SeqCst));
    }

    #[test]
    fn wmi_instance_name() {
        let path = r"\\?\DISPLAY#GBT3214#5&9d93ce2&1&UID272#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        assert!(r"DISPLAY\GBT3214\5&9d93ce2&1&UID272_0".to_uppercase().starts_with(&instance(path)));
        assert!(!r"DISPLAY\GBT3214\5&9d93ce2&1&UID2720_0".to_uppercase().starts_with(&instance(path)));
    }
}
