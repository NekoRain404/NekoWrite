//! Linux: LOK runs its loop; requests arrive in its poll.

use std::{
    collections::VecDeque,
    ffi::c_void,
    io,
    sync::{
        Condvar, Mutex, OnceLock,
        atomic::{AtomicI32, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use super::{answer, asked, closing, events, lok, pin, teardown, waits};
use crate::endpoint::Inbound;
use crate::ffi::Lok;

/// A request, the kernel's wake, or the end.
enum Note {
    Ask(u8, u64, Vec<u8>),
    Woken,
    Due,
    Closed,
}

impl Note {
    fn payload_bytes(&self) -> usize {
        match self {
            Note::Ask(_, _, payload) => payload.len(),
            Note::Woken | Note::Due | Note::Closed => 0,
        }
    }
}

/// The inbound mailbox is bounded: a pipelining client cannot make the worker
/// hold unbounded payloads while it waits for the kernel's loop.
const MAX_NOTES: usize = 64;
const MAX_BYTES: usize = 256 * 1024;
/// Zero-byte wakes/dialog nudges have their own small cap.
const MAX_CONTROL_NOTES: usize = 128;

struct Queue {
    notes: VecDeque<Note>,
    bytes: usize,
}

struct Notes {
    queue: Mutex<Queue>,
    ready: Condvar,
}

static NOTES: OnceLock<Notes> = OnceLock::new();

/// Set by a non-loop thread that must stop the worker; -1 means none.
static ABORT_CODE: AtomicI32 = AtomicI32::new(-1);

/// Requests read and not yet answered.
pub(super) static PENDING: AtomicUsize = AtomicUsize::new(0);

struct Overflow {
    notes: usize,
    bytes: usize,
    frame: usize,
}

fn queue_lock(notes: &Notes) -> std::sync::MutexGuard<'_, Queue> {
    notes
        .queue
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn push_ask(note: Note) -> Result<(), Overflow> {
    let notes = NOTES.get().expect("the loop is served");
    let frame = note.payload_bytes();
    let mut queue = queue_lock(notes);
    // One oversized frame (up to the IPC MAX_FRAME) is allowed only when no
    // request bytes are already queued; after that the byte cap applies.
    let full = queue.notes.len() >= MAX_NOTES
        || queue.bytes > 0 && queue.bytes.saturating_add(frame) > MAX_BYTES;
    if full {
        return Err(Overflow {
            notes: queue.notes.len(),
            bytes: queue.bytes,
            frame,
        });
    }
    queue.bytes += frame;
    queue.notes.push_back(note);
    notes.ready.notify_one();
    Ok(())
}

fn push_control(note: Note, force: bool) -> bool {
    let notes = NOTES.get().expect("the loop is served");
    let mut queue = queue_lock(notes);
    let controls = queue
        .notes
        .iter()
        .filter(|note| !matches!(note, Note::Ask(..)))
        .count();
    if !force && controls >= MAX_CONTROL_NOTES {
        return false;
    }
    queue.notes.push_back(note);
    notes.ready.notify_one();
    true
}

fn take_abort() -> Option<i32> {
    let code = ABORT_CODE.load(Ordering::SeqCst);
    (code >= 0).then_some(code)
}

/// Stops the worker from a non-loop thread (reader or event writer), letting
/// the LOK loop thread run teardown_work. The caller must not hold OUT.
pub(super) fn abort(code: i32) -> ! {
    let _ = ABORT_CODE.compare_exchange(-1, code, Ordering::SeqCst, Ordering::SeqCst);
    if let Some(notes) = NOTES.get() {
        let _queue = queue_lock(notes);
        notes.ready.notify_all();
    }
    teardown::deadline();
    loop {
        thread::park();
    }
}

pub(super) fn serve(lok: Lok, input: Inbound) -> io::Result<()> {
    let lok = Box::leak(Box::new(lok));
    pin(lok);
    lok.register_callback(asked::on_kit);
    lok.register_any_input(waiting);
    NOTES
        .set(Notes {
            queue: Mutex::new(Queue {
                notes: VecDeque::new(),
                bytes: 0,
            }),
            ready: Condvar::new(),
        })
        .map_err(|_| io::Error::other("the loop is served twice"))?;
    thread::spawn(move || reader(input));
    thread::spawn(events::push);
    lok.run_loop(Some(poll), Some(wake));
    log::info!("lok-worker: the kernel's loop ended");
    teardown::teardown(0);
}

fn reader(mut input: Inbound) {
    loop {
        match super::next_frame(&mut input) {
            Ok(Some((tag, _, payload))) if waits::noted(tag, &payload) => continue,
            Ok(Some((tag, id, payload))) => {
                PENDING.fetch_add(1, Ordering::SeqCst);
                if let Err(full) = push_ask(Note::Ask(tag, id, payload)) {
                    PENDING.fetch_sub(1, Ordering::SeqCst);
                    log::error!(
                        "lok-worker: inbound queue over limit (notes={}, bytes={}, frame_bytes={}); disconnecting",
                        full.notes,
                        full.bytes,
                        full.frame
                    );
                    teardown::fail();
                    if let Err(error) = input.hang_up() {
                        log::warn!("lok-worker: queue overflow hangup failed: {error}");
                    }
                    abort(0);
                }
            }
            Ok(None) => {
                log::info!("lok-worker: the app closed its connection");
                teardown::deadline();
                let _ = push_control(Note::Closed, true);
                return;
            }
            Err(error) => {
                log::warn!("lok-worker: frame read failed: {error}");
                abort(1);
            }
        }
    }
}

/// Idle jobs yield to a waiting request.
extern "C" fn waiting(_: *mut c_void, _: i32) -> bool {
    PENDING.load(Ordering::SeqCst) > 0 || waits::any()
}

/// The kernel's wait: one request answered, or its own wake.
extern "C" fn poll(_: *mut c_void, timeout_us: i32) -> i32 {
    if let Some(code) = take_abort() {
        teardown::teardown(code);
    }
    let notes = NOTES.get().expect("the loop is served");
    let deadline = match timeout_us {
        wait if wait > 0 => Some(Instant::now() + Duration::from_micros(wait as u64)),
        _ => None,
    };
    let mut queue = queue_lock(notes);
    let note = loop {
        if let Some(code) = take_abort() {
            drop(queue);
            teardown::teardown(code);
        }
        if let Some(note) = queue.notes.pop_front() {
            queue.bytes = queue.bytes.saturating_sub(note.payload_bytes());
            break note;
        }
        match timeout_us {
            0 => {
                drop(queue);
                return 0;
            }
            wait if wait < 0 => {
                queue = notes
                    .ready
                    .wait(queue)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            _ => {
                let remaining = deadline
                    .expect("a positive timeout has a deadline")
                    .saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    drop(queue);
                    return 0;
                }
                let (guard, _) = notes
                    .ready
                    .wait_timeout(queue, remaining)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                queue = guard;
            }
        }
    };
    drop(queue);
    match note {
        Note::Ask(tag, id, payload) => {
            PENDING.fetch_sub(1, Ordering::SeqCst);
            answer(lok(), tag, id, &payload);
            1
        }
        Note::Woken => 1,
        Note::Due => {
            closing::now();
            1
        }
        Note::Closed => teardown::teardown(0),
    }
}

/// Asks the loop to close the due dialogs.
pub(super) fn nudge() {
    send(Note::Due, "a dialog close");
}

/// Another thread posted work for the kernel's loop.
extern "C" fn wake(_: *mut c_void) {
    send(Note::Woken, "a wake");
}

/// Hands the loop a note from outside its poll.
fn send(note: Note, what: &str) {
    if !push_control(note, false) {
        log::info!("lok-worker: {what} dropped: control queue full");
    }
}
