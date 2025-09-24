use core::{cell::RefCell, future::Future, sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, Ordering}, task::{Poll, Waker}};

use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::{Channel, Receiver, Sender}, mutex::Mutex};
use heapless::Vec;
use embassy_sync::blocking_mutex::Mutex as MutexSync;
use trouble_host::prelude::Connection;
const MSG_SIZE: usize = 8;


/// BLE_ACTIONS Helps us know whether data has been written and 
/// Accepted by the esp32 so that we can now allow the actual reading of the main data
// pub static CONNECTION_SUCCESSFUL: AtomicBool = AtomicBool::new(false);
// pub static READ_DATA: AtomicBool = AtomicBool::new(false);
// pub static CAN_CONNECT: AtomicBool = AtomicBool::new(false);
// pub static CAN_TYPE: AtomicBool = AtomicBool::new(true);
// pub static WAKER_KEYPAD: Mutex<RefCell<Option<Waker>>> = Mutex::new(RefCell::new(None));
// pub static READ_CONTENT: Mutex<RefCell<Option<[u8; 16]>>> = Mutex::new(RefCell::new(None));

pub type MutexBool = Mutex<CriticalSectionRawMutex, bool>;
pub type MutexWaker = MutexSync<CriticalSectionRawMutex, RefCell<KeypadState>>;
pub type MutexReadContent = Mutex<CriticalSectionRawMutex, ReadContent>;
pub type MutexConnection = Mutex<CriticalSectionRawMutex, Option<Connection<'static>>>;
pub type MutexChannelChar = Channel<CriticalSectionRawMutex, char, 20>;
pub type ReceivedChannelChar = Receiver<'static, CriticalSectionRawMutex, char, 20>;
pub type SenderChannelChar = Sender<'static, CriticalSectionRawMutex, char, 20>;

pub static CONNECTION_SUCCESSFUL: MutexBool = MutexBool::new(false);
pub static CHANNEL: MutexChannelChar = Channel::new();
pub static CHANNEL_READ: Channel<CriticalSectionRawMutex, [u8;11], 4> = Channel::new();

static KEYPAD_STATE: MutexWaker = MutexWaker::new(RefCell::new(KeypadState {
    can_type: true,
    waker: None,
}));

pub static READ_CONTENT: MutexReadContent = MutexReadContent::new(
    ReadContent{state: ReadState::Price, content: None}
);

#[derive(Debug, PartialEq)]
pub struct ReadContent {
    pub state: ReadState,
    pub content: Option<[u8; 16]>
}


impl ReadContent {
    pub fn new() -> Self {
        ReadContent {state: ReadState::Price, content: None}
    }
}

// The READ_STATE tells the progress of sending the information to the mobile device.
// 0 -> First state (just price)
// 1 -> Second state (0..30 of the uuid cipher)
// 2 -> Third state (30..52 of the uuid cipher)
#[derive(Debug, PartialEq)]
pub enum ReadState {
    Price,
    Secret,
    Done
}
#[derive(Clone, Copy)]
pub struct KeypadFuture {
    pub keypad_state: &'static MutexWaker
}

pub struct KeypadState {
    pub can_type: bool,
    pub waker: Option<Waker>,
}

impl KeypadFuture {
    pub fn new() -> Self {
        KeypadFuture {
            keypad_state: &KEYPAD_STATE
        }
    }
}

impl Future for KeypadFuture {
    type Output = bool;

    fn poll(self: core::pin::Pin<&mut Self>, cx: &mut core::task::Context<'_>) -> Poll<Self::Output> {
        let mut poll = Poll::Ready(true);
        self.keypad_state.lock(|state| {
            let data = state.try_borrow_mut();
            match data {
                Ok(mut data) => {
                    if data.can_type {
                        poll = Poll::Ready(true)
                    } else {
                        data.waker = Some(cx.waker().clone());
                        poll = Poll::Pending
                    }
                },
                Err(_) => {
                    poll = Poll::Pending
                }
            };
        });
        poll
    }
}