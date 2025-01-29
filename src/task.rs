use core::sync::atomic::Ordering;

use bt_hci::controller::ExternalController;
use embassy_time::{Duration, Timer};
use esp_hal::{aes::Aes, delay::Delay, i2c::master::I2c, peripherals::{BT, RADIO_CLK, RNG, TIMG0}, timer::timg::TimerGroup, Blocking};
use esp_wifi::{ble::controller::BleConnector, EspWifiController};
use heapless::Vec;
use lcd1602_diver::{data_bus::I2CBus, LCD1602};
use log::info;
use embassy_sync::channel::{Channel, Sender, Receiver};

use crate::{constant::L2CAP_MTU, encryption_for_price, run, state::{KeypadFuture, MutexBool, MutexChannelChar, MutexReadContent, MutexWaker, ReceivedChannelChar, SenderChannelChar, CHANNEL}, utils::{setup_customer_msg, setup_lcd, setup_transmisson_msg, setup_transmisson_timeout, show_message}};

// M -> Complete
// T -> Timout Disconnect
// B -> Places previous msg into msg
// D -> Enter price in msg and puts the device into connect mode
// C -> Clears out the current enter

#[embassy_executor::task]
pub async fn lcd_connect(
    keypad_state: &'static MutexWaker, mut lcd: LCD1602<I2CBus<I2c<'static, Blocking>>>,
    read_content: &'static MutexReadContent,
    channel_receive: ReceivedChannelChar,
) {
    let mut delay = Delay::new();
    let mut previous_msg: Vec<char, 11> = Vec::new();
    let mut msg: Vec<char,11> = Vec::new();
    setup_lcd(&mut lcd, &mut delay);
    loop {
        let value = channel_receive.receive().await;
        match value {
            'M' => {
                // This means that the transmission is complete
                // Clears the current price in msg and enters it into previous msg so if wants to be used again it can still be used
                previous_msg.clear();
                for c in &msg {
                    previous_msg.push(*c).unwrap();
                }
                msg.clear();
                setup_transmisson_msg(&mut lcd, &mut delay);
            },
            'T' => {
                previous_msg.clear();
                for c in &msg {
                    previous_msg.push(*c).unwrap();
                }
                msg.clear();
                setup_transmisson_timeout(&mut lcd, &mut delay);
            },
            'B' => {
                // places what you have in the previous into the msg
                msg.clear();
                for c in &previous_msg {
                    msg.push(*c).unwrap();
                }
                setup_lcd(&mut lcd, &mut delay);
                show_message(&mut lcd, &mut delay, &mut msg);
            },
            'D' => {
                info!("[INFO] Price entered");
                // Pressing D is like entering 
                // So can_connect opens while keyboard typing closes
                setup_customer_msg(&mut lcd, &mut delay);
                show_message(&mut lcd, &mut delay, &mut msg);
                let mut msg_clone: [u8; 16] = [b'a'; 16];
                for c in msg.iter().enumerate() {
                    msg_clone[c.0] = *c.1 as u8;
                }
                {
                    (read_content.lock().await).content  = Some(msg_clone)
                }
                keypad_state.lock(|state| {
                    let mut data = state.borrow_mut();
                    data.can_type = false;
                });
            },
            'C' => {
                if !msg.is_empty() {
                    msg.pop().unwrap();
                    setup_lcd(&mut lcd, &mut delay);
                    show_message(&mut lcd, &mut delay, &mut msg);
                }
            }
            _ => {
                if msg.len() < 11 {
                    let _ = msg.push(value);
                    setup_lcd(&mut lcd, &mut delay);
                    show_message(&mut lcd, &mut delay, &mut msg);
                }
            }
        }
        Timer::after(Duration::from_millis(2)).await;
    }
}

#[embassy_executor::task]
pub async fn ble_connect(keypad_future: &'static MutexWaker, 
connection_success: &'static MutexBool,
read_content: &'static MutexReadContent, init: EspWifiController<'static>, bluetooth: BT, aes: Aes<'static>,
channel_sender: SenderChannelChar) {
    let connector = BleConnector::new(&init, bluetooth);
    let controller: ExternalController<_, 20> = ExternalController::new(connector);
    run::<_, { L2CAP_MTU }>(keypad_future, connection_success, read_content, channel_sender, controller, aes).await;
}

