#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::{aes::Aes, clock::CpuClock, delay::Delay, gpio::{Input, Level, OutputOpenDrain, Pull::{self}}, i2c::master::{Config, I2c}, timer::timg::TimerGroup};
use keypad2::keypad_4x4::Keypad4x4;
use lcd1602_diver::LCD1602;
use link::{state::{KeypadFuture, CHANNEL, CONNECTION_SUCCESSFUL, READ_CONTENT}, task::{ble_connect, lcd_connect}};

use log::info;


extern crate alloc;
#[esp_hal_embassy::main]
async fn main(spawner: Spawner) {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init({
        let mut config = esp_hal::Config::default();
        config.cpu_clock = CpuClock::max();
        config
    });
    esp_alloc::heap_allocator!(72 * 1024);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    
    let init = esp_wifi::init(
        timg0.timer0,
        esp_hal::rng::Rng::new(peripherals.RNG),
        peripherals.RADIO_CLK,
    )
    .unwrap();
    let bluetooth = peripherals.BT;
    {
        esp_hal_embassy::init(timg0.timer1);
    }
    let keypad_future = KeypadFuture::new();
    let blocking_i2c = I2c::new(peripherals.I2C0, Config::default()).unwrap()
        .with_scl(peripherals.GPIO22)
        .with_sda(peripherals.GPIO21);
    let aes = Aes::new(peripherals.AES);
    let col_one = OutputOpenDrain::new(peripherals.GPIO15, Level::High, Pull::None);
    let col_two = OutputOpenDrain::new(peripherals.GPIO2, Level::High, Pull::None);
    let col_three = OutputOpenDrain::new(peripherals.GPIO0, Level::High, Pull::None);
    let col_four = OutputOpenDrain::new(peripherals.GPIO4, Level::High, Pull::None);
    // rows
    
    let row_five = Input::new(peripherals.GPIO12, Pull::Up);
    let row_six = Input::new(peripherals.GPIO13, Pull::Up);
    let row_seven = Input::new(peripherals.GPIO33, Pull::Up);
    let row_eight = Input::new(peripherals.GPIO27, Pull::Up);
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
    let lcd = LCD1602::new_i2c(blocking_i2c, LCD_ADDRESS, &mut delay).unwrap();
    
    spawner.spawn(ble_connect(
        keypad_future.keypad_state, 
        &CONNECTION_SUCCESSFUL,
        &READ_CONTENT,
        init,
        bluetooth, aes,
        CHANNEL.sender())).unwrap();
    spawner.spawn(lcd_connect(keypad_future.keypad_state, lcd, &READ_CONTENT, CHANNEL.receiver())).unwrap();
    // TODO: Spawn some tasks
    // let _ = spawner;
    // let mut count= 0;
    let mut keypad = Keypad4x4::new(rows, cols);
    let mut character = ' ';
    loop {
        keypad_future.await;
        let key = keypad.read_char(&mut delay);
        if key != ' ' {
            if key != character {
                // println!("{}", key);
                // CHANNEL.send(key).await;
                character = key;
                CHANNEL.send(key).await;
            }
        } else {
            character = ' ';
        }
        Timer::after(Duration::from_millis(10)).await;
    }
}






const LCD_ADDRESS: u8 = 0x27;