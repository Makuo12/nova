#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use bt_hci::controller::ExternalController;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::{delay::Delay, gpio::{Input, Level, Output, OutputOpenDrain, Pull::{self, Up}}, i2c::master::{Config, I2c}, peripherals::{BT, RADIO_CLK, RNG, TIMG0}, prelude::*, rtc_cntl::Rtc, Blocking};
use esp_println::println;
use esp_wifi::{ble::controller::BleConnector, EspWifiController};
use heapless::Vec;
use keypad2::keypad_4x4::Keypad4x4;
use lcd1602_diver::{data_bus::I2CBus, LCD1602};
use link::{run, state::{Connect, Keyboard, BLE_ACTIONS, CAN_CONNECT, CHANNEL, READ_DATA, WAKER_CONNECT}};

use log::info;


extern crate alloc;
#[main]
async fn main(spawner: Spawner) {
    let peripherals = esp_hal::init({
        let mut config = esp_hal::Config::default();
        config.cpu_clock = CpuClock::max();
        config
    });

    esp_alloc::heap_allocator!(72 * 1024);

    esp_println::logger::init_logger_from_env();

    let timer0 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG1);
    esp_hal_embassy::init(timer0.timer0);

    info!("Embassy initialized!");

    // let timer1 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG0);
    // let init = esp_wifi::init(
    //     timer1.timer0,
    //     esp_hal::rng::Rng::new(peripherals.RNG),
    //     peripherals.RADIO_CLK,
    // )
    // .unwrap();
    let timer1 = peripherals.TIMG0;
    let rng = peripherals.RNG;
    let radio_clk = peripherals.RADIO_CLK;
    let bluetooth = peripherals.BT;
// Enable GPIO Interrupts
    esp_hal::interrupt::enable(
        esp_hal::peripherals::Interrupt::GPIO,
        esp_hal::interrupt::Priority::Priority1,
    )
    .unwrap();
    let connect = Connect::new();
    let keyboard = Keyboard::new();
    let blocking_i2c = Some(I2c::new(
        peripherals.I2C0, Config::default())
        .with_scl(peripherals.GPIO22)
        .with_sda(peripherals.GPIO21));
    let col_one = OutputOpenDrain::new(peripherals.GPIO15.degrade(), Level::High, Pull::None);
    let col_two = OutputOpenDrain::new(peripherals.GPIO2.degrade(), Level::High, Pull::None);
    let col_three = OutputOpenDrain::new(peripherals.GPIO0.degrade(), Level::High, Pull::None);
    let col_four = OutputOpenDrain::new(peripherals.GPIO4.degrade(), Level::High, Pull::None);
    // rows
    
    let row_five = Input::new(peripherals.GPIO12.degrade(), Pull::Up);
    let row_six = Input::new(peripherals.GPIO13.degrade(), Pull::Up);
    let row_seven = Input::new(peripherals.GPIO33.degrade(), Pull::Up);
    let row_eight = Input::new(peripherals.GPIO27.degrade(), Pull::Up);
    let rows = (
        row_eight,
        row_seven,
        row_six,
        row_five
    );
    
    let cols = (
        col_four,
        col_three,
        col_two,
        col_one

    );
    let mut delay = Delay::new();
    let mut lcd = LCD1602::new_i2c(blocking_i2c.unwrap(), LCD_ADDRESS, &mut delay).unwrap();
    spawner.spawn(ble_connect(timer1, rng, radio_clk, bluetooth, connect)).unwrap();
    // TODO: Spawn some tasks
    // let _ = spawner;
    // let mut count= 0;
    let mut keypad = Keypad4x4::new(rows, cols);
    let mut character = ' ';
    loop {
        keyboard.await;
        let key = keypad.read_char(&mut delay);
        if key != ' ' {
            if key != character {
                println!("{}", key);
                // CHANNEL.send(key).await;
                character = key;
                if key == 'D' {
                    CAN_CONNECT.store(true, Ordering::Relaxed);
                    critical_section::with(|cs| {
                        if let Some(waker) = &mut *WAKER_CONNECT.borrow(cs).borrow_mut() {
                            waker.wake_by_ref();
                        }
                    })
                }
            }
        } else {
            character = ' ';
        }
        
        if READ_DATA.load(Ordering::Relaxed) {
            show_message(&mut lcd, &mut delay);
            READ_DATA.store(false, Ordering::SeqCst);
            BLE_ACTIONS.store(false, Ordering::SeqCst);
        } 
        Timer::after(Duration::from_millis(100)).await;
    }
    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/v0.22.0/examples/src/bin
}



fn show_message(lcd: &mut LCD1602<I2CBus<I2c<'_, Blocking>>>, delay: &mut Delay) {
    lcd.write_byte(b'T', delay).unwrap();
    lcd.write_byte(b'H', delay).unwrap();
    lcd.write_byte(b'A', delay).unwrap();
    lcd.write_byte(b'N', delay).unwrap();
    lcd.write_byte(b'K', delay).unwrap();
    lcd.write_byte(b' ', delay).unwrap();
    lcd.write_byte(b'Y', delay).unwrap();
    lcd.write_byte(b'O', delay).unwrap();
    lcd.write_byte(b'U', delay).unwrap();
    lcd.write_byte(b'!', delay).unwrap();
    let _ = lcd.set_cursor_pos(40, delay);
    lcd.write_byte(b'L', delay).unwrap();
    lcd.write_byte(b'I', delay).unwrap();
    lcd.write_byte(b'K', delay).unwrap();
    lcd.write_byte(b'E', delay).unwrap();
    lcd.write_byte(b' ', delay).unwrap();
    lcd.write_byte(b'U', delay).unwrap();
    lcd.write_byte(b'S', delay).unwrap();
    lcd.write_byte(b':', delay).unwrap();
    lcd.write_byte(b')', delay).unwrap();
    lcd.write_byte(b'!', delay).unwrap();
    lcd.write_byte(b'!', delay).unwrap();
}


// #[embassy_executor::task]
// async fn press_button(mut button: Input<'static>) {
//     loop {
//         button.wait_for_falling_edge().await;
//         esp_println::println!("Button Pressed!");
//         // Retrieve Delay Global Variable
//         STATUS.store(1, core::sync::atomic::Ordering::Relaxed);
//     }
// }

// #[embassy_executor::task]

#[embassy_executor::task]
async fn ble_connect(timer1: TIMG0, rng: RNG, clk: RADIO_CLK, bluetooth: BT, connect: Connect) {
    let timer1 = esp_hal::timer::timg::TimerGroup::new(timer1);
    let init = esp_wifi::init(
        timer1.timer0,
        esp_hal::rng::Rng::new(rng),
        clk,
    )
    .unwrap();
    let connector = BleConnector::new(&init, bluetooth);
    let controller: ExternalController<_, 20> = ExternalController::new(connector);
    run(controller, connect).await;
}

const LCD_ADDRESS: u8 = 0x27;