use core::{cell::RefCell, future::Future, sync::atomic::{AtomicBool, AtomicPtr, Ordering}, task::{Poll, Waker}};

use critical_section::Mutex;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use heapless::Vec;

const MSG_SIZE: usize = 8;
/// BLE_ACTIONS Helps us know whether data has been written and 
/// Accepted by the esp32 so that we can now allow the actual reading of the main data
pub static BLE_ACTIONS: AtomicBool = AtomicBool::new(false);
pub static READ_DATA: AtomicBool = AtomicBool::new(false);
pub static CAN_CONNECT: AtomicBool = AtomicBool::new(false);
pub static CAN_TYPE: AtomicBool = AtomicBool::new(true);
pub static WAKER_CONNECT: Mutex<RefCell<Option<Waker>>> = Mutex::new(RefCell::new(None));
pub static WAKER_KEYPAD: Mutex<RefCell<Option<Waker>>> = Mutex::new(RefCell::new(None));
pub static CHANNEL: Channel<CriticalSectionRawMutex, char, 4> = Channel::new();


#[derive(Debug, Clone, Copy)]
pub struct Connect {
}

impl Connect {
    pub fn new() -> Self {
        Connect {} 
    }
}

impl Future for Connect {
    type Output = bool;

    fn poll(self: core::pin::Pin<&mut Self>, cx: &mut core::task::Context<'_>) -> core::task::Poll<Self::Output> {
        if CAN_CONNECT.load(Ordering::SeqCst) {
            Poll::Ready(true)
        } else {
            critical_section::with(|cs| {
                *WAKER_CONNECT.borrow_ref_mut(cs) = Some(cx.waker().clone());
            });
            Poll::Pending
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Keyboard {
}

impl Keyboard {
    pub fn new() -> Self {
        Keyboard {} 
    }
}

impl Future for Keyboard {
    type Output = bool;

    fn poll(self: core::pin::Pin<&mut Self>, cx: &mut core::task::Context<'_>) -> Poll<Self::Output> {
        if CAN_TYPE.load(Ordering::SeqCst) {
            Poll::Ready(true)
        } else {
            critical_section::with(|cs| {
                *WAKER_KEYPAD.borrow_ref_mut(cs) = Some(cx.waker().clone());
            });
            Poll::Pending
        }
    }
}